//! Shapes text with installed fonts and embeds the glyphs that were used.
use crate::real;
use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use rustybuzz::{Direction, Face, UnicodeBuffer};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::{OnceLock, RwLock};
use subsetter::GlyphRemapper;

/// A font file kept for the life of the process, like every font a program uses.
pub struct Loaded {
    pub face: Face<'static>,
    data: &'static [u8],
    index: u32,
}
impl Loaded {
    pub fn new(data: Vec<u8>, index: u32) -> Option<Loaded> {
        // Checked first, so that a file that is no font does not stay in memory.
        Face::from_slice(&data, index)?;
        let data: &'static [u8] = Box::leak(data.into_boxed_slice());
        Some(Loaded {
            face: Face::from_slice(data, index)?,
            data,
            index,
        })
    }
}
/// Fonts found for text that is changed in place; they follow the fixed list below in the numbering.
static EXTRA: RwLock<Vec<(String, Option<&'static Loaded>)>> = RwLock::new(vec![]);
/// Number of a further font. `key` tells whether it is loaded already.
pub fn add(key: &str, load: impl FnOnce() -> Option<Loaded>) -> Option<usize> {
    let find = |v: &Vec<(String, Option<&'static Loaded>)>| v.iter().position(|x| x.0 == key);
    let known = find(&EXTRA.read().unwrap_or_else(|e| e.into_inner()));
    let i = known.unwrap_or_else(|| {
        let l = load().map(|l| &*Box::leak(Box::new(l)));
        let mut v = EXTRA.write().unwrap_or_else(|e| e.into_inner());
        find(&v).unwrap_or_else(|| {
            v.push((key.into(), l));
            v.len() - 1
        })
    });
    loaded(FONTS.len() + i).map(|_| FONTS.len() + i)
}
pub fn loaded(i: usize) -> Option<&'static Loaded> {
    match FONTS.get(i) {
        Some(f) => f.load(),
        None => {
            EXTRA
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .get(i - FONTS.len())?
                .1
        }
    }
}

struct Candidate {
    file: &'static str,
    bold: bool,
    face: OnceLock<Option<Loaded>>,
}
const fn font(file: &'static str, bold: bool) -> Candidate {
    Candidate {
        file,
        bold,
        face: OnceLock::new(),
    }
}
/// In order of preference; later ones cover scripts that Arial lacks.
#[cfg(not(any(target_os = "android", target_os = "macos")))]
static FONTS: [Candidate; 16] = [
    font("arial.ttf", false),
    font("arialbd.ttf", true),
    font("segoeuib.ttf", true),
    font("NirmalaB.ttf", true),
    font("segoeui.ttf", false),
    font("Nirmala.ttc", false),
    font("Nirmala.ttf", false),
    font("LeelawUI.ttf", false),
    font("ebrima.ttf", false),
    font("msyh.ttc", false),
    font("malgun.ttf", false),
    font("YuGothR.ttc", false),
    font("seguisym.ttf", false),
    font("seguiemj.ttf", false),
    font("DejaVuSans.ttf", false),
    font("NotoSans-Regular.ttf", false),
];
#[cfg(target_os = "macos")]
static FONTS: [Candidate; 5] = [
    font("Supplemental/Arial.ttf", false),
    font("Supplemental/Arial Bold.ttf", true),
    // Covers most scripts, Devanagari and Chinese included.
    font("Supplemental/Arial Unicode.ttf", false),
    font("Helvetica.ttc", false),
    font("Apple Symbols.ttf", false),
];
/// Phones carry one file for each script. Names differ between versions of Android; missing files are passed over.
#[cfg(target_os = "android")]
static FONTS: [Candidate; 38] = [
    font("Roboto-Regular.ttf", false),
    font("Roboto-Bold.ttf", true),
    font("RobotoStatic-Regular.ttf", false),
    font("DroidSans.ttf", false),
    font("NotoSansDevanagari-VF.ttf", false),
    font("NotoSansDevanagari-Regular.otf", false),
    font("NotoSansDevanagari-Regular.ttf", false),
    font("NotoSansTamil-VF.ttf", false),
    font("NotoSansTamil-Regular.otf", false),
    font("NotoSansTamil-Regular.ttf", false),
    font("NotoSansTelugu-VF.ttf", false),
    font("NotoSansTelugu-Regular.ttf", false),
    font("NotoSansKannada-VF.ttf", false),
    font("NotoSansKannada-Regular.ttf", false),
    font("NotoSansMalayalam-VF.ttf", false),
    font("NotoSansMalayalam-Regular.otf", false),
    font("NotoSansMalayalam-Regular.ttf", false),
    font("NotoSansBengali-VF.ttf", false),
    font("NotoSansBengali-Regular.otf", false),
    font("NotoSansBengali-Regular.ttf", false),
    font("NotoSansGujarati-VF.ttf", false),
    font("NotoSansGujarati-Regular.ttf", false),
    font("NotoSansGurmukhi-VF.ttf", false),
    font("NotoSansGurmukhi-Regular.ttf", false),
    font("NotoSansOriya-Regular.ttf", false),
    font("NotoSansSinhala-VF.ttf", false),
    font("NotoSansSinhala-Regular.otf", false),
    font("NotoNaskhArabic-Regular.ttf", false),
    font("NotoSansHebrew-Regular.ttf", false),
    font("NotoSansThai-Regular.ttf", false),
    font("NotoSansKhmer-VF.ttf", false),
    font("NotoSansLao-Regular.ttf", false),
    font("NotoSansMyanmar-Regular.otf", false),
    font("NotoSansEthiopic-VF.ttf", false),
    font("NotoSansArmenian-VF.ttf", false),
    font("NotoSansGeorgian-VF.ttf", false),
    font("NotoSansSymbols-Regular-Subsetted.ttf", false),
    font("NotoSansCJK-Regular.ttc", false),
];
impl Candidate {
    fn load(&self) -> Option<&Loaded> {
        self.face
            .get_or_init(|| {
                let dir: std::path::PathBuf = if cfg!(target_os = "android") {
                    "/system/fonts".into()
                } else if cfg!(target_os = "macos") {
                    "/System/Library/Fonts".into()
                } else {
                    std::env::var_os("WINDIR").map_or_else(
                        || "/usr/share/fonts/truetype/dejavu".into(),
                        |w| std::path::PathBuf::from(w).join("Fonts"),
                    )
                };
                Loaded::new(std::fs::read(dir.join(self.file)).ok()?, 0)
            })
            .as_ref()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub id: u16,
    /// in ems
    pub advance: f32,
    pub dx: f32,
    pub dy: f32,
}
struct Run {
    font: usize,
    glyphs: Vec<Glyph>,
    text: String,
    /// glyphs do not map one to one to characters in order
    complex: bool,
}
/// One line, ready to draw. Widths are in ems.
pub struct Line {
    runs: Vec<Run>,
    pub width: f32,
}

struct Used {
    id: ObjectId,
    map: GlyphRemapper,
    /// new glyph id to its text
    unicode: BTreeMap<u16, String>,
    widths: BTreeMap<u16, f32>,
}
#[derive(Default)]
pub struct Fonts {
    used: BTreeMap<usize, Used>,
}

/// Names of the fonts that a piece of content needs, for its resource dictionary.
#[derive(Default)]
pub struct Needs(BTreeMap<usize, ObjectId>);
impl Needs {
    pub fn dict(&self) -> lopdf::Dictionary {
        let mut d = lopdf::Dictionary::new();
        for (k, id) in &self.0 {
            d.set(format!("F{k}"), *id);
        }
        d
    }
}

fn pick(c: char, bold: bool, last: Option<usize>) -> usize {
    let has = |i: usize| matches!(FONTS[i].load(), Some(f) if f.face.glyph_index(c).is_some_and(|g| g.0 != 0));
    // Marks and joiners stay with the text they belong to.
    if let Some(l) = last {
        if (c.is_whitespace() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{300}'..='\u{36f}'))
            && (has(l) || !c.is_whitespace())
        {
            return l;
        }
    }
    let order = (0..FONTS.len())
        .filter(|&i| FONTS[i].bold == bold)
        .chain((0..FONTS.len()).filter(|&i| FONTS[i].bold != bold && !FONTS[i].bold));
    let mut first = None;
    for i in order {
        if FONTS[i].load().is_none() {
            continue;
        }
        first.get_or_insert(i);
        if has(i) {
            return i;
        }
    }
    first.unwrap_or(0)
}

/// Places the shapes of one piece of text; also returns the byte each shape belongs to.
pub fn glyphs(
    face: &Face,
    s: &str,
    rtl: bool,
    features: &[rustybuzz::Feature],
) -> (Vec<Glyph>, Vec<u32>) {
    let mut b = UnicodeBuffer::new();
    b.push_str(s);
    b.guess_segment_properties();
    b.set_direction(if rtl {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    });
    let out = rustybuzz::shape(face, features, b);
    let em = face.units_per_em() as f32;
    (
        out.glyph_infos()
            .iter()
            .zip(out.glyph_positions())
            .map(|(i, p)| Glyph {
                id: i.glyph_id as u16,
                advance: p.x_advance as f32 / em,
                dx: p.x_offset as f32 / em,
                dy: p.y_offset as f32 / em,
            })
            .collect(),
        out.glyph_infos().iter().map(|i| i.cluster).collect(),
    )
}

pub fn shape(text: &str, bold: bool) -> Line {
    let mut line = Line {
        runs: vec![],
        width: 0.0,
    };
    let text: String = text
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    if text.is_empty() {
        return line;
    }
    let bidi = unicode_bidi::BidiInfo::new(&text, None);
    for para in &bidi.paragraphs {
        let (levels, ranges) = bidi.visual_runs(para, para.range.clone());
        for r in ranges {
            let rtl = levels[r.start].is_rtl();
            let mut parts: Vec<(usize, String)> = vec![];
            for c in text[r].chars() {
                let f = pick(c, bold, parts.last().map(|p| p.0));
                match parts.last_mut() {
                    Some(p) if p.0 == f => p.1.push(c),
                    _ => parts.push((f, c.to_string())),
                }
            }
            if rtl {
                parts.reverse();
            }
            for (font, s) in parts {
                let Some(f) = FONTS[font].load() else {
                    continue;
                };
                let (glyphs, clusters) = glyphs(&f.face, &s, rtl, &[]);
                let complex =
                    glyphs.len() != s.chars().count() || clusters.windows(2).any(|w| w[0] >= w[1]);
                line.width += glyphs.iter().map(|g| g.advance).sum::<f32>();
                line.runs.push(Run {
                    font,
                    glyphs,
                    text: s,
                    complex,
                });
            }
        }
    }
    line
}

/// Breaks text into lines no wider than `width` ems, at spaces where possible.
pub fn wrap(text: &str, width: f32, bold: bool) -> Vec<String> {
    let mut out = vec![];
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_inclusive(' ') {
            if !line.is_empty() && shape((line.clone() + word).trim_end(), bold).width > width {
                out.push(std::mem::take(&mut line));
            }
            line.push_str(word);
            while line.chars().count() > 1 && shape(line.trim_end(), bold).width > width {
                let mut cut = String::new();
                for c in line.chars() {
                    cut.push(c);
                    if cut.chars().count() > 1 && shape(&cut, bold).width > width {
                        cut.pop();
                        break;
                    }
                }
                line = line[cut.len()..].to_string();
                out.push(cut);
            }
        }
        out.push(line);
    }
    out
}

impl Fonts {
    /// Registers one shape of a font for use on a page: the font object, the code to write, and its width in ems.
    pub fn glyph(
        &mut self,
        doc: &mut Document,
        font: usize,
        id: u16,
        text: Option<&str>,
    ) -> (ObjectId, u16, f32) {
        let u = self.used.entry(font).or_insert_with(|| Used {
            id: doc.new_object_id(),
            map: GlyphRemapper::new(),
            unicode: BTreeMap::new(),
            widths: BTreeMap::new(),
        });
        let new = u.map.remap(id);
        if let Some(t) = text {
            u.unicode.entry(new).or_insert_with(|| t.into());
        }
        let w = *u.widths.entry(new).or_insert_with(|| {
            loaded(font).map_or(0.0, |f| {
                f.face
                    .glyph_hor_advance(ttf_parser::GlyphId(id))
                    .unwrap_or(0) as f32
                    / f.face.units_per_em() as f32
            })
        });
        (u.id, new, w)
    }
    /// Appends text drawing operators. `flip` is for content whose y axis points down.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        doc: &mut Document,
        needs: &mut Needs,
        out: &mut String,
        line: &Line,
        x: f32,
        y: f32,
        size: f32,
        flip: bool,
    ) {
        let mut pen = x;
        out.push_str("BT\n");
        for run in &line.runs {
            let u = self.used.entry(run.font).or_insert_with(|| Used {
                id: doc.new_object_id(),
                map: GlyphRemapper::new(),
                unicode: BTreeMap::new(),
                widths: BTreeMap::new(),
            });
            needs.0.insert(run.font, u.id);
            if run.complex {
                let hex: String = run
                    .text
                    .encode_utf16()
                    .fold(String::from("FEFF"), |mut s, v| {
                        let _ = write!(s, "{v:04X}");
                        s
                    });
                let _ = writeln!(out, "/Span <</ActualText <{hex}>>> BDC");
            }
            let _ = write!(
                out,
                "/F{} {} Tf 1 0 0 {} {} {} Tm\n[<",
                run.font,
                n(size),
                if flip { -1 } else { 1 },
                n(pen),
                n(y)
            );
            let mut chars = run.text.chars();
            let mut rise = 0.0;
            for g in &run.glyphs {
                let id = u.map.remap(g.id);
                let c = chars.next();
                if !run.complex {
                    if let Some(c) = c {
                        u.unicode.entry(id).or_insert_with(|| c.to_string());
                    }
                }
                let natural = *u.widths.entry(id).or_insert_with(|| {
                    let f = &loaded(run.font).unwrap().face;
                    f.glyph_hor_advance(ttf_parser::GlyphId(g.id)).unwrap_or(0) as f32
                        / f.units_per_em() as f32
                });
                if g.dy != rise {
                    let _ = write!(out, ">] TJ {} Ts [<", n(g.dy * size));
                    rise = g.dy;
                }
                if g.dx.abs() > 0.0005 {
                    let _ = write!(out, "> {} <", n(-g.dx * 1000.0));
                }
                let _ = write!(out, "{id:04X}");
                let back = g.advance - g.dx - natural;
                if back.abs() > 0.0005 {
                    let _ = write!(out, "> {} <", n(-back * 1000.0));
                }
                pen += g.advance * size;
            }
            out.push_str(">] TJ\n");
            if rise != 0.0 {
                out.push_str("0 Ts\n");
            }
            if run.complex {
                out.push_str("EMC\n");
            }
        }
        out.push_str("ET\n");
    }

    /// Writes the font objects; call once, after all text was drawn.
    pub fn finish(self, doc: &mut Document) -> Result<(), String> {
        for (k, u) in self.used {
            let f = loaded(k).ok_or("A font could not be read.")?;
            let face = &f.face;
            let sub = subsetter::subset(f.data, f.index, &u.map)
                .map_err(|e| format!("A font could not be embedded: {e:?}"))?;
            let em = face.units_per_em() as f32;
            let k1000 = |v: i16| (v as f32 * 1000.0 / em) as i64;
            let ps = face
                .names()
                .into_iter()
                .filter(|x| x.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
                .find_map(|x| x.to_string())
                .unwrap_or_else(|| "Font".into());
            // Six letters that depend on the glyphs, as the format asks for subsets.
            let tag = u.map.remapped_gids().fold(7u32, |h, g| {
                h.wrapping_mul(16777619) ^ (g as u32 + k as u32 * 65537)
            });
            let tag: String = (0..6)
                .map(|i| (b'A' + ((tag >> (i * 5)) % 26) as u8) as char)
                .collect();
            let name = format!("{tag}+{ps}");
            let truetype = face
                .raw_face()
                .table(ttf_parser::Tag::from_bytes(b"glyf"))
                .is_some();
            let mut file = Stream::new(
                if truetype {
                    dictionary! { "Length1" => sub.len() as i64 }
                } else {
                    dictionary! { "Subtype" => "OpenType" }
                },
                sub,
            );
            let _ = file.compress();
            let file = doc.add_object(file);
            let b = face.global_bounding_box();
            let desc = doc.add_object(dictionary! {
                "Type" => "FontDescriptor", "FontName" => name.as_str(), "Flags" => 4,
                "FontBBox" => vec![k1000(b.x_min).into(), k1000(b.y_min).into(), k1000(b.x_max).into(), k1000(b.y_max).into()],
                "ItalicAngle" => 0, "Ascent" => k1000(face.ascender()), "Descent" => k1000(face.descender()),
                "CapHeight" => k1000(face.capital_height().unwrap_or(face.ascender())), "StemV" => if face.weight().to_number() >= 600 { 140 } else { 80 },
                if truetype { "FontFile2" } else { "FontFile3" } => file,
            });
            let mut w = vec![];
            for (id, v) in &u.widths {
                w.push((*id as i64).into());
                w.push(Object::Array(vec![real((v * 100_000.0).round() / 100.0)]));
            }
            let mut cid = dictionary! {
                "Type" => "Font", "Subtype" => if truetype { "CIDFontType2" } else { "CIDFontType0" }, "BaseFont" => name.as_str(),
                "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 },
                "FontDescriptor" => desc, "DW" => 1000, "W" => w,
            };
            if truetype {
                cid.set("CIDToGIDMap", "Identity");
            }
            let cid = doc.add_object(cid);
            let mut map = String::from("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo <</Registry (Adobe) /Ordering (UCS) /Supplement 0>> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
            for part in u.unicode.iter().collect::<Vec<_>>().chunks(100) {
                let _ = writeln!(map, "{} beginbfchar", part.len());
                for (id, s) in part {
                    let _ = write!(map, "<{id:04X}> <");
                    for v in s.encode_utf16() {
                        let _ = write!(map, "{v:04X}");
                    }
                    map.push_str(">\n");
                }
                map.push_str("endbfchar\n");
            }
            map.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
            let mut map = Stream::new(dictionary! {}, map.into_bytes());
            let _ = map.compress();
            let map = doc.add_object(map);
            doc.objects.insert(
                u.id,
                dictionary! {
                    "Type" => "Font", "Subtype" => "Type0", "BaseFont" => name.as_str(), "Encoding" => "Identity-H",
                    "DescendantFonts" => vec![cid.into()], "ToUnicode" => map,
                }
                .into(),
            );
        }
        Ok(())
    }
}

/// Whether the font can be cut down to the shapes that are used.
pub fn can_subset(data: &[u8], index: u32, glyph: u16) -> bool {
    let mut m = GlyphRemapper::new();
    m.remap(glyph);
    subsetter::subset(data, index, &m).is_ok()
}

/// A font without shapes for text that is never painted: the code of every character is the character itself, so all
/// scripts can be stored exactly. Half an em wide each.
pub fn blank_font(doc: &mut Document) -> Result<ObjectId, String> {
    let data = (0..FONTS.len())
        .find_map(|i| {
            FONTS[i].load().filter(|f| {
                f.face
                    .raw_face()
                    .table(ttf_parser::Tag::from_bytes(b"glyf"))
                    .is_some()
            })
        })
        .map(|f| f.data)
        .ok_or("No font was found on this computer.")?;
    let sub = subsetter::subset(data, 0, &GlyphRemapper::new())
        .map_err(|e| format!("A font could not be embedded: {e:?}"))?;
    let mut file = Stream::new(dictionary! { "Length1" => sub.len() as i64 }, sub);
    let _ = file.compress();
    let file = doc.add_object(file);
    let desc = doc.add_object(dictionary! {
        "Type" => "FontDescriptor", "FontName" => "AAAAAA+Blank", "Flags" => 5, "FontBBox" => vec![0.into(), (-300).into(), 500.into(), 700.into()],
        "ItalicAngle" => 0, "Ascent" => 700, "Descent" => -300, "CapHeight" => 700, "StemV" => 80, "FontFile2" => file,
    });
    // Every code shows glyph 0.
    let mut map = Stream::new(dictionary! {}, vec![0; 0x2_0000]);
    let _ = map.compress();
    let map = doc.add_object(map);
    let cid = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "AAAAAA+Blank",
        "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 },
        "FontDescriptor" => desc, "DW" => 500, "CIDToGIDMap" => map,
    });
    let mut u = String::from("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo <</Registry (Adobe) /Ordering (UCS) /Supplement 0>> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
    // A range may only vary in its last byte.
    for part in (0..=255u8).collect::<Vec<_>>().chunks(100) {
        let _ = writeln!(u, "{} beginbfrange", part.len());
        for h in part {
            let _ = writeln!(u, "<{h:02X}00> <{h:02X}FF> <{h:02X}00>");
        }
        u.push_str("endbfrange\n");
    }
    u.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    let mut u = Stream::new(dictionary! {}, u.into_bytes());
    let _ = u.compress();
    let u = doc.add_object(u);
    Ok(doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "AAAAAA+Blank", "Encoding" => "Identity-H",
        "DescendantFonts" => vec![cid.into()], "ToUnicode" => u,
    }))
}

/// Short decimal form for content streams.
pub fn n(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}
