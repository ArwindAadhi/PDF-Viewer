//! Puts letters together to lines and paragraphs.
use super::scan::Scan;
use std::collections::{HashMap, HashSet};

/// The smallest piece that is kept or replaced as a whole: usually one letter, sometimes a ligature or a word that the
/// file spells out separately.
#[derive(Clone, Debug)]
pub struct Unit {
    pub text: String,
    /// none for a space that is only a gap
    pub glyphs: Vec<usize>,
    /// along the line
    pub from: f64,
    pub to: f64,
    /// the space between two lines of a paragraph
    pub wrap: bool,
}
impl Unit {
    pub fn blank(&self) -> bool {
        self.text.chars().all(char::is_whitespace)
    }
}
#[derive(Clone, Debug)]
pub struct Line {
    pub units: Vec<Unit>,
    /// distance of the baseline from the page's origin, across the reading direction
    pub base: f64,
    pub left: f64,
    pub right: f64,
    pub size: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Left,
    Center,
    Right,
}
#[derive(Clone, Debug)]
pub struct Block {
    /// number of its first letter in drawing order, the same whenever the page is read
    pub id: u32,
    pub lines: Vec<Line>,
    /// unit vectors along the text and upwards, on the page
    pub u: [f64; 2],
    pub n: [f64; 2],
    pub anchor: Anchor,
    /// margins of all lines after the first
    pub left: f64,
    pub right: f64,
    pub justified: bool,
    pub refuse: Option<String>,
}
pub const UP: f64 = 0.78;
pub const DOWN: f64 = 0.24;
impl Block {
    pub fn point(&self, s: f64, t: f64) -> [f64; 2] {
        [self.u[0] * s + self.n[0] * t, self.u[1] * s + self.n[1] * t]
    }
    pub fn text(&self) -> String {
        self.lines
            .iter()
            .flat_map(|l| &l.units)
            .map(|u| u.text.as_str())
            .collect()
    }
}

#[derive(Clone, Copy)]
struct Spot {
    g: usize,
    s: f64,
    t: f64,
    end: f64,
    size: f64,
}
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
/// A gap from here on (in letter heights) separates columns or table cells.
const APART: f64 = 1.5;

pub fn blocks(scan: &Scan) -> Vec<Block> {
    // Text of one direction belongs together; half a degree is finer than any real difference.
    let mut dirs: HashMap<(i32, bool), Vec<usize>> = HashMap::new();
    for (i, g) in scan.glyphs.iter().enumerate() {
        let (lx, ly) = (g.x[0].hypot(g.x[1]), g.y[0].hypot(g.y[1]));
        if !(lx.is_finite()
            && ly.is_finite()
            && lx > 0.2
            && ly > 0.2
            && g.at[0].is_finite()
            && g.at[1].is_finite())
        {
            continue;
        }
        let a = (g.x[1].atan2(g.x[0]).to_degrees() * 2.0).round() as i32;
        let up = g.x[0] * g.y[1] - g.x[1] * g.y[0] > 0.0;
        dirs.entry((if a == -360 { 360 } else { a }, up))
            .or_default()
            .push(i);
    }
    let mut out = vec![];
    for ((_, up), list) in dirs {
        let g = &scan.glyphs[list[0]];
        let l = g.x[0].hypot(g.x[1]);
        let u = [g.x[0] / l, g.x[1] / l];
        let n = if up { [-u[1], u[0]] } else { [u[1], -u[0]] };
        let spots: Vec<Spot> = list
            .iter()
            .map(|&i| {
                let g = &scan.glyphs[i];
                let s = dot(g.at, u);
                Spot {
                    g: i,
                    s,
                    t: dot(g.at, n),
                    end: s + g.advance,
                    size: dot(g.y, n).abs(),
                }
            })
            .collect();
        let lines = lines(scan, spots, &Walls::new(scan, u, n));
        paragraphs(lines, u, n, &mut out);
    }
    out.sort_by_key(|b| b.id);
    hyphens(&mut out);
    for b in &mut out {
        b.refuse = refuse(scan, b);
    }
    anchors(&mut out);
    out
}

