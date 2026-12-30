//! What a font of the document can do: which characters its codes stand for, how wide they are, and whether the
//! shapes are really in the file.
use super::lex::{self, Tok};
use super::tables;
use crate::{deref, name_of, num};
use lopdf::{Dictionary, Document, Object};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use ttf_parser::{cff, Face, GlyphId, OutlineBuilder};

type Names = (HashMap<&'static str, char>, HashMap<char, &'static str>);
/// Character for a glyph name, and the usual name for a character.
pub fn names() -> &'static Names {
    static N: OnceLock<Names> = OnceLock::new();
    N.get_or_init(|| {
        let (mut a, mut b) = (HashMap::new(), HashMap::new());
        for l in tables::NAMES.lines() {
            let Some((n, c)) = l.split_once(' ') else {
                continue;
            };
            let Some(c) = u32::from_str_radix(c, 16).ok().and_then(char::from_u32) else {
                continue;
            };
            a.insert(n, c);
            b.entry(c).or_insert(n);
        }
        (a, b)
    })
}
fn text_of_name(n: &str) -> Option<String> {
    let n = n.split('.').next().filter(|n| !n.is_empty())?;
    if let Some(c) = names().0.get(n) {
        return Some(c.to_string());
    }
    if n.contains('_') {
        return n.split('_').map(text_of_name).collect();
    }
    let hex = |s: &str| {
        u32::from_str_radix(s, 16)
            .ok()
            .and_then(char::from_u32)
            .map(String::from)
    };
    match n.strip_prefix("uni") {
        Some(h) if h.len() >= 4 && h.is_ascii() => h
            .as_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| hex(std::str::from_utf8(p).ok()?))
            .collect(),
        _ => n
            .strip_prefix('u')
            .filter(|h| (4..=6).contains(&h.len()))
            .and_then(hex),
    }
}

#[derive(Default)]
struct Bounds(Option<[f32; 4]>);
impl Bounds {
    fn add(&mut self, x: f32, y: f32) {
        let b = self.0.get_or_insert([x, y, x, y]);
        *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
}
impl OutlineBuilder for Bounds {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn quad_to(&mut self, _: f32, _: f32, x: f32, y: f32) {
        self.add(x, y);
    }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
        self.add(x, y);
    }
    fn close(&mut self) {}
}

/// The font file inside the document.
pub enum Program {
    /// TrueType or OpenType
    Sfnt(Arc<Vec<u8>>),
    Cff(Arc<Vec<u8>>),
    Type1(Type1),
    /// names of the drawing procedures
    Type3(HashSet<String>),
    /// the font is only named
    None,
    Unreadable,
}
#[derive(Default)]
pub struct Type1 {
    glyphs: HashSet<String>,
    encoding: HashMap<u8, String>,
}
impl Type1 {
    fn parse(b: &[u8]) -> Option<Type1> {
        let at = b.windows(5).position(|w| w == b"eexec")? + 5;
        let mut t = Type1::default();
        let clear = String::from_utf8_lossy(&b[..at]);
        if let Some(e) = clear.find("/Encoding") {
            let words: Vec<&str> = clear[e..].split_whitespace().collect();
            for w in words.windows(4).take(4000) {
                if w[0] == "dup" && w[3].starts_with("put") {
                    if let (Ok(c), Some(n)) = (w[1].parse::<u8>(), w[2].strip_prefix('/')) {
                        t.encoding.insert(c, n.into());
                    }
                }
            }
            if clear[e..].starts_with("/Encoding StandardEncoding") {
                for (c, u) in tables::STANDARD.iter().enumerate().filter(|x| *x.1 != 0) {
                    if let Some(n) = char::from_u32(*u as u32).and_then(|u| names().1.get(&u)) {
                        t.encoding.insert(c as u8, n.to_string());
                    }
                }
            }
        }
        let mut data = &b[at..];
        while data.first().is_some_and(|c| matches!(c, 9 | 10 | 13 | 32)) {
            data = &data[1..];
        }
        let plain: Vec<u8> = if data.iter().take(4).all(u8::is_ascii_hexdigit) {
            let h: Vec<u8> = data
                .iter()
                .filter_map(|c| (*c as char).to_digit(16).map(|v| v as u8))
                .collect();
            decrypt(h.as_chunks::<2>().0.iter().map(|p| p[0] * 16 + p[1]), 55665)
        } else {
            decrypt(data.iter().copied(), 55665)
        };
        let mut i = plain.windows(12).position(|w| w == b"/CharStrings")? + 12;
        // Each entry is "/name length RD bytes ND".
        while let Some(p) = plain[i..].iter().position(|c| *c == b'/') {
            let head = &plain[i + p + 1..(i + p + 80).min(plain.len())];
            let mut w = head.split(|c| *c == b' ');
            let (Some(n), Some(l), Some(rd)) = (w.next(), w.next(), w.next()) else {
                break;
            };
            let Some(len) = std::str::from_utf8(l)
                .ok()
                .and_then(|l| l.parse::<usize>().ok())
            else {
                if t.glyphs.is_empty() {
                    i += p + 1;
                    continue;
                }
                break;
            };
            t.glyphs.insert(String::from_utf8_lossy(n).into_owned());
            i += p + 1 + n.len() + l.len() + rd.len() + 3 + len;
            if i >= plain.len() {
                break;
            }
        }
        (!t.glyphs.is_empty()).then_some(t)
    }
}
fn decrypt(b: impl Iterator<Item = u8>, mut r: u16) -> Vec<u8> {
    b.map(|c| {
        let p = c ^ (r >> 8) as u8;
        r = (c as u16)
            .wrapping_add(r)
            .wrapping_mul(52845)
            .wrapping_add(22719);
        p
    })
    .skip(4)
    .collect()
}

