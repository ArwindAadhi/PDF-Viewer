//! Works out what a paragraph looks like with other words, and writes it into the page.
use super::find::{find, Found};
use super::font::Font;
use super::layout::{Anchor, Block, Line, Unit, DOWN, UP};
use super::scan::{at, hull, inverse, Box4, Glyph, Item, Scan, Site};
use crate::text::{glyphs, loaded, Fonts};
use lopdf::{Document, ObjectId};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::rc::Rc;

/// Scripts whose letters change their shape with their neighbours.
fn complex(c: char) -> bool {
    matches!(c as u32, 0x900..=0xdff | 0xe00..=0xfff | 0x1000..=0x109f | 0x1780..=0x17ff | 0x1cd0..=0x1cff | 0xa8e0..=0xa8ff | 0xaa60..=0xaa7f)
}
fn rtl(c: char) -> bool {
    matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefc)
}

struct Shaped {
    found: Found,
    /// shape, its start, where the next one starts, height above the baseline, and the first byte of its text
    glyphs: Vec<(u16, f64, f64, f64, usize)>,
    text: String,
    joined: bool,
}
enum Kind {
    /// unit of the old text
    Old(usize),
    Own(u32),
    Shaped(Shaped),
    Gap,
    /// a place where a word written with a hyphen may be divided
    Joint(usize),
    NewLine,
}
struct Piece {
    kind: Kind,
    /// letter whose look is taken over
    donor: usize,
    chars: usize,
    /// width in page units; for spaces the natural one
    width: f64,
    blank: bool,
}

/// One letter to be written again.
struct Out {
    font: Option<(usize, f32)>,
    code: u32,
    /// shape number and text for fonts that are added
    text: String,
    s: f64,
}
pub struct Run {
    font: Option<(usize, f32)>,
    at: [f64; 2],
    list: Vec<Out>,
    /// spelled out, because shapes and letters do not match one to one
    actual: Option<String>,
}
impl Run {
    pub fn is_own(&self) -> bool {
        self.font.is_none()
    }
    pub fn count_own(&self) -> usize {
        if self.is_own() {
            self.list.len()
        } else {
            0
        }
    }
}
#[derive(Default)]
pub struct SiteEdit {
    pub removed: HashSet<usize>,
    pub runs: Vec<Run>,
}

pub struct Plan {
    pub sites: BTreeMap<usize, SiteEdit>,
    /// bottom and top of the cursor before each character and after the last one
    pub carets: Vec<[f32; 4]>,
    pub rows: Vec<u32>,
    /// fonts that only resemble the original
    pub closest: Vec<String>,
    /// the text now touches something else, or leaves its frame
    pub crowded: bool,
    /// corners of the text
    pub quad: [[f32; 2]; 4],
}