/// Drawn lines and frames between cells or labels, as places along the text.
struct Walls(Vec<[f64; 3]>);
impl Walls {
    fn new(scan: &Scan, u: [f64; 2], n: [f64; 2]) -> Walls {
        let mut v = vec![];
        for b in &scan.things {
            let p = [[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]];
            let ends = |d: [f64; 2]| {
                p.iter()
                    .map(|p| dot(*p, d))
                    .fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)))
            };
            let ((l, r), (low, high)) = (ends(u), ends(n));
            // The colored field behind a single word is not a frame, so frames have to be a little taller.
            let least = if r - l < 2.5 {
                high - low
            } else {
                (high - low) / 1.7
            };
            v.push([l, low, low + least]);
            v.push([r, low, low + least]);
        }
        v.sort_by(|a, b| a[0].total_cmp(&b[0]));
        Walls(v)
    }
    fn between(&self, a: &Spot, b: &Spot) -> bool {
        let from = self.0.partition_point(|w| w[0] < a.end - 0.05 * a.size);
        self.0[from..]
            .iter()
            .take_while(|w| w[0] <= b.s + 0.05 * b.size)
            .any(|w| w[1] <= a.t + 0.3 * a.size && w[2] - w[1] >= a.size && w[2] >= a.t)
    }
}
fn apart(scan: &Scan, walls: &Walls, p: &Spot, s: &Spot) -> bool {
    let big = p.size.max(s.size);
    let gap = s.s - p.end;
    if gap > APART * big || s.size > 1.8 * p.size || p.size > 1.8 * s.size {
        return true;
    }
    let clip = |s: &Spot| scan.sites[scan.glyphs[s.g].site].clip;
    gap > 0.16 * big
        && (walls.between(p, s)
            || matches!((clip(p), clip(s)), (Some(a), Some(b))
                if a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1]))
}

fn lines(scan: &Scan, mut v: Vec<Spot>, walls: &Walls) -> Vec<Line> {
    v.sort_by(|a, b| b.t.total_cmp(&a.t));
    let mut rows: Vec<Vec<Spot>> = vec![];
    let mut base = f64::NAN;
    for s in v {
        if (base - s.t).abs() <= 0.06 * s.size {
            rows.last_mut().unwrap().push(s);
        } else {
            base = s.t;
            rows.push(vec![s]);
        }
    }
    // Pieces without large gaps.
    let mut runs: Vec<Vec<Spot>> = vec![];
    for mut r in rows {
        r.sort_by(|a, b| a.s.total_cmp(&b.s).then(a.g.cmp(&b.g)));
        let mut run: Vec<Spot> = vec![];
        for s in r {
            if let Some(p) = run.last() {
                if apart(scan, walls, p, &s) {
                    runs.push(std::mem::take(&mut run));
                }
            }
            run.push(s);
        }
        runs.push(run);
    }
    // Raised and lowered figures belong to the line they stand in.
    let ends = |r: &[Spot]| {
        (
            r[0].s,
            r.iter().map(|x| x.end).fold(f64::MIN, f64::max),
            r[0].t,
            r.iter().map(|x| x.size).fold(0.0, f64::max),
        )
    };
    runs.sort_by(|a, b| ends(b).3.total_cmp(&ends(a).3));
    let mut full: Vec<Vec<Spot>> = vec![];
    let mut index: HashMap<i64, Vec<usize>> = HashMap::new();
    let bucket = |t: f64| (t / 20.0).floor() as i64;
    for r in runs {
        let (a, b, t, size) = ends(&r);
        let near = (bucket(t) - 2..=bucket(t) + 2)
            .flat_map(|k| index.get(&k).into_iter().flatten().copied())
            .filter(|_| r.len() <= 12)
            .find(|&i| {
                let (c, d, base, big) = ends(&full[i]);
                let off = t - base;
                size < 0.85 * big
                    && off.abs() < 0.6 * big
                    && a > c - 0.4 * big
                    && b < d + 0.4 * big + (b - a)
                    && a < d + 0.4 * big
                    // It must stand in a gap, not on top of other letters.
                    && full[i].iter().all(|s| s.end <= a + 0.1 * big || s.s >= b - 0.1 * big)
            });
        match near {
            Some(i) => {
                full[i].extend(r);
                full[i].sort_by(|a, b| a.s.total_cmp(&b.s).then(a.g.cmp(&b.g)));
            }
            None => {
                index.entry(bucket(t)).or_default().push(full.len());
                full.push(r);
            }
        }
    }
    // Raised figures can fill what looked like a wide gap.
    full.sort_by(|a, b| {
        let (a, b) = (ends(a), ends(b));
        ((b.2 * 4.0).round() as i64)
            .cmp(&((a.2 * 4.0).round() as i64))
            .then(a.0.total_cmp(&b.0))
    });
    let mut out: Vec<Vec<Spot>> = vec![];
    for r in full {
        match out.last_mut() {
            Some(p)
                if (p[0].t - r[0].t).abs() < 0.06 * r[0].size
                    && r[0].s >= p[p.len() - 1].s
                    && {
                        let end = p.iter().map(|x| x.end).fold(f64::MIN, f64::max);
                        r[0].s > end - 0.1 * r[0].size
                            && !apart(
                                scan,
                                walls,
                                &Spot {
                                    end,
                                    size: r[0].size,
                                    ..p[0]
                                },
                                &r[0],
                            )
                    } =>
            {
                p.extend(r)
            }
            _ => out.push(r),
        }
    }
    out.into_iter().map(|r| line(scan, r)).collect()
}