/// Looks and measures used to find a font that resembles this one.
#[derive(Clone, Debug, Default)]
pub struct Traits {
    /// without the six letters of a subset
    pub name: String,
    pub weight: u16,
    pub italic: bool,
    pub serif: bool,
    pub fixed: bool,
    /// height of a small x in ems
    pub x_height: Option<f32>,
}

pub struct Font {
    /// what the content stream calls it
    pub res: Vec<u8>,
    pub traits: Traits,
    /// bytes of one code
    pub bytes: usize,
    pub program: Program,
    /// why text in this font cannot be changed
    pub refuse: Option<&'static str>,
    text: HashMap<u32, String>,
    codes: HashMap<char, Vec<u32>>,
    widths: HashMap<u32, f64>,
    default: Option<f64>,
    /// glyph names of a simple font
    glyph: HashMap<u32, String>,
    cid: bool,
    symbolic: bool,
    encoded: bool,
    /// code to character id; None if they are equal
    cmap: Option<HashMap<u32, u32>>,
    gids: Option<Vec<u8>>,
    /// glyph of each character id, for CFF fonts that number them
    cff_cids: OnceLock<HashMap<u16, u16>>,
}

const VERTICAL: &str = "Text that runs from top to bottom cannot be changed.";
const CODES: &str = "This text uses a kind of character codes that cannot be changed yet.";

