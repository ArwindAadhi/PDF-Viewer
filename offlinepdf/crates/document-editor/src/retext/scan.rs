//! Follows the drawing operators of a page and records where every letter stands and which bytes drew it.
use super::font::Font;
use super::lex::{self, Op, Tok};
use crate::{deref, name_of, num, rect_of, string_of};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub type M = [f64; 6];
pub const ONE: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
/// First `a`, then `b`.
pub fn mul(a: M, b: M) -> M {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}
pub fn at(m: M, x: f64, y: f64) -> [f64; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}
pub fn inverse(m: M) -> Option<M> {
    let d = m[0] * m[3] - m[1] * m[2];
    if !d.is_finite() || d.abs() < 1e-12 {
        return None;
    }
    let r = [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d, 0.0, 0.0];
    let o = at(r, m[4], m[5]);
    Some([r[0], r[1], r[2], r[3], -o[0], -o[1]])
}
pub type Box4 = [f64; 4];
pub fn hull(pts: impl IntoIterator<Item = [f64; 2]>) -> Box4 {
    pts.into_iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        })
}
fn rect(m: M, r: Box4) -> Box4 {
    hull([(0, 1), (2, 1), (0, 3), (2, 3)].map(|(x, y)| at(m, r[x], r[y])))
}

#[derive(Clone)]
pub struct Text {
    pub font: Rc<Font>,
    pub size: f64,
    pub tc: f64,
    pub tw: f64,
    /// horizontal scaling, 1 is normal
    pub th: f64,
    pub rise: f64,
    pub mode: i64,
    leading: f64,
}
#[derive(Clone)]
struct State {
    ctm: M,
    text: Text,
    /// how the letters are painted, for telling styles apart
    paint: Rc<Vec<u8>>,
    clip: Option<Box4>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Code(u32),
    Kern(f64),
}
/// One operator that shows text.
pub struct Site {
    pub stream: usize,
    pub op: usize,
    pub text: Text,
    pub paint: Rc<Vec<u8>>,
    pub ctm: M,
    /// text matrix at the start of the operator, and that of the line
    pub tm: M,
    pub line: M,
    pub items: Vec<Item>,
    /// distance covered, before horizontal scaling is undone
    pub total: f64,
    pub clip: Option<Box4>,
    /// marked content that gives this text another wording
    pub span: Option<usize>,
    pub mcid: Option<i64>,
}
pub struct Glyph {
    pub site: usize,
    pub item: usize,
    pub code: u32,
    /// start of the letter on the page, including a raised baseline
    pub at: [f64; 2],
    /// one em along the baseline and one em up, on the page
    pub x: [f64; 2],
    pub y: [f64; 2],
    /// distance to where the next letter starts
    pub advance: f64,
}
pub struct Span {
    pub stream: usize,
    pub op: usize,
    pub text: String,
}
/// A page's contents or a form drawn inside it.
pub struct Part {
    pub bytes: Vec<u8>,
    pub ops: Vec<Op>,
    pub res: Dictionary,
    /// where the form is drawn, and what it is called there
    pub parent: Option<(usize, usize)>,
    pub form: Option<ObjectId>,
}
#[derive(Default)]
pub struct Scan {
    pub parts: Vec<Part>,
    pub sites: Vec<Site>,
    pub glyphs: Vec<Glyph>,
    pub spans: Vec<Span>,
    /// pictures and lines that text could run into
    pub things: Vec<Box4>,
    /// a picture covers most of the page
    pub pictures: Vec<Box4>,
}
/// No honest page unpacks to more.
pub const LIMIT: usize = 256 << 20;
const MAX_GLYPHS: usize = 300_000;

pub fn dict_of(doc: &Document, d: &Dictionary, k: &[u8]) -> Option<Dictionary> {
    deref(doc, d.get(k).ok()?).as_dict().ok().cloned()
}

/// All content streams of a page as one.
pub fn contents(doc: &Document, page: &Dictionary) -> Option<Vec<u8>> {
    let c = deref(doc, page.get(b"Contents").ok()?);
    let list: Vec<&Object> = match c {
        Object::Array(a) => a.iter().map(|x| deref(doc, x)).collect(),
        o => vec![o],
    };
    let mut out = vec![];
    for o in list {
        if let Object::Stream(s) = o {
            if s.dict.has(b"Filter") {
                out.extend(s.decompressed_content_with_limit(LIMIT).ok()?);
            } else {
                out.extend_from_slice(&s.content);
            }
            out.push(b'\n');
        }
    }
    Some(out)
}

struct Reader<'a> {
    doc: &'a Document,
    out: Scan,
    fonts: HashMap<ObjectId, Rc<Font>>,
    none: Rc<Font>,
    runs: usize,
}