fn line(scan: &Scan, r: Vec<Spot>) -> Line {
    // The size that most of the line has; single signs may be larger or smaller.
    let mut sizes: HashMap<i64, f64> = HashMap::new();
    for x in &r {
        *sizes.entry((x.size * 50.0).round() as i64).or_default() += x.end - x.s;
    }
    let size = sizes
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
        .map_or(r[0].size, |x| x.0 as f64 / 50.0);
    let base = r
        .iter()
        .find(|x| (x.size - size).abs() < 0.05 * size)
        .map_or(r[0].t, |x| x.t);
    let mut units: Vec<Unit> = vec![];
    let mut last: Option<(Option<usize>, f64)> = None;
    for s in &r {
        let g = &scan.glyphs[s.g];
        let site = &scan.sites[g.site];
        let text = site.text.font.text(g.code);
        if let Some((span, end)) = last {
            if site.span.is_some() && site.span == span {
                let u = units.last_mut().unwrap();
                u.glyphs.push(s.g);
                u.to = s.end;
                last = Some((span, s.end));
                continue;
            }
            let blank = units.last().is_some_and(Unit::blank)
                || text.is_some_and(|t| t.chars().all(char::is_whitespace));
            if s.s - end > 0.16 * s.size && !blank {
                units.push(Unit {
                    text: " ".into(),
                    glyphs: vec![],
                    from: end,
                    to: s.s,
                    wrap: false,
                });
            }
        }
        let text = match site.span {
            Some(i) => scan.spans[i].text.clone(),
            None => {
                let mut s = String::new();
                for c in text.unwrap_or("\u{fffd}").chars() {
                    match c {
                        '\u{a0}' => s.push(' '),
                        '\u{fb00}'..='\u{fb06}' => {
                            s += ["ff", "fi", "fl", "ffi", "ffl", "st", "st"][c as usize - 0xfb00]
                        }
                        c => s.push(c),
                    }
                }
                s
            }
        };
        if text.is_empty() {
            // Shapes without letters, such as joined marks, go with the letter before them.
            if let Some(u) = units.last_mut() {
                u.glyphs.push(s.g);
                u.to = s.end;
                last = Some((site.span, s.end));
                continue;
            }
        }
        units.push(Unit {
            text,
            glyphs: vec![s.g],
            from: s.s,
            to: s.end,
            wrap: false,
        });
        last = Some((site.span, s.end));
    }
    let seen = |u: &&Unit| !u.blank();
    Line {
        left: units.iter().find(seen).map_or(r[0].s, |u| u.from),
        right: units.iter().rev().find(seen).map_or(r[0].s, |u| u.to),
        units,
        base,
        size,
    }
}

