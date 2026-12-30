//! Reads what a PDF contains besides its pages: fonts, attached files, signatures, structure, active content.
//! Nothing here changes a file.
mod signature;
pub use signature::{signatures, Signature};

use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub type Result<T> = std::result::Result<T, String>;

pub fn load(bytes: &[u8], password: Option<&str>) -> Result<Document> {
    let e = |e: lopdf::Error| format!("The structure of this PDF could not be read: {e}");
    let own = document_core::lock::separate(bytes);
    let mut d = Document::load_mem_with_options(
        own.as_deref().unwrap_or(bytes),
        LoadOptions {
            password: password.map(String::from),
            ..Default::default()
        },
    )
    .map_err(e)?;
    if d.is_encrypted() {
        d.decrypt(password.unwrap_or("")).map_err(e)?;
    }
    Ok(d)
}

/// Arranged for "fast web view", and not changed since: the file starts with its own length.
pub fn fast_view(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    let find = |k: &[u8]| {
        head.windows(k.len())
            .position(|w| w == k)
            .map(|i| i + k.len())
    };
    let Some(at) = find(b"/Linearized") else {
        return false;
    };
    let rest = &head[at..];
    let Some(l) = rest.windows(2).position(|w| w == b"/L") else {
        return false;
    };
    let n: String = rest[l + 2..]
        .iter()
        .skip_while(|c| c.is_ascii_whitespace())
        .take_while(|c| c.is_ascii_digit())
        .map(|c| *c as char)
        .collect();
    n.parse() == Ok(bytes.len())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Font {
    pub name: String,
    pub kind: String,
    pub embedded: bool,
    pub subset: bool,
    /// first pages that use it, counted from 1
    pub pages: Vec<u32>,
}
#[derive(Debug, Serialize)]
pub struct Attachment {
    pub name: String,
    pub size: Option<i64>,
    pub note: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub encrypted: bool,
    pub fonts: Vec<Font>,
    pub files: Vec<Attachment>,
    pub layers: Vec<String>,
    pub scripts: usize,
    /// programs or files that the PDF asks to start
    pub launches: usize,
    pub web_links: usize,
    pub access: Access,
    pub pdfa: Pdfa,
    /// objects that are referred to but missing
    pub missing_objects: usize,
    pub broken_streams: usize,
    pub objects: usize,
}
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Access {
    pub tagged: bool,
    pub language: Option<String>,
    pub title: bool,
    pub title_shown: bool,
    pub headings: usize,
    pub tables: usize,
    pub figures: usize,
    pub figures_without_text: usize,
    pub contents: bool,
}
#[derive(Debug, Default, Serialize)]
pub struct Pdfa {
    /// such as "PDF/A-2b", as the file states itself
    pub claims: Option<String>,
    /// broken basic rules; an empty list does not prove that the file conforms
    pub problems: Vec<String>,
}

pub(crate) fn get<'a>(d: &'a Document, o: &'a Dictionary, k: &[u8]) -> Option<&'a Object> {
    let v = o.get(k).ok()?;
    match d.dereference(v) {
        Ok((_, Object::Null)) | Err(_) => None,
        Ok((_, v)) => Some(v),
    }
}
pub(crate) fn dict<'a>(d: &'a Document, o: &'a Dictionary, k: &[u8]) -> Option<&'a Dictionary> {
    match get(d, o, k)? {
        Object::Dictionary(x) => Some(x),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}
pub(crate) fn name(d: &Document, o: &Dictionary, k: &[u8]) -> String {
    get(d, o, k)
        .and_then(|n| n.as_name().ok())
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .unwrap_or_default()
}
pub(crate) fn text(d: &Document, o: &Dictionary, k: &[u8]) -> Option<String> {
    let v = get(d, o, k)?;
    v.as_str().ok()?;
    Some(
        lopdf::decode_text_string(v)
            .unwrap_or_else(|_| String::from_utf8_lossy(v.as_str().unwrap_or(b"")).into_owned()),
    )
}

fn fonts(d: &Document) -> Vec<Font> {
    let mut found: BTreeMap<ObjectId, Font> = BTreeMap::new();
    for (n, page) in d.page_iter().enumerate() {
        // Resources can come from a parent, and forms and patterns bring their own.
        let mut todo: Vec<&Dictionary> = vec![];
        let mut at = d.get_dictionary(page).ok();
        for _ in 0..60 {
            let Some(p) = at else { break };
            if let Some(r) = dict(d, p, b"Resources") {
                todo.push(r);
                break;
            }
            at = dict(d, p, b"Parent");
        }
        let mut seen = HashSet::new();
        while let Some(r) = todo.pop() {
            if let Some(f) = dict(d, r, b"Font") {
                for (_, v) in f.iter() {
                    let Ok(id) = v.as_reference() else { continue };
                    let Ok(f) = d.get_dictionary(id) else {
                        continue;
                    };
                    let e = found.entry(id).or_insert_with(|| font(d, f));
                    if e.pages.len() < 10 && e.pages.last() != Some(&(n as u32 + 1)) {
                        e.pages.push(n as u32 + 1);
                    }
                }
            }
            for k in [&b"XObject"[..], b"Pattern"] {
                for (_, v) in dict(d, r, k).into_iter().flat_map(|x| x.iter()) {
                    let Ok(id) = v.as_reference() else { continue };
                    if seen.len() < 5000 && seen.insert(id) {
                        if let Some(r) = d
                            .get_object(id)
                            .ok()
                            .and_then(|o| o.as_stream().ok())
                            .and_then(|s| dict(d, &s.dict, b"Resources"))
                        {
                            todo.push(r);
                        }
                    }
                }
            }
        }
    }
    let mut v: Vec<Font> = found.into_values().collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}
fn font(d: &Document, f: &Dictionary) -> Font {
    let kind = name(d, f, b"Subtype");
    let inner = get(d, f, b"DescendantFonts")
        .and_then(|a| a.as_array().ok())
        .and_then(|a| a.first())
        .and_then(|x| d.dereference(x).ok())
        .and_then(|x| x.1.as_dict().ok())
        .unwrap_or(f);
    let desc = dict(d, inner, b"FontDescriptor");
    let full = name(d, f, b"BaseFont");
    let subset = full.len() > 7
        && full.as_bytes()[6] == b'+'
        && full.as_bytes()[..6].iter().all(u8::is_ascii_uppercase);
    Font {
        name: if full.is_empty() {
            "(without name)".into()
        } else if subset {
            full[7..].into()
        } else {
            full
        },
        // Type 3 fonts are drawings inside the PDF itself.
        embedded: kind == "Type3"
            || desc.is_some_and(|x| {
                [&b"FontFile"[..], b"FontFile2", b"FontFile3"]
                    .iter()
                    .any(|k| x.has(k))
            }),
        kind: match (kind.as_str(), name(d, inner, b"Subtype").as_str()) {
            ("Type0", "CIDFontType0") => "OpenType (Unicode)".into(),
            ("Type0", _) => "TrueType (Unicode)".into(),
            ("Type1", _) => "Type 1".into(),
            ("Type3", _) => "Type 3".into(),
            (k, _) => k.into(),
        },
        subset,
        pages: vec![],
    }
}

/// Walks a name tree. Every node is visited once: a crafted file can point back at itself, and with several such links
/// a limit on the depth alone would still mean billions of steps.
fn name_tree<'a>(d: &'a Document, root: &'a Dictionary) -> Vec<&'a Object> {
    let (mut out, mut todo, mut seen) = (vec![], vec![root], HashSet::new());
    while let Some(node) = todo.pop() {
        if !seen.insert(node as *const Dictionary) || out.len() > 10_000 {
            continue;
        }
        if let Some(Object::Array(a)) = get(d, node, b"Names") {
            out.extend(a.iter().skip(1).step_by(2));
        }
        if let Some(Object::Array(a)) = get(d, node, b"Kids") {
            todo.extend(
                a.iter()
                    .rev()
                    .filter_map(|k| d.dereference(k).ok()?.1.as_dict().ok()),
            );
        }
    }
    out
}
fn attached(d: &Document) -> Vec<&Dictionary> {
    let mut v = vec![];
    if let Some(t) = d
        .catalog()
        .ok()
        .and_then(|c| dict(d, c, b"Names"))
        .and_then(|n| dict(d, n, b"EmbeddedFiles"))
    {
        v = name_tree(d, t);
    }
    let mut out: Vec<&Dictionary> = v
        .into_iter()
        .filter_map(|o| d.dereference(o).ok()?.1.as_dict().ok())
        .collect();
    // Files pinned to a page
    for o in d.objects.values() {
        if let Object::Dictionary(a) = o {
            if name(d, a, b"Subtype") == "FileAttachment" {
                out.extend(dict(d, a, b"FS"));
            }
        }
    }
    out.retain(|f| dict(d, f, b"EF").is_some());
    let mut seen = HashSet::new();
    out.retain(|f| seen.insert(*f as *const _));
    out
}
fn file_name(d: &Document, f: &Dictionary) -> String {
    let n = text(d, f, b"UF")
        .or_else(|| text(d, f, b"F"))
        .unwrap_or_default();
    // Only the last part: a name in the file must not choose a folder.
    let n = n
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_matches(['.', ' '])
        .to_string();
    let n: String = n
        .chars()
        .map(|c| {
            if "<>:\"|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .take(120)
        .collect();
    if n.is_empty() {
        "attachment".into()
    } else {
        n
    }
}
fn file_stream<'a>(d: &'a Document, f: &'a Dictionary) -> Option<&'a lopdf::Stream> {
    let e = dict(d, f, b"EF")?;
    get(d, e, b"UF")
        .or_else(|| get(d, e, b"F"))?
        .as_stream()
        .ok()
}
/// Content of an attached file, by its position in the report.
pub fn attachment(d: &Document, index: usize) -> Result<(String, Vec<u8>)> {
    let f = *attached(d)
        .get(index)
        .ok_or("This attachment does not exist.")?;
    let s = file_stream(d, f).ok_or("The attachment is damaged.")?;
    let b = if s.dict.has(b"Filter") {
        s.decompressed_content()
            .map_err(|e| format!("The attachment is damaged: {e}"))?
    } else {
        s.content.clone()
    };
    Ok((file_name(d, f), b))
}

fn access(d: &Document) -> Access {
    let Ok(c) = d.catalog() else {
        return Access::default();
    };
    let mut a = Access {
        tagged: c.has(b"StructTreeRoot")
            && dict(d, c, b"MarkInfo")
                .and_then(|m| get(d, m, b"Marked"))
                .is_some_and(|m| *m == Object::Boolean(true)),
        language: text(d, c, b"Lang").filter(|l| !l.is_empty()),
        title: d
            .trailer
            .get(b"Info")
            .ok()
            .and_then(|i| d.dereference(i).ok())
            .and_then(|i| i.1.as_dict().ok())
            .and_then(|i| text(d, i, b"Title"))
            .is_some_and(|t| !t.trim().is_empty()),
        title_shown: dict(d, c, b"ViewerPreferences")
            .and_then(|m| get(d, m, b"DisplayDocTitle"))
            .is_some_and(|m| *m == Object::Boolean(true)),
        contents: c.has(b"Outlines"),
        ..Default::default()
    };
    let roles = dict(d, c, b"StructTreeRoot").and_then(|r| dict(d, r, b"RoleMap"));
    for o in d.objects.values() {
        let Object::Dictionary(e) = o else { continue };
        if !e.has(b"S") || !(e.has(b"P") || name(d, e, b"Type") == "StructElem") || e.has(b"URI") {
            continue;
        }
        let mut s = name(d, e, b"S");
        if let Some(r) = roles
            .map(|r| name(d, r, s.as_bytes()))
            .filter(|r| !r.is_empty())
        {
            s = r;
        }
        match s.as_str() {
            "H" | "H1" | "H2" | "H3" | "H4" | "H5" | "H6" => a.headings += 1,
            "Table" => a.tables += 1,
            "Figure" => {
                a.figures += 1;
                if text(d, e, b"Alt")
                    .or_else(|| text(d, e, b"ActualText"))
                    .is_none_or(|t| t.trim().is_empty())
                {
                    a.figures_without_text += 1;
                }
            }
            _ => {}
        }
    }
    a
}

fn pdfa(d: &Document, encrypted: bool, fonts: &[Font], scripts: usize, files: usize) -> Pdfa {
    let mut p = Pdfa::default();
    let Ok(c) = d.catalog() else { return p };
    let xmp = get(d, c, b"Metadata")
        .and_then(|m| m.as_stream().ok())
        .map(|s| {
            String::from_utf8_lossy(
                &s.decompressed_content()
                    .unwrap_or_else(|_| s.content.clone()),
            )
            .into_owned()
        });
    // Either <pdfaid:part>2</pdfaid:part> or pdfaid:part="2"
    let field = |k: &str| {
        let t = xmp.as_deref()?;
        let at = t.find(&format!("pdfaid:{k}"))? + k.len() + 7;
        t[at..]
            .trim_start_matches(['>', '=', '"', '\'', ' '])
            .chars()
            .next()
            .filter(|c| c.is_ascii_alphanumeric())
    };
    let part = field("part");
    p.claims = part.map(|n| {
        format!(
            "PDF/A-{n}{}",
            field("conformance").map_or(String::new(), |c| c.to_lowercase().to_string())
        )
    });
    let mut bad = |b: bool, t: &str| b.then(|| p.problems.push(t.into()));
    bad(part.is_none(), "The file does not state that it is PDF/A.");
    bad(encrypted, "It is encrypted.");
    bad(
        fonts.iter().any(|f| !f.embedded),
        "Not all fonts are embedded.",
    );
    let intent = get(d, c, b"OutputIntents")
        .and_then(|o| o.as_array().ok())
        .is_some_and(|a| {
            a.iter().any(|i| {
                d.dereference(i)
                    .ok()
                    .and_then(|i| i.1.as_dict().ok())
                    .is_some_and(|i| name(d, i, b"S") == "GTS_PDFA1")
            })
        });
    bad(
        !intent,
        "It has no color profile for output (output intent).",
    );
    bad(scripts > 0, "It contains scripts.");
    bad(
        files > 0 && matches!(part, None | Some('1')),
        "It has attached files.",
    );
    bad(!d.trailer.has(b"ID"), "It has no file identifier.");
    let filter = |k: &[u8]| {
        d.objects.values().any(|o| match o {
            Object::Stream(s) => match get(d, &s.dict, b"Filter") {
                Some(Object::Name(n)) => n == k,
                Some(Object::Array(a)) => a.iter().any(|n| n.as_name().is_ok_and(|n| n == k)),
                _ => false,
            },
            _ => false,
        })
    };
    bad(filter(b"LZWDecode"), "It uses LZW compression.");
    let clear = d.objects.values().any(|o| match o {
        Object::Stream(s) => get(d, &s.dict, b"SMask").is_some_and(|m| m.as_stream().is_ok()),
        Object::Dictionary(g) => [&b"ca"[..], b"CA"].iter().any(|k| {
            name(d, g, b"Type") == "ExtGState"
                && get(d, g, k)
                    .and_then(|v| v.as_float().ok())
                    .is_some_and(|v| v < 1.0)
        }),
        _ => false,
    });
    bad(
        clear && part == Some('1'),
        "It uses transparency, which PDF/A-1 does not allow.",
    );
    p
}

/// `encrypted` tells how the file was stored; `d` is already decrypted.
pub fn report(d: &Document, encrypted: bool) -> Report {
    let fonts = fonts(d);
    let (mut scripts, mut launches, mut web_links, mut missing, mut broken) =
        (0, 0, 0, BTreeSet::new(), 0);
    let mut look = |x: &Dictionary| match name(d, x, b"S").as_str() {
        "JavaScript" => scripts += 1,
        "Launch" => launches += 1,
        "URI" => web_links += 1,
        _ => {}
    };
    fn walk(
        o: &Object,
        look: &mut impl FnMut(&Dictionary),
        refs: &mut impl FnMut(ObjectId),
        depth: usize,
    ) {
        if depth > 100 {
            return;
        }
        match o {
            Object::Reference(r) => refs(*r),
            Object::Array(a) => a.iter().for_each(|x| walk(x, look, refs, depth + 1)),
            Object::Dictionary(x) => {
                look(x);
                x.iter().for_each(|(_, v)| walk(v, look, refs, depth + 1));
            }
            Object::Stream(s) => s
                .dict
                .iter()
                .for_each(|(_, v)| walk(v, look, refs, depth + 1)),
            _ => {}
        }
    }
    let mut refs = |r: ObjectId| {
        if !d.objects.contains_key(&r) {
            missing.insert(r);
        }
    };
    for o in d.objects.values() {
        walk(o, &mut look, &mut refs, 0);
        if let Object::Stream(s) = o {
            // Pictures are checked when pages are drawn; here only what the structure needs.
            let flate = name(d, &s.dict, b"Filter") == "FlateDecode";
            if flate
                && name(d, &s.dict, b"Subtype") != "Image"
                && s.content.len() < 20 << 20
                && s.decompressed_content().is_err()
            {
                broken += 1;
            }
        }
    }
    let files: Vec<Attachment> = attached(d)
        .into_iter()
        .map(|f| Attachment {
            name: file_name(d, f),
            size: file_stream(d, f).and_then(|s| {
                dict(d, &s.dict, b"Params")
                    .and_then(|p| get(d, p, b"Size"))
                    .and_then(|v| v.as_i64().ok())
                    .or((!s.dict.has(b"Filter")).then_some(s.content.len() as i64))
            }),
            note: text(d, f, b"Desc").unwrap_or_default(),
        })
        .collect();
    let layers = d
        .catalog()
        .ok()
        .and_then(|c| dict(d, c, b"OCProperties"))
        .and_then(|o| get(d, o, b"OCGs"))
        .and_then(|a| a.as_array().ok())
        .into_iter()
        .flatten()
        .filter_map(|l| text(d, d.dereference(l).ok()?.1.as_dict().ok()?, b"Name"))
        .collect();
    Report {
        access: access(d),
        pdfa: pdfa(d, encrypted, &fonts, scripts, files.len()),
        encrypted,
        fonts,
        files,
        layers,
        scripts,
        launches,
        web_links,
        missing_objects: missing.len(),
        broken_streams: broken,
        objects: d.objects.len(),
    }
}