pub fn scan(doc: &Document, page: &Dictionary) -> Option<Scan> {
    let none = Rc::new(Font::unknown(b""));
    let mut r = Reader {
        doc,
        out: Scan::default(),
        fonts: HashMap::new(),
        none: none.clone(),
        runs: 0,
    };
    let start = State {
        ctm: ONE,
        text: Text {
            font: none,
            size: 0.0,
            tc: 0.0,
            tw: 0.0,
            th: 1.0,
            rise: 0.0,
            mode: 0,
            leading: 0.0,
        },
        paint: Rc::new(b"0 g".to_vec()),
        clip: None,
    };
    let bytes = contents(doc, page)?;
    let res = dict_of(doc, page, b"Resources").unwrap_or_default();
    r.part(
        Part {
            ops: lex::ops(&bytes),
            bytes,
            res,
            parent: None,
            form: None,
        },
        start,
        0,
        (None, None),
    );
    Some(r.out)
}

impl Reader<'_> {
    fn font(&mut self, res: &Dictionary, name: &[u8]) -> Rc<Font> {
        let Some(fonts) = dict_of(self.doc, res, b"Font") else {
            return self.none.clone();
        };
        let Ok(o) = fonts.get(name) else {
            return self.none.clone();
        };
        let id = o.as_reference().ok();
        if let Some(f) = id
            .and_then(|i| self.fonts.get(&i))
            .filter(|f| f.res == name)
        {
            return f.clone();
        }
        let Ok(d) = deref(self.doc, o).as_dict() else {
            return self.none.clone();
        };
        let f = Rc::new(Font::read(self.doc, name, d));
        if let Some(i) = id {
            self.fonts.insert(i, f.clone());
        }
        f
    }

    fn part(
        &mut self,
        part: Part,
        start: State,
        depth: usize,
        marks: (Option<usize>, Option<i64>),
    ) {
        let here = self.out.parts.len();
        self.runs += 1;
        let mut s = start;
        let mut stack: Vec<State> = vec![];
        let (mut tm, mut line) = (ONE, ONE);
        let mut marked = vec![marks];
        // The path being built, in page space.
        let (mut path, mut cur): (Vec<Box4>, Option<Box4>) = (vec![], None);
        let mut clipping = false;
        let mut fonts: HashMap<Vec<u8>, Rc<Font>> = HashMap::new();
        let mut inner = vec![];
        let ops = part.ops;
        self.out.parts.push(Part {
            bytes: part.bytes,
            ops: vec![],
            res: part.res,
            parent: part.parent,
            form: part.form,
        });
        let res = self.out.parts[here].res.clone();
        for (i, o) in ops.iter().enumerate() {
            if self.out.glyphs.len() > MAX_GLYPHS {
                break;
            }
            let n = |k: usize| o.args.get(k).and_then(Tok::num).unwrap_or(0.0);
            let six = || [n(0), n(1), n(2), n(3), n(4), n(5)];
            match &o.name[..] {
                b"q" => {
                    if stack.len() < 500 {
                        stack.push(s.clone());
                    }
                }
                b"Q" => {
                    if let Some(p) = stack.pop() {
                        s = p;
                    }
                }
                b"cm" => s.ctm = mul(six(), s.ctm),
                b"BT" => (tm, line) = (ONE, ONE),
                b"Tf" => {
                    if let Some(name) = o.args.first().and_then(Tok::name) {
                        s.text.font = match fonts.get(name) {
                            Some(f) => f.clone(),
                            None => {
                                let f = self.font(&res, name);
                                fonts.insert(name.to_vec(), f.clone());
                                f
                            }
                        };
                    }
                    s.text.size = n(1);
                }
                b"Tc" => s.text.tc = n(0),
                b"Tw" => s.text.tw = n(0),
                b"Tz" => s.text.th = n(0) / 100.0,
                b"TL" => s.text.leading = n(0),
                b"Ts" => s.text.rise = n(0),
                b"Tr" => s.text.mode = n(0) as i64,
                b"gs" => {
                    let g = o.args.first().and_then(Tok::name).and_then(|k| {
                        dict_of(self.doc, &dict_of(self.doc, &res, b"ExtGState")?, k)
                    });
                    if g.is_some_and(|g| g.has(b"Font")) {
                        s.text.font = self.none.clone();
                    }
                }
                b"Td" | b"TD" => {
                    if o.name == b"TD" {
                        s.text.leading = -n(1);
                    }
                    line = mul([1.0, 0.0, 0.0, 1.0, n(0), n(1)], line);
                    tm = line;
                }
                b"Tm" => {
                    line = six();
                    tm = line;
                }
                b"T*" => {
                    line = mul([1.0, 0.0, 0.0, 1.0, 0.0, -s.text.leading], line);
                    tm = line;
                }
                b"Tj" | b"TJ" | b"'" | b"\"" => {
                    if o.name == b"\"" {
                        s.text.tw = n(0);
                        s.text.tc = n(1);
                    }
                    if o.name == b"'" || o.name == b"\"" {
                        line = mul([1.0, 0.0, 0.0, 1.0, 0.0, -s.text.leading], line);
                        tm = line;
                    }
                    let (span, mcid) = *marked.last().unwrap();
                    self.show(o, i, here, &s, &mut tm, line, span, mcid);
                }
                b"g" | b"rg" | b"k" | b"cs" | b"sc" | b"scn" => {
                    let raw = self.out.parts[here].bytes[o.start..o.end].to_vec();
                    s.paint = Rc::new(if o.name.starts_with(b"sc") {
                        // The color space chosen before belongs to it.
                        let mut p = (*s.paint).clone();
                        if let Some(e) = p.windows(3).position(|w| w == b" cs") {
                            p.truncate(e + 3);
                        } else {
                            p.clear();
                        }
                        p.push(b' ');
                        p.extend(raw);
                        p
                    } else {
                        raw
                    });
                }
                b"BMC" => {
                    let top = *marked.last().unwrap();
                    marked.push(top);
                }
                b"BDC" => {
                    let (mut span, mut mcid) = *marked.last().unwrap();
                    let (actual, id) = match o.args.get(1) {
                        Some(Tok::Dict(d)) => (
                            d.iter().find(|k| k.0 == b"ActualText").and_then(|k| {
                                if let Tok::Str(b) = &k.1 {
                                    Some(string_of(&Object::String(
                                        b.clone(),
                                        lopdf::StringFormat::Literal,
                                    )))
                                } else {
                                    None
                                }
                            }),
                            d.iter().find(|k| k.0 == b"MCID").and_then(|k| k.1.num()),
                        ),
                        Some(Tok::Name(k)) => {
                            let p = dict_of(self.doc, &res, b"Properties")
                                .and_then(|p| dict_of(self.doc, &p, k));
                            (
                                p.as_ref()
                                    .and_then(|p| p.get(b"ActualText").ok())
                                    .map(|t| string_of(deref(self.doc, t))),
                                p.as_ref()
                                    .and_then(|p| num(deref(self.doc, p.get(b"MCID").ok()?)))
                                    .map(f64::from),
                            )
                        }
                        _ => (None, None),
                    };
                    if let Some(t) = actual {
                        self.out.spans.push(Span {
                            stream: here,
                            op: i,
                            text: t,
                        });
                        span = Some(self.out.spans.len() - 1);
                    }
                    if let Some(m) = id {
                        mcid = Some(m as i64);
                    }
                    marked.push((span, mcid));
                }
                b"EMC" => {
                    if marked.len() > 1 {
                        marked.pop();
                    }
                }
                b"re" => path.push(rect(s.ctm, [n(0), n(1), n(0) + n(2), n(1) + n(3)])),
                b"m" => {
                    path.extend(cur.take());
                    cur = Some(hull([at(s.ctm, n(0), n(1))]));
                }
                b"l" | b"c" | b"v" | b"y" => {
                    let b = cur.unwrap_or([f64::MAX, f64::MAX, f64::MIN, f64::MIN]);
                    let pts =
                        o.args.as_chunks::<2>().0.iter().map(|p| {
                            at(s.ctm, p[0].num().unwrap_or(0.0), p[1].num().unwrap_or(0.0))
                        });
                    cur = Some(hull(
                        pts.chain([[b[0], b[1]], [b[2], b[3]]])
                            .filter(|p| p[0].abs() < 1e300 && p[1].abs() < 1e300),
                    ));
                }
                b"W" | b"W*" => clipping = true,
                b"n" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => {
                    path.extend(cur.take());
                    if clipping {
                        let b = hull(path.iter().flat_map(|b| [[b[0], b[1]], [b[2], b[3]]]));
                        s.clip = Some(cut(s.clip, b));
                    }
                    if o.name != b"n" && self.out.things.len() < 50_000 {
                        self.out.things.append(&mut path);
                    }
                    path.clear();
                    clipping = false;
                }
                b"ID" => {
                    let b = rect(s.ctm, [0.0, 0.0, 1.0, 1.0]);
                    self.out.pictures.push(b);
                }
                b"Do" => {
                    let Some(k) = o.args.first().and_then(Tok::name) else {
                        continue;
                    };
                    let id = dict_of(self.doc, &res, b"XObject")
                        .and_then(|x| x.get(k).ok()?.as_reference().ok());
                    let Some((id, Ok(Object::Stream(x)))) =
                        id.map(|id| (id, self.doc.get_object(id)))
                    else {
                        continue;
                    };
                    match x.dict.get(b"Subtype").map(name_of).as_deref() {
                        Ok("Image") => {
                            let b = rect(s.ctm, [0.0, 0.0, 1.0, 1.0]);
                            self.out.pictures.push(b);
                        }
                        Ok("Form") if depth < 12 && self.runs + inner.len() < 3000 => {
                            // Letters are numbered in drawing order, so the form is read at once.
                            let bytes = if x.dict.has(b"Filter") {
                                x.decompressed_content_with_limit(LIMIT).unwrap_or_default()
                            } else {
                                x.content.clone()
                            };
                            let m: Vec<f64> = x
                                .dict
                                .get(b"Matrix")
                                .ok()
                                .and_then(|m| deref(self.doc, m).as_array().ok())
                                .into_iter()
                                .flatten()
                                .filter_map(|v| num(deref(self.doc, v)).map(f64::from))
                                .collect();
                            let mut st = s.clone();
                            st.ctm = mul(m.try_into().unwrap_or(ONE), s.ctm);
                            if let Some(b) = rect_of(self.doc, x.dict.get(b"BBox").ok()) {
                                st.clip = Some(cut(s.clip, rect(st.ctm, b.map(f64::from))));
                            }
                            let sub = Part {
                                ops: lex::ops(&bytes),
                                bytes,
                                res: dict_of(self.doc, &x.dict, b"Resources")
                                    .unwrap_or_else(|| res.clone()),
                                parent: Some((here, i)),
                                form: Some(id),
                            };
                            let top = *marked.last().unwrap();
                            inner.push(());
                            self.part(sub, st, depth + 1, top);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        self.out.parts[here].ops = ops;
    }

    #[allow(clippy::too_many_arguments)]
    fn show(
        &mut self,
        o: &Op,
        op: usize,
        stream: usize,
        s: &State,
        tm: &mut M,
        line: M,
        span: Option<usize>,
        mcid: Option<i64>,
    ) {
        let t = &s.text;
        let mut items = vec![];
        let mut add = |t: &Tok| match t {
            Tok::Str(b) => items.extend(
                b.chunks(s.text.font.bytes)
                    .map(|c| Item::Code(c.iter().fold(0, |v, x| v << 8 | *x as u32))),
            ),
            Tok::Num(k) => items.push(Item::Kern(*k)),
            _ => {}
        };
        match o.args.last() {
            Some(Tok::Arr(v)) => v.iter().for_each(add),
            Some(t) => add(t),
            None => {}
        }
        let site = self.out.sites.len();
        let start = *tm;
        let mut x = 0.0;
        for (i, it) in items.iter().enumerate() {
            let step = match it {
                Item::Kern(k) => -k / 1000.0 * t.size * t.th,
                Item::Code(c) => {
                    let m = mul([1.0, 0.0, 0.0, 1.0, x, 0.0], mul(start, s.ctm));
                    let step = t.step(*c);
                    let o = at(m, 0.0, t.rise);
                    let v = |a: f64, b: f64| [m[0] * a + m[2] * b, m[1] * a + m[3] * b];
                    let u = v(1.0, 0.0);
                    self.out.glyphs.push(Glyph {
                        site,
                        item: i,
                        code: *c,
                        at: o,
                        x: v(t.size * t.th, 0.0),
                        y: v(0.0, t.size),
                        advance: step * u[0].hypot(u[1]),
                    });
                    step
                }
            };
            x += step;
        }
        *tm = mul([1.0, 0.0, 0.0, 1.0, x, 0.0], start);
        self.out.sites.push(Site {
            stream,
            op,
            text: t.clone(),
            paint: s.paint.clone(),
            ctm: s.ctm,
            tm: start,
            line,
            items,
            total: x,
            clip: s.clip,
            span,
            mcid,
        });
    }
}
impl Text {
    /// Distance from one letter to the next in text space.
    pub fn step(&self, c: u32) -> f64 {
        let space = self.font.bytes == 1 && c == 32;
        (self.font.width(c) * self.size + self.tc + if space { self.tw } else { 0.0 }) * self.th
    }
}
fn cut(a: Option<Box4>, b: Box4) -> Box4 {
    match a {
        Some(a) => [
            a[0].max(b[0]),
            a[1].max(b[1]),
            a[2].min(b[2]),
            a[3].min(b[3]),
        ],
        None => b,
    }
}

/// Marked parts of the page whose text is given a second time in the document's structure.
pub fn mcids(s: &Scan, sites: &HashSet<usize>) -> HashSet<i64> {
    sites.iter().filter_map(|i| s.sites[*i].mcid).collect()
}