fn width_of_first_word(l: &Line) -> f64 {
    let mut end = l.left;
    for u in l.units.iter().skip_while(|u| u.blank()) {
        if u.blank() {
            break;
        }
        end = u.to;
    }
    end - l.left
}
fn words(l: &Line) -> usize {
    l.units.iter().filter(|u| u.blank()).count() + 1
}
fn space(l: &Line) -> f64 {
    let v: Vec<f64> = l
        .units
        .iter()
        .filter(|u| u.blank())
        .map(|u| u.to - u.from)
        .collect();
    if v.is_empty() {
        0.25 * l.size
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

fn paragraphs(mut v: Vec<Line>, u: [f64; 2], n: [f64; 2], out: &mut Vec<Block>) {
    v.retain(|l| l.units.iter().any(|u| !u.blank()));
    v.sort_by(|a, b| b.base.total_cmp(&a.base).then(a.left.total_cmp(&b.left)));
    // Follow each line to the one below it.
    let mut taken = vec![false; v.len()];
    for i in 0..v.len() {
        if taken[i] {
            continue;
        }
        taken[i] = true;
        let mut group = vec![i];
        loop {
            let last = &v[*group.last().unwrap()];
            let next = (group.last().unwrap() + 1..v.len())
                .take_while(|j| last.base - v[*j].base < 2.2 * last.size)
                .find(|&j| {
                    last.base - v[j].base > 0.7 * last.size
                        && v[j].left < last.right
                        && v[j].right > last.left
                });
            let Some(j) = next.filter(|j| !taken[*j]) else {
                break;
            };
            let (a, b) = (last, &v[j]);
            let step = a.base - b.base;
            let even = group.len() < 2 || {
                let p = &v[group[group.len() - 2]];
                ((p.base - a.base) - step).abs() < 0.08 * a.size
            };
            // The second line may start further left or right than the first; all others stand below each other.
            let aligned = if group.len() == 1 {
                (a.left - b.left).abs() < 4.0 * a.size
            } else {
                (a.left - b.left).abs() < 0.12 * a.size
            };
            let same = (a.size - b.size).abs() < 0.08 * a.size;
            let wide = a.right - a.left > 13.0 * a.size && words(a) >= 3;
            // Only one other line beside this one may be meant.
            let alone = !v.iter().enumerate().any(|(k, l)| {
                k != j
                    && (l.base - b.base).abs() < 0.3 * b.size
                    && l.left < a.right
                    && l.right > a.left
            });
            // A paragraph goes on only if the next word had no room in the line before.
            let limit = group.iter().map(|k| v[*k].right).fold(b.right, f64::max);
            let full = a.right + space(a) * 0.8 + width_of_first_word(b) > limit - 0.02 * a.size;
            if !(even && aligned && same && wide && alone && full) {
                break;
            }
            taken[j] = true;
            group.push(j);
        }
        // Checked again with the final right margin.
        let mut from = 0;
        while from < group.len() {
            let mut to = group.len();
            let limit = group[from..]
                .iter()
                .map(|k| v[*k].right)
                .fold(f64::MIN, f64::max);
            for k in from + 1..group.len() {
                let (a, b) = (&v[group[k - 1]], &v[group[k]]);
                if a.right + space(a) * 0.8 + width_of_first_word(b) <= limit - 0.02 * a.size {
                    to = k;
                    break;
                }
            }
            out.extend(block(
                group[from..to].iter().map(|k| v[*k].clone()).collect(),
                u,
                n,
            ));
            from = to;
        }
    }
}

fn block(mut lines: Vec<Line>, u: [f64; 2], n: [f64; 2]) -> Option<Block> {
    let id = lines
        .iter()
        .flat_map(|l| &l.units)
        .flat_map(|u| &u.glyphs)
        .min()
        .copied()?;
    let right = lines.iter().map(|l| l.right).fold(f64::MIN, f64::max);
    let left = lines[1.min(lines.len() - 1)].left;
    let k = lines.len();
    let size = lines[0].size;
    let justified = k > 2
        && lines[..k - 1]
            .iter()
            .all(|l| (l.right - right).abs() < 0.1 * size);
    // The line break itself is written as one space.
    for l in &mut lines[..k - 1] {
        while l.units.last().is_some_and(Unit::blank) && l.units.len() > 1 {
            let e = l.units.pop().unwrap();
            if let Some(p) = l.units.last_mut().filter(|p| p.blank()) {
                p.glyphs.extend(e.glyphs);
                p.to = e.to;
            } else {
                l.units.push(Unit {
                    wrap: true,
                    text: " ".into(),
                    ..e
                });
                break;
            }
        }
        if !l.units.last().is_some_and(|u| u.wrap) {
            let joined = l
                .units
                .last()
                .is_some_and(|u| u.text.ends_with(['-', '\u{ad}', '\u{2010}']));
            l.units.push(Unit {
                text: if joined { "" } else { " " }.into(),
                glyphs: vec![],
                from: l.right,
                to: l.right,
                wrap: true,
            });
        }
    }
    Some(Block {
        id: id as u32,
        lines,
        u,
        n,
        anchor: Anchor::Left,
        left,
        right,
        justified,
        refuse: None,
    })
}

/// A hyphen at the end of a line is mostly there only because the word was divided. It becomes a soft hyphen, which
/// shows only where a line ends. If the word is written with a hyphen elsewhere on the page, it stays one.
fn hyphens(v: &mut [Block]) {
    let trim = |s: &str| {
        s.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let mut known = HashSet::new();
    for b in v.iter() {
        for l in &b.lines {
            let t: String = l.units.iter().map(|u| u.text.as_str()).collect();
            let mut words: Vec<&str> = t.split_whitespace().collect();
            if t.trim_end().ends_with(['-', '\u{2010}']) {
                words.pop();
            }
            known.extend(words.iter().filter(|w| w.contains('-')).map(|w| trim(w)));
        }
    }
    for b in v.iter_mut() {
        for i in 1..b.lines.len() {
            let after: String = b.lines[i]
                .units
                .iter()
                .take_while(|u| !u.blank())
                .map(|u| u.text.as_str())
                .collect();
            let l = &mut b.lines[i - 1].units;
            let Some(k) = l.len().checked_sub(2) else {
                continue;
            };
            if !(l[k + 1].wrap && l[k + 1].text.is_empty())
                || !matches!(&l[k].text[..], "-" | "\u{2010}")
            {
                continue;
            }
            let from = l[..k].iter().rposition(Unit::blank).map_or(0, |x| x + 1);
            let before: String = l[from..k].iter().map(|u| u.text.as_str()).collect();
            let small = |c: Option<char>| c.is_some_and(char::is_lowercase);
            if small(before.chars().last())
                && small(after.chars().next())
                && !known.contains(&trim(&format!("{before}-{after}")))
            {
                l[k].text = "\u{ad}".into();
            }
        }
    }
}

fn refuse(scan: &Scan, b: &Block) -> Option<String> {
    let glyphs = || {
        b.lines
            .iter()
            .flat_map(|l| &l.units)
            .flat_map(|u| &u.glyphs)
    };
    for g in glyphs() {
        let s = &scan.sites[scan.glyphs[*g].site];
        if let Some(r) = s.text.font.refuse {
            return Some(r.into());
        }
        if s.text.mode == 3 {
            return Some("This is a scan: the letters you see are a picture, with invisible text behind it for searching. A picture cannot be edited as text.".into());
        }
        if s.text.mode > 3 {
            return Some("This text also cuts out a shape and cannot be changed.".into());
        }
    }
    let t = b.text();
    if t.chars()
        .any(|c| matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefc))
    {
        return Some(
            "Text that runs from right to left, such as Arabic or Hebrew, cannot be changed yet."
                .into(),
        );
    }
    let (bad, all) = t
        .chars()
        .filter(|c| !c.is_whitespace())
        .fold((0, 0), |a, c| {
            let lost = c == '\u{fffd}' || c.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&c);
            (a.0 + lost as usize, a.1 + 1)
        });
    if bad * 5 > all {
        return Some(
            "The file does not say which letters these shapes are, so the text cannot be changed."
                .into(),
        );
    }
    // Some programs draw text twice to make it look bold.
    for l in &b.lines {
        let mut twice = 0;
        for w in l.units.windows(2) {
            let wide = (w[0].to - w[0].from).min(w[1].to - w[1].from);
            twice += (w[0].to - w[1].from > 0.6 * wide && wide > 0.1 * l.size) as usize;
        }
        if twice * 3 > l.units.len() {
            return Some("These letters are drawn on top of each other, so the text cannot be changed safely.".into());
        }
    }
    None
}

/// Finds out which side of a single line stays in place, by looking at the lines above and below.
fn anchors(v: &mut [Block]) {
    let info: Vec<_> = v
        .iter()
        .map(|b| {
            let l = &b.lines[0];
            (b.u, l.base, l.left, l.right, l.size, b.lines.len())
        })
        .collect();
    for (i, b) in v.iter_mut().enumerate() {
        let (u, base, l, r, size, n) = info[i];
        if n > 1 {
            continue;
        }
        let tol = 0.06 * size;
        let (mut left, mut right, mut mid) = (0, 0, 0);
        for (j, o) in info.iter().enumerate() {
            if i == j
                || (dot(o.0, u) - 1.0).abs() > 1e-4
                || (o.1 - base).abs() > 4.0 * size
                || (o.1 - base).abs() < 0.5 * size
            {
                continue;
            }
            if (o.2 - l).abs() < tol {
                left += 1;
            } else if (o.3 - r).abs() < tol {
                right += 1;
            } else if (o.2 + o.3 - l - r).abs() < 2.0 * tol {
                mid += 1;
            }
        }
        if left == 0 && right + mid > 0 {
            b.anchor = if right >= mid {
                Anchor::Right
            } else {
                Anchor::Center
            };
        }
    }
}