/// For each new character the old one that stays, if any.
fn matches(old: &[char], new: &[char]) -> Vec<Option<usize>> {
    let mut out = vec![None; new.len()];
    let a = old.iter().zip(new).take_while(|x| x.0 == x.1).count();
    let b = old[a..]
        .iter()
        .rev()
        .zip(new[a..].iter().rev())
        .take_while(|x| x.0 == x.1)
        .count();
    for (i, o) in out.iter_mut().enumerate().take(a) {
        *o = Some(i);
    }
    for i in 0..b {
        out[new.len() - 1 - i] = Some(old.len() - 1 - i);
    }
    let (o, n) = (&old[a..old.len() - b], &new[a..new.len() - b]);
    if o.is_empty() || n.is_empty() || o.len() * n.len() > 6_000_000 {
        return out;
    }
    // Whole words first: single letters that happen to be equal in different words say nothing.
    let split = |v: &[char]| {
        let mut w: Vec<(usize, usize)> = vec![];
        for (i, c) in v.iter().enumerate() {
            match w.last_mut() {
                Some(x) if !c.is_whitespace() && !v[i - 1].is_whitespace() => x.1 = i + 1,
                _ => w.push((i, i + 1)),
            }
        }
        w
    };
    let (wo, wn) = (split(o), split(n));
    let same = |i: usize, j: usize| o[wo[i].0..wo[i].1] == n[wn[j].0..wn[j].1];
    let w = wn.len() + 1;
    let mut t = vec![0u32; (wo.len() + 1) * w];
    for i in (0..wo.len()).rev() {
        for j in (0..wn.len()).rev() {
            t[i * w + j] = if same(i, j) {
                t[(i + 1) * w + j + 1] + (wo[i].1 - wo[i].0) as u32
            } else {
                t[(i + 1) * w + j].max(t[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < wo.len() && j < wn.len() {
        if same(i, j) {
            for k in 0..wo[i].1 - wo[i].0 {
                out[a + wn[j].0 + k] = Some(a + wo[i].0 + k);
            }
            i += 1;
            j += 1;
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

struct Work<'a> {
    scan: &'a Scan,
    block: &'a Block,
    units: Vec<(usize, &'a Unit)>,
    pieces: Vec<Piece>,
    closest: Vec<String>,
}

fn length(v: [f64; 2]) -> f64 {
    v[0].hypot(v[1])
}
impl Work<'_> {
    fn glyph(&self, i: usize) -> &Glyph {
        &self.scan.glyphs[i]
    }
    fn site(&self, g: usize) -> &Site {
        &self.scan.sites[self.glyph(g).site]
    }
    /// Page units for one unit of text space at this letter.
    fn unit(&self, g: usize) -> f64 {
        let s = self.site(g);
        let m = super::scan::mul(s.tm, s.ctm);
        length([m[0], m[1]])
    }
    fn along(&self, g: usize) -> f64 {
        let p = self.glyph(g).at;
        p[0] * self.block.u[0] + p[1] * self.block.u[1]
    }
    fn above(&self, g: usize, line: usize) -> f64 {
        let p = self.glyph(g).at;
        p[0] * self.block.n[0] + p[1] * self.block.n[1] - self.block.lines[line].base
    }
    fn line_of(&self, g: usize) -> usize {
        self.units
            .iter()
            .find(|u| u.1.glyphs.contains(&g))
            .map_or(0, |u| u.0)
    }
    /// Width of a space without the stretching of justified lines.
    fn space(&self, g: usize) -> (Option<u32>, f64) {
        let (s, u) = (self.site(g), self.unit(g));
        let code = s.text.font.encode(' ');
        let em = code.map_or(0.25, |c| s.text.font.width(c));
        (code, (em * s.text.size + s.text.tc) * s.text.th * u)
    }
    fn own(&self, ch: char, g: usize) -> Option<Piece> {
        let s = self.site(g);
        let c = s.text.font.encode(ch)?;
        Some(Piece {
            kind: Kind::Own(c),
            donor: g,
            chars: 1,
            width: s.text.step(c) * self.unit(g),
            blank: false,
        })
    }
    fn shaped(&mut self, text: &str, g: usize) -> Result<Piece, String> {
        let s = self.site(g);
        let (font, em) = (s.text.font.clone(), length(self.glyph(g).x));
        let tc = s.text.tc * s.text.th * self.unit(g);
        let joined = text.chars().any(complex);
        let found = find(&font, text, joined).ok_or_else(|| missing(text, &font))?;
        let f = loaded(found.font).ok_or("A font could not be read.")?;
        // Letters stay single, as in the text around them.
        let plain = [
            rustybuzz::Feature::new(ttf_parser::Tag::from_bytes(b"liga"), 0, ..),
            rustybuzz::Feature::new(ttf_parser::Tag::from_bytes(b"clig"), 0, ..),
        ];
        let (list, at) = glyphs(&f.face, text, false, if joined { &[] } else { &plain });
        let dotted = f.face.glyph_index('\u{25cc}').map(|g| g.0);
        if joined && list.iter().any(|x| Some(x.id) == dotted) && !text.contains('\u{25cc}') {
            return Err(format!("“{text}” is not a complete word in this script. The file stores these letters in an order of its own, so please delete the whole word and type it again."));
        }
        if list.iter().any(|x| x.id == 0) {
            return Err(missing(text, &font));
        }
        if found.closest && !self.closest.contains(&found.name) {
            self.closest.push(found.name.clone());
        }
        let k = found.scale as f64 * em;
        let tc = if joined { 0.0 } else { tc };
        let mut x = 0.0;
        let one = !joined && list.len() == text.chars().count();
        let glyphs = list
            .iter()
            .zip(at)
            .map(|(g, c)| {
                let from = x + g.dx as f64 * k;
                x += g.advance as f64 * k + tc;
                (g.id, from, x, g.dy as f64 * k, c as usize)
            })
            .collect();
        Ok(Piece {
            chars: text.chars().count(),
            kind: Kind::Shaped(Shaped {
                found,
                glyphs,
                text: text.into(),
                joined: !one,
            }),
            donor: g,
            width: x,
            blank: false,
        })
    }

    fn pieces(&mut self, new: &[char]) -> Result<(), String> {
        let mut old: Vec<char> = vec![];
        let mut unit_of: Vec<usize> = vec![];
        let mut first: Vec<usize> = vec![];
        for (i, (_, u)) in self.units.iter().enumerate() {
            first.push(old.len());
            for c in u.text.chars() {
                old.push(if c.is_whitespace() { ' ' } else { c });
                unit_of.push(i);
            }
        }
        let hit = matches(&old, new);
        let sizes: Vec<usize> = self
            .units
            .iter()
            .map(|u| u.1.text.chars().count())
            .collect();
        let len = |u: usize| sizes[u];
        // A unit stays only as a whole.
        let mut keep: Vec<Option<usize>> = hit
            .iter()
            .enumerate()
            .map(|(j, h)| {
                let h = (*h)?;
                let u = unit_of[h];
                let k = h - first[u];
                (j >= k && (0..len(u)).all(|x| hit.get(j - k + x) == Some(&Some(first[u] + x))))
                    .then_some(u)
            })
            .collect();
        let real: Vec<bool> = self
            .units
            .iter()
            .map(|u| !u.1.glyphs.is_empty() && !u.1.blank())
            .collect();
        let has = |u: usize| real[u];
        // The look of new letters comes from those they replace, else from those beside them.
        let mut donor: Vec<usize> = vec![0; new.len()];
        let any = (0..self.units.len())
            .find(|u| has(*u))
            .ok_or("There is no text here.")?;
        for j in 0..new.len() {
            if let Some(u) = keep[j] {
                donor[j] = u;
                continue;
            }
            let from = (0..j).rev().find(|k| keep[*k].is_some());
            let to = (j + 1..new.len()).find(|k| keep[*k].is_some());
            let a = from.map_or(0, |k| keep[k].unwrap() + 1);
            let b = to.map_or(self.units.len(), |k| keep[k].unwrap());
            let replaced = (a..b.max(a)).find(|u| has(*u));
            let left = (0..a).rev().find(|u| has(*u));
            let right = (b..self.units.len()).find(|u| has(*u));
            let beside = |k: Option<usize>, near: bool| k.filter(|_| near);
            donor[j] = replaced
                .or(beside(
                    left,
                    from.is_some_and(|k| {
                        !new[k].is_whitespace() && new[k..j].iter().all(|c| !c.is_whitespace())
                    }),
                ))
                .or(beside(
                    right,
                    to.is_some_and(|k| new[j..=k].iter().all(|c| !c.is_whitespace())),
                ))
                .or(left)
                .or(right)
                .unwrap_or(any);
        }
        // Text that the file spells out separately would swallow letters added next to it.
        for j in 0..new.len() {
            if keep[j].is_none() {
                let u = donor[j];
                if self.site(self.units[u].1.glyphs[0]).span.is_some() {
                    for k in keep.iter_mut().filter(|k| **k == Some(u)) {
                        *k = None;
                    }
                }
            }
        }
        let mut j = 0;
        let mut out: Vec<Piece> = vec![];
        let (units, scan) = (self.units.clone(), self.scan);
        let g = |u: usize| units[u].1.glyphs[0];
        while j < new.len() {
            // A hyphen at the end of a line leaves a joint behind.
            if let (Some(u), Some(p)) = (keep[j], out.last()) {
                if let Kind::Old(k) = p.kind {
                    if u == k + 2 && units[k + 1].1.text.is_empty() {
                        out.push(Piece {
                            kind: Kind::Joint(k + 1),
                            donor: 0,
                            chars: 0,
                            width: 0.0,
                            blank: false,
                        });
                    }
                }
            }
            let c = new[j];
            if c == '\n' {
                out.push(Piece {
                    kind: Kind::NewLine,
                    donor: g(donor[j]),
                    chars: 1,
                    width: 0.0,
                    blank: true,
                });
                j += 1;
                continue;
            }
            if c == ' ' {
                let near = donor[j];
                let real = if has(near) {
                    near
                } else {
                    (0..=near)
                        .rev()
                        .chain(near..units.len())
                        .find(|u| has(*u))
                        .unwrap_or(any)
                };
                let (code, natural) = self.space(g(real));
                out.push(match keep[j] {
                    Some(u) => Piece {
                        kind: Kind::Old(u),
                        donor: g(real),
                        chars: 1,
                        width: natural,
                        blank: true,
                    },
                    None => Piece {
                        kind: code.map_or(Kind::Gap, Kind::Own),
                        donor: g(real),
                        chars: 1,
                        width: natural,
                        blank: true,
                    },
                });
                j += 1;
                continue;
            }
            let end = (j..new.len())
                .find(|k| new[*k].is_whitespace())
                .unwrap_or(new.len());
            let word: String = new[j..end].iter().collect();
            let fresh = (j..end).any(|k| keep[k].is_none());
            let own = !fresh
                || (!word.chars().any(complex)
                    && (j..end).all(|k| {
                        keep[k].is_some()
                            || new[k] == '\u{ad}'
                            || self.site(g(donor[k])).text.font.encode(new[k]).is_some()
                    }));
            if fresh {
                if word.chars().any(rtl) {
                    return Err(
                        "Letters that are written from right to left cannot be added yet.".into(),
                    );
                }
                if let Some(c) = word
                    .chars()
                    .find(|c| c.is_control() && *c != '\u{ad}' || *c == '\u{fffd}')
                {
                    return Err(missing(&c.to_string(), &self.site(g(donor[j])).text.font));
                }
            }
            if own {
                let mut k = j;
                while k < end {
                    if let Some(u) = keep[k] {
                        let n = len(u);
                        if k > j && n > 0 {
                            // The joint of a divided word, see above.
                            if let Some(Kind::Old(p)) = out.last().map(|p| &p.kind) {
                                if u == p + 2 && units[p + 1].1.text.is_empty() {
                                    let at = p + 1;
                                    out.push(Piece {
                                        kind: Kind::Joint(at),
                                        donor: 0,
                                        chars: 0,
                                        width: 0.0,
                                        blank: false,
                                    });
                                }
                            }
                        }
                        out.push(Piece {
                            kind: Kind::Old(u),
                            donor: g(u),
                            chars: n,
                            width: units[u].1.to - units[u].1.from,
                            blank: false,
                        });
                        k += n.max(1);
                    } else if new[k] == '\u{ad}' {
                        out.push(Piece {
                            kind: Kind::Gap,
                            donor: g(donor[k]),
                            chars: 1,
                            width: 0.0,
                            blank: false,
                        });
                        k += 1;
                    } else {
                        out.push(
                            self.own(new[k], g(donor[k]))
                                .ok_or("A letter is missing.")?,
                        );
                        k += 1;
                    }
                }
            } else if word.chars().any(complex) {
                let d = (j..end).find(|k| keep[*k].is_none()).unwrap_or(j);
                for (n, part) in word.split('\u{ad}').enumerate() {
                    if n > 0 {
                        out.push(Piece {
                            kind: Kind::Gap,
                            donor: g(donor[d]),
                            chars: 1,
                            width: 0.0,
                            blank: false,
                        });
                    }
                    if !part.is_empty() {
                        out.push(self.shaped(part, g(donor[d]))?);
                    }
                }
            } else {
                // One font for the whole word; only a change of style inside it divides it.
                let style = |k: usize| {
                    let s = &scan.sites[scan.glyphs[g(donor[k])].site];
                    (
                        Rc::as_ptr(&s.text.font),
                        s.text.size.to_bits(),
                        s.paint.clone(),
                    )
                };
                let mut k = j;
                while k < end {
                    if new[k] == '\u{ad}' {
                        out.push(Piece {
                            kind: Kind::Gap,
                            donor: g(donor[k]),
                            chars: 1,
                            width: 0.0,
                            blank: false,
                        });
                        k += 1;
                        continue;
                    }
                    let e = (k..end)
                        .find(|x| new[*x] == '\u{ad}' || style(*x) != style(k))
                        .unwrap_or(end);
                    let part: String = new[k..e].iter().collect();
                    out.push(self.shaped(&part, g(donor[k]))?);
                    k = e;
                }
            }
            j = end;
        }
        self.pieces = out;
        Ok(())
    }
}
fn missing(text: &str, font: &Font) -> String {
    let c = text
        .chars()
        .find(|c| !c.is_whitespace() && font.encode(*c).is_none())
        .unwrap_or('?');
    if c == '\u{fffd}' || c.is_control() {
        return "One of these signs is not a known letter in this file. Leave its word as it is, or delete the whole word and type it again.".into();
    }
    format!("No font on this computer can write “{c}” here.")
}

/// A hyphen that shows only at the end of a line.
const SOFT: &str = "\u{ad}";

/// Where a piece ends up: line and distance along it.
#[derive(Clone, Copy)]
struct Spot {
    row: usize,
    s: f64,
    width: f64,
}

pub fn plan(
    scan: &Scan,
    all: &[Block],
    block: &Block,
    text: &str,
    page: Box4,
) -> Result<Plan, String> {
    let new: Vec<char> = text
        .chars()
        .filter(|c| *c != '\r')
        .map(|c| {
            if c != '\n' && c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut w = Work {
        scan,
        block,
        units: block
            .lines
            .iter()
            .enumerate()
            .flat_map(|(i, l)| l.units.iter().map(move |u| (i, u)))
            .collect(),
        pieces: vec![],
        closest: vec![],
    };
    w.pieces(&new)?;
    let mut spots = None;
    if block.lines.len() == 1 && block.anchor == Anchor::Left {
        // A single line stays one, unless it stands among paragraphs of the same width and there is room below it.
        let size = block.lines[0].size;
        let right = all
            .iter()
            .filter(|o| {
                o.lines.len() > 1
                    && o.u == block.u
                    && (o.left - block.left).abs() < 0.2 * size
                    && (o.lines[0].size - size).abs() < 0.05 * size
            })
            .map(|o| o.right)
            .fold(f64::MIN, f64::max);
        if right > block.right {
            spots = Some(arrange(&w, right)).filter(|s| !crowded(&w, s, page));
        }
    }
    let spots = spots.unwrap_or_else(|| {
        arrange(
            &w,
            if block.lines.len() > 1 {
                block.right
            } else {
                f64::MAX
            },
        )
    });
    Ok(write(w, spots, page))
}

/// Baseline of a line; those that are added continue at the same distance.
fn base(b: &Block, row: usize) -> f64 {
    let (n, l) = (b.lines.len(), &b.lines);
    if row < n {
        return l[row].base;
    }
    let step = if n > 1 {
        (l[0].base - l[n - 1].base) / (n - 1) as f64
    } else {
        1.2 * l[0].size
    };
    l[n - 1].base - step * (row + 1 - n) as f64
}

fn arrange(w: &Work, right: f64) -> Vec<Spot> {
    let (b, p) = (w.block, &w.pieces);
    let size = b.lines[0].size;
    let many = b.lines.len() > 1;
    let limit = right + 0.05 * size;
    let soft = |i: usize| matches!(p[i].kind, Kind::Old(u) if w.units[u].1.text == SOFT);
    let first = b.lines[0].left;
    let left = |row: usize| if row == 0 { first } else { b.left };
    let mut out = vec![
        Spot {
            row: 0,
            s: 0.0,
            width: 0.0
        };
        p.len()
    ];
    // Width of a piece in front of the next one.
    let step = |i: usize| {
        if soft(i) {
            return 0.0;
        }
        if let (Kind::Old(a), Some(Kind::Old(c))) = (&p[i].kind, p.get(i + 1).map(|x| &x.kind)) {
            let ((la, a_), (lc, c_)) = (w.units[*a], w.units[*c]);
            if c == &(a + 1) && la == lc && !(b.justified && a_.blank()) {
                return c_.from - a_.from;
            }
        }
        if let Kind::Old(a) = &p[i].kind {
            let u = w.units[*a].1;
            if !b.justified && u.blank() && !u.wrap && u.to > u.from {
                return u.to - u.from;
            }
        }
        p[i].width
    };
    // First and one past the last unit of every old line.
    let mut start = vec![0; b.lines.len() + 1];
    for (i, l) in b.lines.iter().enumerate() {
        start[i + 1] = start[i] + l.units.len();
    }
    let (mut i, mut row) = (0, 0);
    while i < p.len() {
        // A line whose words and break are all the same stays as it is.
        if let Kind::Old(u) = p[i].kind {
            let l = w.units[u].0;
            let n = start[l + 1] - start[l];
            let kept = |k: usize, u: usize| match p.get(k).map(|x| &x.kind) {
                Some(Kind::Old(x) | Kind::Joint(x)) => *x == u,
                _ => false,
            };
            let whole = u == start[l] && (0..n).all(|k| kept(i + k, u + k));
            let next = i + n;
            let last = l + 1 == b.lines.len();
            // The word after it must not have become so short that it fits in now.
            let still = whole
                && if last {
                    next == p.len() || matches!(p[next].kind, Kind::NewLine)
                } else {
                    let mut k = next;
                    while k < p.len() && !p[k].blank && kept(k, start[l + 1] + k - next) {
                        k += 1;
                    }
                    let same = k > next && (k == p.len() || p[k].blank);
                    let long: f64 = (next..p.len()).take_while(|k| !p[*k].blank).map(step).sum();
                    same || (next < p.len()
                        && b.lines[l].right + w.space(p[i].donor).1 + long > limit)
                };
            if still {
                let move_by = left(row) - left(l);
                for k in 0..n {
                    let x = w.units[u + k].1;
                    out[i + k] = Spot {
                        row,
                        s: x.from + move_by,
                        width: x.to - x.from,
                    };
                }
                i = next;
                row += 1;
                if i < p.len() && matches!(p[i].kind, Kind::NewLine) {
                    out[i] = Spot {
                        row: row - 1,
                        s: b.lines[l].right + move_by,
                        width: 0.0,
                    };
                    i += 1;
                    if i == p.len() {
                        break;
                    }
                }
                continue;
            }
        }
        // Otherwise as many words as fit.
        let (from, mut x) = (i, left(row));
        let mut end = None;
        // Last place where the line may end: piece after the break, and where the visible text stops.
        let mut chance: Option<(usize, f64)> = None;
        let mut seen = x;
        while i < p.len() {
            if matches!(p[i].kind, Kind::NewLine) {
                out[i] = Spot {
                    row,
                    s: x,
                    width: 0.0,
                };
                end = Some((i + 1, false, seen));
                break;
            }
            let d = step(i);
            if !p[i].blank && x + p[i].width.min(d) > limit {
                if let Some((k, s)) = chance {
                    end = Some((k, true, s));
                    break;
                }
            }
            out[i] = Spot {
                row,
                s: x,
                width: d,
            };
            x += d;
            if matches!(p[i].kind, Kind::Joint(_)) && i > from && soft(i - 1) {
                if seen + p[i - 1].width <= limit {
                    chance = Some((i + 1, seen + p[i - 1].width));
                }
            } else if p[i].blank || matches!(p[i].kind, Kind::Joint(_)) {
                chance = Some((i + 1, seen));
            } else {
                seen = x;
            }
            i += 1;
        }
        let (stop, wrapped, seen) = end.unwrap_or((p.len(), false, seen));
        if wrapped
            && stop > from + 1
            && matches!(p[stop - 1].kind, Kind::Joint(_))
            && soft(stop - 2)
        {
            out[stop - 2].width = p[stop - 2].width;
        }
        if b.justified && wrapped {
            let gaps = (from..stop)
                .filter(|k| p[*k].blank && out[*k].s < seen - 1e-6)
                .count();
            let extra = (b.right - seen) / gaps.max(1) as f64;
            if gaps > 0 && extra.abs() < 1.5 * size {
                let mut add = 0.0;
                for k in from..stop {
                    out[k].s += add;
                    if p[k].blank && out[k].s - add < seen - 1e-6 {
                        out[k].width += extra;
                        add += extra;
                    }
                }
            }
        }
        i = stop;
        row += 1;
    }
    if !many && b.anchor != Anchor::Left && !p.is_empty() {
        let l = &b.lines[0];
        let rows = out.iter().map(|o| o.row).max().unwrap_or(0);
        for r in 0..=rows {
            let seen = |k: &usize| out[*k].row == r && !p[*k].blank;
            let (Some(a), Some(z)) = ((0..p.len()).find(seen), (0..p.len()).rev().find(seen))
            else {
                continue;
            };
            let (a, z) = (out[a].s, out[z].s + out[z].width);
            let by = match b.anchor {
                Anchor::Right => l.right - z,
                _ => (l.left + l.right - a - z) / 2.0,
            };
            if by.abs() > 0.005 {
                out.iter_mut()
                    .filter(|o| o.row == r)
                    .for_each(|o| o.s += by);
            }
        }
    }
    out
}

fn write(w: Work, spots: Vec<Spot>, page: Box4) -> Plan {
    let b = w.block;
    let mut plan = Plan {
        sites: BTreeMap::new(),
        carets: vec![],
        rows: vec![],
        closest: vec![],
        crowded: false,
        quad: [[0.0; 2]; 4],
    };
    let mut stays = HashSet::new();
    // Once something changes in an operator, all that follows in it is written after it, so that the letters are stored
    // in reading order.
    let mut dirty = HashSet::new();
    // (site, height above the baseline) of the run that is open
    let mut open: Option<(usize, f64, usize)> = None;
    let mut put = |plan: &mut Plan,
                   site: usize,
                   up: f64,
                   row: usize,
                   at: f64,
                   o: Out,
                   actual: Option<Option<String>>| {
        let e = plan.sites.entry(site).or_default();
        let joins = actual.is_none()
            && open.is_some_and(|x| x.0 == site && (x.1 - up).abs() < 0.001 && x.2 == row)
            && e.runs
                .last()
                .is_some_and(|r| r.font == o.font && r.actual.is_none());
        let more = matches!(actual, Some(None));
        if joins || more {
            e.runs.last_mut().unwrap().list.push(o);
        } else {
            e.runs.push(Run {
                font: o.font,
                at: b.point(at, base(b, row) + up),
                list: vec![o],
                actual: actual.flatten(),
            });
        }
        open = Some((site, up, row));
    };
    for (p, s) in w.pieces.iter().zip(&spots) {
        match &p.kind {
            Kind::Old(u) => {
                let (line, u) = w.units[*u];
                if u.text == SOFT && s.width == 0.0 {
                    continue;
                }
                let still = (s.s - u.from).abs() < 0.01
                    && !u.glyphs.iter().any(|g| dirty.contains(&w.glyph(*g).site))
                    && (base(b, s.row) - b.lines[line].base).abs() < 0.01;
                for g in &u.glyphs {
                    if still {
                        stays.insert(*g);
                        continue;
                    }
                    dirty.insert(w.glyph(*g).site);
                    let x = s.s + w.along(*g) - u.from;
                    let o = Out {
                        font: None,
                        code: w.glyph(*g).code,
                        text: String::new(),
                        s: x,
                    };
                    put(
                        &mut plan,
                        w.glyph(*g).site,
                        w.above(*g, line),
                        s.row,
                        x,
                        o,
                        None,
                    );
                }
            }
            Kind::Own(c) => {
                dirty.insert(w.glyph(p.donor).site);
                let up = w.above(p.donor, w.line_of(p.donor));
                let o = Out {
                    font: None,
                    code: *c,
                    text: String::new(),
                    s: s.s,
                };
                put(&mut plan, w.glyph(p.donor).site, up, s.row, s.s, o, None);
            }
            Kind::Shaped(h) => {
                dirty.insert(w.glyph(p.donor).site);
                let up = w.above(p.donor, w.line_of(p.donor));
                let mut chars = h.text.chars();
                let mut first = true;
                for (id, x, _, dy, _) in &h.glyphs {
                    let c = if h.joined { None } else { chars.next() };
                    let o = Out {
                        font: Some((h.found.font, h.found.scale)),
                        code: *id as u32,
                        text: c.map(String::from).unwrap_or_default(),
                        s: s.s + x,
                    };
                    // Marks at different heights need a run of their own inside the same spelled-out word.
                    let actual = h.joined.then(|| first.then(|| h.text.clone()));
                    let site = w.glyph(p.donor).site;
                    if h.joined && dy.abs() > 1e-4
                        || h.joined && !first && h.glyphs.iter().any(|g| g.3.abs() > 1e-4)
                    {
                        let e = plan.sites.entry(site).or_default();
                        e.runs.push(Run {
                            font: o.font,
                            at: b.point(o.s, base(b, s.row) + up + dy),
                            list: vec![o],
                            actual: Some(if first { h.text.clone() } else { String::new() }),
                        });
                    } else {
                        put(&mut plan, site, up + dy, s.row, s.s + x, o, actual);
                    }
                    first = false;
                }
            }
            Kind::Gap | Kind::Joint(_) | Kind::NewLine => {}
        }
    }
    for (_, u) in &w.units {
        for g in &u.glyphs {
            if !stays.contains(g) {
                let x = w.glyph(*g);
                plan.sites.entry(x.site).or_default().removed.insert(x.item);
            }
        }
    }

    // Cursor places.
    let mut caret = |row: usize, s: f64| {
        let y = base(b, row);
        let size = b.lines[row.min(b.lines.len() - 1)].size;
        let (a, z) = (b.point(s, y - DOWN * size), b.point(s, y + UP * size));
        plan.carets.push([a[0], a[1], z[0], z[1]].map(|v| v as f32));
        plan.rows.push(row as u32);
    };
    let mut end = (0, b.lines[0].left);
    for (p, s) in w.pieces.iter().zip(&spots) {
        match &p.kind {
            Kind::Shaped(h) => {
                for (k, _) in h.text.char_indices() {
                    let x = h
                        .glyphs
                        .iter()
                        .filter(|g| g.4 < k)
                        .map(|g| g.2)
                        .fold(0.0, f64::max);
                    caret(s.row, s.s + x);
                }
            }
            _ => {
                for k in 0..p.chars {
                    caret(s.row, s.s + s.width * k as f64 / p.chars as f64);
                }
            }
        }
        end = if matches!(p.kind, Kind::NewLine) {
            (s.row + 1, b.left)
        } else {
            (s.row, s.s + s.width)
        };
    }
    caret(end.0, end.1);
    let mut area = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for (row, l, r) in w
        .pieces
        .iter()
        .zip(&spots)
        .map(|(p, s)| (s.row, s.s, if p.blank { s.s } else { s.s + s.width }))
        .chain([(end.0, end.1, end.1)])
    {
        let (y, size) = (base(b, row), b.lines[row.min(b.lines.len() - 1)].size);
        area = (
            area.0.min(l),
            area.1.max(r),
            area.2.min(y - DOWN * size),
            area.3.max(y + UP * size),
        );
    }
    let (l, r, low, high) = area;
    plan.quad = [
        b.point(l, low),
        b.point(r, low),
        b.point(r, high),
        b.point(l, high),
    ]
    .map(|p| p.map(|v| v as f32));
    plan.crowded = crowded(&w, &spots, page);
    plan.closest = w.closest;
    plan
}

fn overlap(a: &Box4, b: &Box4) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
fn inside(a: &Box4, b: &Box4) -> bool {
    a[0] >= b[0] - 1.0 && a[1] >= b[1] - 1.0 && a[2] <= b[2] + 1.0 && a[3] <= b[3] + 1.0
}
fn crowded(w: &Work, spots: &[Spot], page: Box4) -> bool {
    let b = w.block;
    let area = |l: f64, r: f64, base: f64, size: f64| {
        hull([
            b.point(l, base - 0.18 * size),
            b.point(r, base - 0.18 * size),
            b.point(l, base + 0.68 * size),
            b.point(r, base + 0.68 * size),
        ])
    };
    let old: Vec<Box4> = b
        .lines
        .iter()
        .map(|l: &Line| area(l.left, l.right, l.base, l.size))
        .collect();
    let mut rows: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
    for (_, s) in w
        .pieces
        .iter()
        .zip(spots)
        .filter(|x| !x.0.blank && x.0.chars > 0)
    {
        let e = rows.entry(s.row).or_insert((f64::MAX, f64::MIN));
        *e = (e.0.min(s.s), e.1.max(s.s + s.width));
    }
    let new: Vec<Box4> = rows
        .iter()
        .map(|(r, x)| {
            area(
                x.0,
                x.1,
                base(b, *r),
                b.lines[(*r).min(b.lines.len() - 1)].size,
            )
        })
        .filter(|n| !old.iter().any(|o| inside(n, o)))
        .collect();
    if new.is_empty() {
        return false;
    }
    let mine: HashSet<usize> = w
        .units
        .iter()
        .flat_map(|u| u.1.glyphs.iter().copied())
        .collect();
    let touches = |t: &Box4| {
        if old.iter().any(|o| inside(o, t)) {
            // A frame, a colored field or the page itself: the text must stay in it.
            return new.iter().any(|n| !inside(n, t));
        }
        new.iter().any(|n| overlap(n, t)) && !old.iter().any(|o| overlap(o, t))
    };
    let letters = w
        .scan
        .glyphs
        .iter()
        .enumerate()
        .filter(|(i, _)| !mine.contains(i))
        .filter_map(|(_, g)| {
            let s = &w.scan.sites[g.site];
            let t = s.text.font.text(g.code);
            if s.text.mode == 3 || t.is_some_and(|t| t.trim().is_empty()) {
                return None;
            }
            let k = s.text.font.width(g.code);
            let p = |x: f64, y: f64| {
                [
                    g.at[0] + g.x[0] * x + g.y[0] * y,
                    g.at[1] + g.x[1] * x + g.y[1] * y,
                ]
            };
            Some(hull([p(0.0, -0.15), p(k, -0.15), p(0.0, 0.6), p(k, 0.6)]))
        });
    let clips: Vec<Box4> = mine.iter().filter_map(|g| w.site(*g).clip).collect();
    touches(&page)
        || clips.iter().any(&touches)
        || w.scan.pictures.iter().any(&touches)
        || w.scan.things.iter().any(&touches)
        || letters.into_iter().any(|l| touches(&l))
}

// ---- writing -------------------------------------------------------------------------------------------------------
fn f(v: f64) -> String {
    let s = format!("{v:.5}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}
fn show(out: &mut String, items: &[Item], bytes: usize) {
    out.push('[');
    let mut open = false;
    for i in items {
        match i {
            Item::Code(c) => {
                if !open {
                    out.push('<');
                    open = true;
                }
                let _ = write!(out, "{c:0w$X}", w = bytes * 2);
            }
            Item::Kern(k) => {
                if k.abs() < 0.0005 {
                    continue;
                }
                if open {
                    out.push('>');
                    open = false;
                }
                let _ = write!(out, " {} ", f(*k));
            }
        }
    }
    if open {
        out.push('>');
    }
    out.push_str("] TJ\n");
}

/// The operator written anew: letters that stay, then the new ones, and at the end the position every following
/// operator expects.
pub fn rewrite(
    doc: &mut Document,
    fonts: &mut Fonts,
    site: &Site,
    e: &SiteEdit,
    needs: &mut HashMap<usize, ObjectId>,
    tag: &str,
) -> String {
    let t = &site.text;
    // The operator before may end without a space.
    let mut out = String::from("\n");
    let name: String = t.font.res.iter().fold(String::new(), |mut s, c| {
        if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'+' | b'.') {
            s.push(*c as char);
        } else {
            let _ = write!(s, "#{c:02X}");
        }
        s
    });
    let full = t.size * t.th;
    let kern = |x: f64| {
        Item::Kern(if full.abs() > 1e-9 {
            -x * 1000.0 / full
        } else {
            0.0
        })
    };
    let mut keep = vec![];
    for (i, it) in site.items.iter().enumerate() {
        match it {
            Item::Code(c) if e.removed.contains(&i) => keep.push(kern(t.step(*c))),
            it => keep.push(*it),
        }
    }
    if keep.iter().any(|k| matches!(k, Item::Code(_))) {
        // Neighbouring distances become one number.
        let mut short: Vec<Item> = vec![];
        for k in keep {
            match (short.last_mut(), k) {
                (Some(Item::Kern(a)), Item::Kern(b)) => *a += b,
                _ => short.push(k),
            }
        }
        while matches!(short.last(), Some(Item::Kern(_))) {
            short.pop();
        }
        show(&mut out, &short, t.font.bytes);
    }
    let Some(back) = inverse(site.ctm) else {
        return out;
    };
    let whole = super::scan::mul(site.tm, site.ctm);
    let unit = whole[0].hypot(whole[1]);
    let m = site.tm;
    let mut spelled = false;
    for (n, r) in e.runs.iter().enumerate() {
        let p = at(back, r.at[0], r.at[1]);
        if let Some(a) = &r.actual {
            if !a.is_empty() {
                let hex = a.encode_utf16().fold(String::from("FEFF"), |mut s, v| {
                    let _ = write!(s, "{v:04X}");
                    s
                });
                let _ = writeln!(out, "/Span <</ActualText <{hex}>>> BDC");
                spelled = true;
            }
        }
        let _ = writeln!(
            out,
            "{} {} {} {} {} {} Tm",
            f(m[0]),
            f(m[1]),
            f(m[2]),
            f(m[3]),
            f(p[0] - m[2] * t.rise),
            f(p[1] - m[3] * t.rise)
        );
        let mut items = vec![];
        let start = r.list[0].s;
        let mut x = 0.0;
        let scale = r.font.map_or(1.0, |f| f.1 as f64);
        let mut res = None;
        for o in &r.list {
            // What is missing to the wanted place, in text space.
            let want = (o.s - start) / unit;
            if (want - x).abs() > 1e-4 {
                let full = full * scale;
                items.push(Item::Kern(if full.abs() > 1e-9 {
                    -(want - x) * 1000.0 / full
                } else {
                    0.0
                }));
                x = want;
            }
            match r.font {
                None => {
                    items.push(Item::Code(o.code));
                    x += t.step(o.code);
                }
                Some((k, _)) => {
                    let text = (!o.text.is_empty()).then_some(o.text.as_str());
                    let (id, code, w) = fonts.glyph(doc, k, o.code as u16, text);
                    needs.insert(k, id);
                    res = Some(k);
                    items.push(Item::Code(code as u32));
                    x += (w as f64 * t.size * scale + t.tc) * t.th;
                }
            }
        }
        if let Some(k) = res {
            let _ = writeln!(out, "/{tag}{k} {} Tf", f(t.size * scale));
            show(&mut out, &items, 2);
            let _ = writeln!(out, "/{name} {} Tf", f(t.size));
        } else {
            show(&mut out, &items, t.font.bytes);
        }
        let more = e
            .runs
            .get(n + 1)
            .is_some_and(|r| r.actual.as_deref() == Some(""));
        if spelled && !more {
            out.push_str("EMC\n");
            spelled = false;
        }
    }
    let l = site.line;
    let _ = write!(out, "{} Tm", l.map(f).join(" "));
    // The line's start and the place reached so far differ only along the line.
    let d = l[0] * l[0] + l[1] * l[1];
    let done = if d > 0.0 {
        ((m[4] - l[4]) * l[0] + (m[5] - l[5]) * l[1]) / d
    } else {
        0.0
    };
    out.push(' ');
    let to = done + site.total;
    if to.abs() > 1e-6 && full.abs() > 1e-9 {
        show(&mut out, &[kern(to)], t.font.bytes);
    }
    out
}