fn bytes_of(doc: &Document, o: Option<&Object>) -> Option<Vec<u8>> {
    match deref(doc, o?) {
        Object::Stream(s) => s
            .decompressed_content_with_limit(super::scan::LIMIT)
            .ok()
            .or_else(|| (!s.dict.has(b"Filter")).then(|| s.content.clone())),
        _ => None,
    }
}
fn dict<'a>(doc: &'a Document, d: &'a Dictionary, k: &[u8]) -> Option<&'a Dictionary> {
    match deref(doc, d.get(k).ok()?) {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}
fn code(b: &[u8]) -> u32 {
    b.iter().fold(0, |v, c| v << 8 | *c as u32)
}
fn utf16(b: &[u8]) -> String {
    if b.len() == 1 {
        return (b[0] as char).to_string();
    }
    String::from_utf16_lossy(
        &b.as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_be_bytes(*p))
            .collect::<Vec<_>>(),
    )
}
/// Codes and their text from a ToUnicode table.
fn to_unicode(b: &[u8]) -> HashMap<u32, String> {
    let mut m = HashMap::new();
    for o in lex::ops(b) {
        match &o.name[..] {
            b"endbfchar" => {
                for p in o.args.as_chunks::<2>().0 {
                    if let [Tok::Str(c), Tok::Str(t)] = p {
                        m.insert(code(c), utf16(t));
                    }
                }
            }
            b"endbfrange" => {
                for p in o.args.as_chunks::<3>().0 {
                    let [Tok::Str(a), Tok::Str(b), to] = p else {
                        continue;
                    };
                    let (a, b) = (code(a), code(b).min(code(a).saturating_add(65535)));
                    match to {
                        Tok::Str(t) if !t.is_empty() => {
                            for (i, c) in (a..=b).enumerate() {
                                let mut t = t.clone();
                                let n = t.len();
                                let last = if n > 1 {
                                    u16::from_be_bytes([t[n - 2], t[n - 1]])
                                } else {
                                    t[0] as u16
                                }
                                .wrapping_add(i as u16);
                                if n > 1 {
                                    t[n - 2..].copy_from_slice(&last.to_be_bytes());
                                } else {
                                    t[0] = last as u8;
                                }
                                m.insert(c, utf16(&t));
                            }
                        }
                        Tok::Arr(v) => {
                            for (c, t) in (a..=b).zip(v) {
                                if let Tok::Str(t) = t {
                                    m.insert(c, utf16(t));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    m.retain(|_, t| !t.is_empty() && !t.contains('\0'));
    m
}

impl Font {
    pub fn unknown(res: &[u8]) -> Font {
        Font {
            res: res.to_vec(),
            traits: Traits::default(),
            bytes: 1,
            program: Program::Unreadable,
            refuse: Some("The font of this text is missing in the file."),
            text: HashMap::new(),
            codes: HashMap::new(),
            widths: HashMap::new(),
            default: Some(0.5),
            glyph: HashMap::new(),
            cid: false,
            symbolic: false,
            encoded: false,
            cmap: None,
            gids: None,
            cff_cids: OnceLock::new(),
        }
    }
    pub fn read(doc: &Document, res: &[u8], d: &Dictionary) -> Font {
        let mut f = Font::unknown(res);
        f.refuse = None;
        f.default = None;
        let kind = d.get(b"Subtype").map(name_of).unwrap_or_default();
        if kind == "Type0" {
            f.composite(doc, d);
        } else {
            f.simple(doc, d, &kind);
        }
        if let Some(t) = bytes_of(doc, d.get(b"ToUnicode").ok()) {
            f.text.extend(to_unicode(&t));
        }
        let mut all: Vec<_> = f.text.iter().map(|(c, t)| (*c, t.clone())).collect();
        all.sort();
        for (c, t) in all {
            let mut i = t.chars();
            if let (Some(ch), None) = (i.next(), i.next()) {
                f.codes.entry(ch).or_default().push(c);
            }
        }
        f
    }

    fn describe(&mut self, doc: &Document, base: &str, desc: Option<&Dictionary>) {
        let name = match base.split_once('+') {
            Some((tag, n)) if tag.len() == 6 => n,
            _ => base,
        };
        let low = name.to_lowercase();
        let get = |k: &[u8]| desc.and_then(|d| num(deref(doc, d.get(k).ok()?)));
        let flags = get(b"Flags").unwrap_or(0.0) as u32;
        let t = &mut self.traits;
        t.name = name.into();
        t.weight = [
            ("semibold", 600),
            ("demi", 600),
            ("extrabold", 800),
            ("black", 900),
            ("heavy", 900),
            ("bold", 700),
            ("semilight", 350),
            ("light", 300),
            ("medium", 500),
        ]
        .iter()
        .find(|k| low.contains(k.0))
        .map(|k| k.1)
        // Short forms that some foundries and publishers use.
        .or((low.contains("-medi")
            || low.contains("cmbx")
            || low.ends_with(".b")
            || low.ends_with(".bi"))
        .then_some(700))
        .or(get(b"FontWeight")
            .filter(|w| (100.0..=900.0).contains(w))
            .map(|w| w as u16))
        .unwrap_or(
            if flags & (1 << 18) != 0 || get(b"StemV").is_some_and(|v| (125.0..400.0).contains(&v))
            {
                700
            } else {
                400
            },
        );
        t.italic = low.contains("italic")
            || low.contains("oblique")
            || low.ends_with(".i")
            || low.ends_with(".bi")
            || flags & 64 != 0
            || get(b"ItalicAngle").is_some_and(|a| a.abs() > 1.0);
        t.fixed = flags & 1 != 0
            || ["courier", "mono", "cmtt", "consolas"]
                .iter()
                .any(|k| low.contains(k));
        t.serif = flags & 2 != 0
            || low.starts_with("cmr")
            || low.starts_with("cmb")
            || low.starts_with("cmti")
            || ([
                "times",
                "georgia",
                "garamond",
                "serif",
                "roman",
                "cambria",
                "bookman",
                "nimbusrom",
                "palatino",
                "minion",
                "century",
                "charter",
                "utopia",
                "libertin",
                "baskerville",
                "caslon",
            ]
            .iter()
            .any(|k| low.contains(k))
                && !low.contains("sans"));
        self.symbolic = flags & 4 != 0;
        if let Some(b) = desc.and_then(|d| bytes_of(doc, d.get(b"FontFile2").ok())) {
            self.program = Program::Sfnt(Arc::new(b));
        } else if let Some(b) = desc.and_then(|d| bytes_of(doc, d.get(b"FontFile3").ok())) {
            self.program =
                if b.starts_with(b"OTTO") || b.starts_with(&[0, 1, 0, 0]) || b.starts_with(b"true")
                {
                    Program::Sfnt(Arc::new(b))
                } else {
                    Program::Cff(Arc::new(b))
                };
        } else if let Some(b) = desc.and_then(|d| bytes_of(doc, d.get(b"FontFile").ok())) {
            self.program = Type1::parse(&b).map_or(Program::Unreadable, Program::Type1);
        } else {
            self.program = Program::None;
        }
        let ok = match &self.program {
            Program::Sfnt(b) => Face::parse(b, 0).is_ok(),
            Program::Cff(b) => cff::Table::parse(b).is_some(),
            _ => true,
        };
        if !ok {
            self.program = Program::Unreadable;
        }
        self.traits.x_height = get(b"XHeight").filter(|x| *x > 100.0).map(|x| x / 1000.0);
    }

    fn simple(&mut self, doc: &Document, d: &Dictionary, kind: &str) {
        let base = d.get(b"BaseFont").map(name_of).unwrap_or_default();
        let desc = dict(doc, d, b"FontDescriptor");
        self.describe(doc, &base, desc);
        let mut unit = 0.001;
        if kind == "Type3" {
            let procs = dict(doc, d, b"CharProcs");
            self.program = Program::Type3(
                procs
                    .map(|p| {
                        p.iter()
                            .map(|(k, _)| String::from_utf8_lossy(k).into_owned())
                            .collect()
                    })
                    .unwrap_or_default(),
            );
            unit = d
                .get(b"FontMatrix")
                .ok()
                .and_then(|m| num(deref(doc, deref(doc, m).as_array().ok()?.first()?)))
                .unwrap_or(0.001) as f64;
        }
        // Names of the glyphs behind the codes.
        let enc = d.get(b"Encoding").ok().map(|e| deref(doc, e));
        let table = |n: &str| match n {
            "WinAnsiEncoding" => Some(&tables::WIN),
            "MacRomanEncoding" => Some(&tables::MAC),
            "StandardEncoding" => Some(&tables::STANDARD),
            _ => None,
        };
        let named = match enc {
            Some(Object::Name(n)) => table(&String::from_utf8_lossy(n)),
            Some(Object::Dictionary(e)) => {
                e.get(b"BaseEncoding").ok().and_then(|b| table(&name_of(b)))
            }
            _ => None,
        };
        let embedded = !matches!(self.program, Program::None);
        self.encoded = named.is_some() || matches!(enc, Some(Object::Dictionary(_)));
        match (&self.program, named) {
            (_, Some(t)) => self.fill(t),
            (Program::Type1(t), None) => {
                self.glyph = t
                    .encoding
                    .iter()
                    .map(|(c, n)| (*c as u32, n.clone()))
                    .collect()
            }
            (Program::Cff(b), None) => {
                if let Some(t) = cff::Table::parse(b) {
                    self.glyph = (0..=255u8)
                        .filter_map(|c| {
                            Some((c as u32, t.glyph_name(t.glyph_index(c)?)?.to_string()))
                        })
                        .filter(|x| x.1 != ".notdef")
                        .collect();
                }
            }
            (Program::Sfnt(b), None) => {
                // Without an encoding the font's own table decides.
                if let Ok(f) = Face::parse(b, 0) {
                    let back = reverse(&f);
                    for c in 0..=255u32 {
                        let Some(g) = by_code(&f, c) else { continue };
                        if let Some(n) = f.glyph_name(g).filter(|n| text_of_name(n).is_some()) {
                            self.glyph.insert(c, n.into());
                        } else if let Some(u) = back.get(&g.0) {
                            self.text.insert(c, u.to_string());
                        }
                    }
                }
            }
            _ if base.contains("Symbol") => self.fill(&tables::SYMBOL),
            _ if base.contains("Dingbats") => {}
            _ => self.fill(&tables::STANDARD),
        }
        if let Some(Object::Dictionary(e)) = enc {
            let mut c = 0;
            for o in e
                .get(b"Differences")
                .ok()
                .and_then(|x| deref(doc, x).as_array().ok())
                .into_iter()
                .flatten()
            {
                match deref(doc, o) {
                    Object::Name(n) => {
                        self.text.remove(&c);
                        self.glyph
                            .insert(c, String::from_utf8_lossy(n).into_owned());
                        c += 1;
                    }
                    o => c = num(o).unwrap_or(0.0) as u32,
                }
            }
        }
        for (c, n) in &self.glyph {
            if let Some(t) = text_of_name(n) {
                self.text.insert(*c, t);
            }
        }
        let first = d
            .get(b"FirstChar")
            .ok()
            .and_then(|x| num(deref(doc, x)))
            .unwrap_or(0.0) as u32;
        let widths = d
            .get(b"Widths")
            .ok()
            .and_then(|w| deref(doc, w).as_array().ok());
        if let Some(w) = widths {
            for (i, v) in w.iter().enumerate() {
                if let Some(v) = num(deref(doc, v)) {
                    self.widths.insert(first + i as u32, v as f64 * unit);
                }
            }
            self.default = desc
                .and_then(|d| num(deref(doc, d.get(b"MissingWidth").ok()?)))
                .map(|w| w as f64 * unit);
        } else if !embedded {
            // One of the fonts every reader has. Windows and macOS carry fonts of the same widths.
            let t = &self.traits;
            let f = super::find::metric_twin(&t.name, t.weight >= 600, t.italic);
            for (c, s) in &self.text {
                let w = match (f, s.chars().next()) {
                    (Some(f), Some(ch)) => f
                        .glyph_index(ch)
                        .and_then(|g| f.glyph_hor_advance(g))
                        .map(|w| w as f64 / f.units_per_em() as f64),
                    _ => None,
                };
                self.widths.extend(w.map(|w| (*c, w)));
            }
            if f.is_none() {
                self.refuse = Some("The widths of this font's letters are not in the file.");
            }
        }
    }
    fn fill(&mut self, t: &[u16; 256]) {
        for (c, u) in t.iter().enumerate().filter(|x| *x.1 != 0) {
            if let Some(n) = char::from_u32(*u as u32).and_then(|u| names().1.get(&u)) {
                self.glyph.insert(c as u32, n.to_string());
            }
        }
    }

    fn composite(&mut self, doc: &Document, d: &Dictionary) {
        self.bytes = 2;
        self.cid = true;
        let base = d.get(b"BaseFont").map(name_of).unwrap_or_default();
        let kid = d
            .get(b"DescendantFonts")
            .ok()
            .and_then(|k| deref(doc, k).as_array().ok()?.first())
            .and_then(|k| deref(doc, k).as_dict().ok());
        let Some(kid) = kid else {
            self.refuse = Some("The font of this text is damaged.");
            return;
        };
        self.describe(doc, &base, dict(doc, kid, b"FontDescriptor"));
        match d.get(b"Encoding").ok().map(|e| deref(doc, e)) {
            Some(Object::Name(n)) if n == b"Identity-H" => {}
            Some(Object::Name(n)) => {
                self.refuse = Some(if n.ends_with(b"V") { VERTICAL } else { CODES })
            }
            Some(o @ Object::Stream(s)) => {
                if s.dict
                    .get(b"WMode")
                    .is_ok_and(|w| num(deref(doc, w)) == Some(1.0))
                {
                    self.refuse = Some(VERTICAL);
                }
                let mut m = HashMap::new();
                let mut sizes = HashSet::new();
                for o in lex::ops(&bytes_of(doc, Some(o)).unwrap_or_default()) {
                    match &o.name[..] {
                        b"usecmap" => self.refuse = Some(CODES),
                        b"endcodespacerange" => sizes.extend(o.args.iter().filter_map(|a| {
                            if let Tok::Str(s) = a {
                                Some(s.len())
                            } else {
                                None
                            }
                        })),
                        b"endcidchar" => {
                            for p in o.args.as_chunks::<2>().0 {
                                if let [Tok::Str(c), Tok::Num(v)] = p {
                                    m.insert(code(c), *v as u32);
                                }
                            }
                        }
                        b"endcidrange" => {
                            for p in o.args.as_chunks::<3>().0 {
                                if let [Tok::Str(a), Tok::Str(b), Tok::Num(v)] = p {
                                    let a = code(a);
                                    for (i, c) in
                                        (a..=code(b).min(a.saturating_add(65535))).enumerate()
                                    {
                                        m.insert(c, *v as u32 + i as u32);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                match (sizes.len(), sizes.iter().next()) {
                    (1, Some(n @ 1..=4)) => self.bytes = *n,
                    _ => self.refuse = Some(CODES),
                }
                self.cmap = Some(m);
            }
            _ => self.refuse = Some(CODES),
        }
        self.default = Some(
            kid.get(b"DW")
                .ok()
                .and_then(|v| num(deref(doc, v)))
                .unwrap_or(1000.0) as f64
                / 1000.0,
        );
        if let Ok(w) = kid.get(b"W").and_then(|w| deref(doc, w).as_array()) {
            let mut i = 0;
            let at = |i: usize| w.get(i).map(|x| deref(doc, x));
            while let (Some(a), Some(b)) = (at(i).and_then(num), at(i + 1)) {
                let a = a as u32;
                if let Object::Array(v) = b {
                    for (k, v) in v.iter().enumerate() {
                        if let Some(v) = num(deref(doc, v)) {
                            self.widths.insert(a + k as u32, v as f64 / 1000.0);
                        }
                    }
                    i += 2;
                } else {
                    let (Some(b), Some(v)) = (num(b), at(i + 2).and_then(num)) else {
                        break;
                    };
                    for c in a..=(b as u32).min(a.saturating_add(65535)) {
                        self.widths.insert(c, v as f64 / 1000.0);
                    }
                    i += 3;
                }
            }
        }
        self.gids = kid
            .get(b"CIDToGIDMap")
            .ok()
            .and_then(|m| bytes_of(doc, Some(m)));
        if !d.has(b"ToUnicode") && self.cmap.is_none() {
            // Codes are glyph numbers here, so the font's own table tells the characters.
            if let Program::Sfnt(b) = &self.program {
                if let Ok(f) = Face::parse(b, 0) {
                    for (g, c) in reverse(&f) {
                        self.text.insert(g as u32, c.to_string());
                    }
                }
            }
        }
    }

    fn cid_of(&self, c: u32) -> u32 {
        self.cmap
            .as_ref()
            .map_or(c, |m| m.get(&c).copied().unwrap_or(0))
    }
    pub fn text(&self, c: u32) -> Option<&str> {
        self.text.get(&c).map(String::as_str)
    }
    /// In ems.
    pub fn width(&self, c: u32) -> f64 {
        self.known_width(c).unwrap_or(0.0)
    }
    fn known_width(&self, c: u32) -> Option<f64> {
        let k = if self.cid { self.cid_of(c) } else { c };
        self.widths.get(&k).copied().or(self.default)
    }

    /// Code of a character whose shape and width are really in the file.
    pub fn encode(&self, ch: char) -> Option<u32> {
        let try_one = |ch: char| {
            self.codes.get(&ch)?.iter().copied().find(|c| {
                let w = if self.cid {
                    self.known_width(*c)
                } else {
                    self.widths.get(c).copied()
                };
                w.is_some_and(|w| w > 0.0) && self.has(*c, ch)
            })
        };
        try_one(ch).or_else(|| match ch {
            // The same shape under another number.
            ' ' => try_one('\u{a0}'),
            '\u{a0}' => try_one(' '),
            '-' => try_one('\u{2010}').or_else(|| try_one('\u{ad}')),
            '\u{2010}' | '\u{2011}' => try_one('-'),
            _ => None,
        })
    }
    fn has(&self, c: u32, ch: char) -> bool {
        let blank = ch.is_whitespace();
        match &self.program {
            Program::None => !self.cid,
            Program::Unreadable => false,
            Program::Type3(p) => self.glyph.get(&c).is_some_and(|n| p.contains(n)),
            Program::Type1(t) => self.glyph.get(&c).is_some_and(|n| t.glyphs.contains(n)),
            Program::Cff(b) => cff::Table::parse(b).is_some_and(|t| {
                self.cff_gid(&t, c)
                    .is_some_and(|g| g.0 != 0 && (blank || box_cff(&t, g).is_some()))
            }),
            Program::Sfnt(b) => Face::parse(b, 0).is_ok_and(|f| {
                self.sfnt_gid(&f, c)
                    .is_some_and(|g| g.0 != 0 && (blank || box_of(&f, g).is_some()))
            }),
        }
    }
    fn cff_gid(&self, t: &cff::Table, c: u32) -> Option<GlyphId> {
        if !self.cid {
            return t.glyph_index_by_name(self.glyph.get(&c)?);
        }
        let map = self.cff_cids.get_or_init(|| {
            (0..t.number_of_glyphs())
                .filter_map(|g| Some((t.glyph_cid(GlyphId(g))?, g)))
                .collect()
        });
        let cid = self.cid_of(c) as u16;
        if map.is_empty() {
            return (cid < t.number_of_glyphs()).then_some(GlyphId(cid));
        }
        map.get(&cid).map(|g| GlyphId(*g))
    }
    fn sfnt_gid(&self, f: &Face, c: u32) -> Option<GlyphId> {
        if self.cid {
            let cid = self.cid_of(c);
            if let Some(t) = f.tables().cff {
                return self.cff_gid(&t, c);
            }
            return match &self.gids {
                Some(m) => m
                    .get(cid as usize * 2..cid as usize * 2 + 2)
                    .map(|b| GlyphId(u16::from_be_bytes([b[0], b[1]]))),
                None => Some(GlyphId(cid as u16)),
            }
            .filter(|g| g.0 < f.number_of_glyphs());
        }
        let name = self.glyph.get(&c);
        let by_name = || {
            let n = name?;
            let u = text_of_name(n)?.chars().next()?;
            f.glyph_index(u)
                .filter(|g| g.0 != 0)
                .or_else(|| {
                    let m = tables::MAC.iter().position(|x| *x as u32 == u as u32)?;
                    mac(f, m as u32)
                })
                .or_else(|| f.glyph_index_by_name(n))
        };
        if self.encoded && !self.symbolic {
            by_name().or_else(|| by_code(f, c))
        } else {
            by_code(f, c).or_else(by_name)
        }
    }
    /// Height of a small x, measured in the font itself where possible.
    pub fn x_height(&self) -> Option<f32> {
        // All of these end at the same height.
        let c = *['x', 'z', 'v', 'w', 'u', 'n', 'm', 'r']
            .iter()
            .find_map(|c| self.codes.get(c))?
            .first()?;
        let top = match &self.program {
            Program::Sfnt(b) => {
                let f = Face::parse(b, 0).ok()?;
                box_of(&f, self.sfnt_gid(&f, c)?)?[3] / f.units_per_em() as f32
            }
            Program::Cff(b) => {
                let t = cff::Table::parse(b)?;
                box_cff(&t, self.cff_gid(&t, c)?)?[3] * t.matrix().sy
            }
            _ => return self.traits.x_height,
        };
        Some(top)
            .filter(|x| (0.2..0.9).contains(x))
            .or(self.traits.x_height)
    }
    /// Widths of the letters that this document uses, for comparing fonts.
    pub fn sample(&self) -> Vec<(char, f32)> {
        // In a fixed order, so that the same font is found every time.
        let mut all: Vec<_> = self
            .codes
            .iter()
            .filter(|(c, _)| c.is_alphanumeric())
            .collect();
        all.sort();
        all.into_iter()
            .filter_map(|(c, k)| {
                let id = if self.cid { self.cid_of(k[0]) } else { k[0] };
                Some((*c, *self.widths.get(&id)? as f32))
            })
            .filter(|x| x.1 > 0.0)
            .take(80)
            .collect()
    }
}

fn box_of(f: &Face, g: GlyphId) -> Option<[f32; 4]> {
    let mut b = Bounds::default();
    f.outline_glyph(g, &mut b);
    b.0
}
fn box_cff(t: &cff::Table, g: GlyphId) -> Option<[f32; 4]> {
    let mut b = Bounds::default();
    let _ = t.outline(g, &mut b);
    b.0
}
fn mac(f: &Face, c: u32) -> Option<GlyphId> {
    f.tables()
        .cmap?
        .subtables
        .into_iter()
        .find(|s| s.platform_id == ttf_parser::PlatformId::Macintosh)?
        .glyph_index(c)
        .filter(|g| g.0 != 0)
}
/// Glyph of a code in a font that carries its own numbering.
fn by_code(f: &Face, c: u32) -> Option<GlyphId> {
    let symbol = f.tables().cmap.and_then(|m| {
        m.subtables
            .into_iter()
            .find(|s| s.platform_id == ttf_parser::PlatformId::Windows && s.encoding_id == 0)
    });
    symbol
        .and_then(|s| {
            [c, 0xF000 + c]
                .into_iter()
                .find_map(|c| s.glyph_index(c).filter(|g| g.0 != 0))
        })
        .or_else(|| mac(f, c))
}
fn reverse(f: &Face) -> HashMap<u16, char> {
    let mut m: HashMap<u16, char> = HashMap::new();
    for s in f.tables().cmap.iter().flat_map(|c| c.subtables) {
        if s.is_unicode() {
            s.codepoints(|c| {
                if let (Some(g), Some(c)) = (s.glyph_index(c), char::from_u32(c)) {
                    let e = m.entry(g.0).or_insert(c);
                    *e = (*e).min(c);
                }
            });
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    fn encrypt(b: &[u8]) -> Vec<u8> {
        let mut r = 55665u16;
        [0, 0, 0, 0]
            .iter()
            .chain(b)
            .map(|p| {
                let c = p ^ (r >> 8) as u8;
                r = (c as u16)
                    .wrapping_add(r)
                    .wrapping_mul(52845)
                    .wrapping_add(22719);
                c
            })
            .collect()
    }
    #[test]
    fn type1_fonts_tell_their_letters() {
        let mut b = b"%!FontType1\n/Encoding 256 array\n0 1 255 {1 index exch /.notdef put} for\ndup 65 /A put\ndup 12 /fi put\nreadonly def\ncurrentfile eexec\n".to_vec();
        b.extend(encrypt(b"dup /Private 8 dict dup begin /RD {string} def 2 index /CharStrings 3 dict dup begin\n/.notdef 3 RD abc ND\n/A 5 RD /B 9 ND\n/fi 2 RD xy ND\nend"));
        let t = Type1::parse(&b).unwrap();
        let mut g: Vec<_> = t.glyphs.iter().cloned().collect();
        g.sort();
        assert_eq!(g, [".notdef", "A", "fi"]);
        assert_eq!(
            (t.encoding[&65].as_str(), t.encoding[&12].as_str()),
            ("A", "fi")
        );
    }
    #[test]
    fn names_and_tables() {
        assert_eq!(text_of_name("f_i").as_deref(), Some("\u{fb01}"));
        assert_eq!(text_of_name("uni0BA4").as_deref(), Some("த"));
        assert_eq!(text_of_name("a.alt").as_deref(), Some("a"));
        assert_eq!(text_of_name("g123"), None);
        let m = to_unicode(b"1 beginbfchar <01> <00660069> endbfchar 2 beginbfrange <0003> <0005> <0041> <10> <11> [<0061> <0062>] endbfrange");
        assert_eq!(
            (m[&1].as_str(), m[&5].as_str(), m[&0x11].as_str()),
            ("fi", "C", "b")
        );
    }
}
