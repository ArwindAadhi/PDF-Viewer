//! Changes text that is already in a PDF. The words are really replaced in the page's drawing operators; nothing is
//! covered up. Everything else on the page keeps its bytes.
//!
//! PDFium's own text functions were tried first and are not enough: they report success for letters that the font does
//! not contain, do not reach text inside forms, and write the whole page anew.
mod change;
mod find;
mod font;
mod layout;
mod lex;
mod scan;
mod tables;

use crate::text::Fonts;
use crate::{deref, inherited, Error};
use document_core::edit::TextEdit;
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A piece of text that can be changed on its own: a paragraph, a line or a table cell.
#[derive(Clone, Debug, Serialize)]
pub struct TextBlock {
    pub id: u32,
    pub text: String,
    /// corners in the page's user space
    pub quad: [[f32; 2]; 4],
    pub lines: usize,
    pub font: String,
    pub size: f32,
    /// why it cannot be changed
    pub refuse: Option<String>,
}
/// What became of one change.
#[derive(Clone, Debug, Serialize)]
pub struct Changed {
    pub block: u32,
    /// bottom and top of the cursor before each character and after the last
    pub carets: Vec<[f32; 4]>,
    pub rows: Vec<u32>,
    /// installed fonts that only resemble the original
    pub closest: Vec<String>,
    pub crowded: bool,
    /// corners of the changed text in the page's user space
    pub quad: [[f32; 2]; 4],
}
#[derive(Clone, Debug, Serialize)]
pub struct PageBlocks {
    pub blocks: Vec<TextBlock>,
    /// the page shows a picture and has no text
    pub scan: bool,
}

/// Reads the names of the installed fonts, which would otherwise delay the first letter.
pub fn warm_up() {
    find::installed();
}

fn page_dict(doc: &Document, page: ObjectId) -> Dictionary {
    inherited(doc, page)
}
fn area(doc: &Document, d: &Dictionary) -> [f64; 4] {
    crate::rect_of(doc, d.get(b"CropBox").ok())
        .or_else(|| crate::rect_of(doc, d.get(b"MediaBox").ok()))
        .unwrap_or([0.0, 0.0, 612.0, 792.0])
        .map(f64::from)
}

pub fn blocks(doc: &Document, page: ObjectId) -> Result<PageBlocks, Error> {
    let d = page_dict(doc, page);
    let Some(s) = scan::scan(doc, &d) else {
        return Ok(PageBlocks {
            blocks: vec![],
            scan: false,
        });
    };
    let paper = area(doc, &d);
    let size = |b: &[f64; 4]| (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0);
    let big = s.pictures.iter().any(|p| size(p) > 0.3 * size(&paper));
    let all = layout::blocks(&s);
    Ok(PageBlocks {
        scan: all.is_empty() && big,
        blocks: all
            .iter()
            .map(|b| {
                let (l, z) = (&b.lines[0], &b.lines[b.lines.len() - 1]);
                let (left, right) = (
                    b.lines.iter().map(|l| l.left).fold(f64::MAX, f64::min),
                    b.lines.iter().map(|l| l.right).fold(f64::MIN, f64::max),
                );
                let (low, high) = (z.base - layout::DOWN * z.size, l.base + layout::UP * l.size);
                let g = b.lines[0].units.iter().flat_map(|u| &u.glyphs).next();
                TextBlock {
                    id: b.id,
                    text: b.text(),
                    quad: [
                        b.point(left, low),
                        b.point(right, low),
                        b.point(right, high),
                        b.point(left, high),
                    ]
                    .map(|p| p.map(|v| v as f32)),
                    lines: b.lines.len(),
                    font: g.map_or(String::new(), |g| {
                        s.sites[s.glyphs[*g].site].text.font.traits.name.clone()
                    }),
                    size: l.size as f32,
                    refuse: b.refuse.clone(),
                }
            })
            .collect(),
    })
}

/// Makes the changes in one page. Other pages keep their text, even if they share its contents or forms.
pub fn apply(
    doc: &mut Document,
    page: ObjectId,
    edits: &[&TextEdit],
    fonts: &mut Fonts,
) -> Result<Vec<Changed>, Error> {
    let mut d = page_dict(doc, page);
    let s = scan::scan(doc, &d).ok_or("The contents of this page could not be read.")?;
    let all = layout::blocks(&s);
    let paper = area(doc, &d);
    let mut out = vec![];
    let mut parts: BTreeMap<usize, Vec<(usize, change::SiteEdit)>> = BTreeMap::new();
    let mut touched = HashSet::new();
    for e in edits {
        let b = all
            .iter()
            .find(|b| b.id == e.block)
            .filter(|b| b.text() == e.was)
            .ok_or("This text is no longer where it was, so the change does not fit.")?;
        if let Some(r) = &b.refuse {
            return Err(Error::Other(r.clone()));
        }
        let p = change::plan(&s, &all, b, &e.text, paper).map_err(Error::Other)?;
        for (i, x) in p.sites {
            touched.insert(i);
            parts.entry(s.sites[i].stream).or_default().push((i, x));
        }
        out.push(Changed {
            block: b.id,
            carets: p.carets,
            rows: p.rows,
            closest: p.closest,
            crowded: p.crowded,
            quad: p.quad,
        });
    }
    // The page may have been changed and saved before, with fonts of the same names.
    let taken: Vec<Vec<u8>> = s
        .parts
        .iter()
        .filter_map(|p| scan::dict_of(doc, &p.res, b"Font"))
        .flat_map(|d| d.iter().map(|k| k.0.clone()).collect::<Vec<_>>())
        .collect();
    let tag = (0..)
        .map(|i| format!("OfT{i}f"))
        .find(|t| !taken.iter().any(|k| k.starts_with(t.as_bytes())))
        .unwrap();
    let mut cuts: BTreeMap<usize, Vec<(usize, usize, Vec<u8>)>> = BTreeMap::new();
    let mut needs: HashMap<usize, HashMap<usize, ObjectId>> = HashMap::new();
    let mut spans = HashSet::new();
    for (stream, list) in parts {
        // One operator can hold text of several blocks, such as cells of a table.
        let mut merged: BTreeMap<usize, change::SiteEdit> = BTreeMap::new();
        for (i, x) in list {
            let m = merged.entry(i).or_default();
            m.removed.extend(x.removed);
            m.runs.extend(x.runs);
        }
        for (i, x) in merged {
            let site = &s.sites[i];
            let op = &s.parts[stream].ops[site.op];
            let mut new = match &op.name[..] {
                b"'" => "\nT*".to_string(),
                b"\"" => {
                    let raw = |k: usize| op.args.get(k).and_then(lex::Tok::num).unwrap_or(0.0);
                    format!("\n{} Tw {} Tc T*", raw(0), raw(1))
                }
                _ => String::new(),
            };
            new += &change::rewrite(doc, fonts, site, &x, needs.entry(stream).or_default(), &tag);
            cuts.entry(stream)
                .or_default()
                .push((op.start, op.end, new.into_bytes()));
            if let Some(k) = site.span.filter(|k| {
                // Letters that only move keep their wording.
                s.glyphs
                    .iter()
                    .any(|g| g.site == i && x.removed.contains(&g.item))
                    && {
                        let written: usize = x.runs.iter().map(|r| r.count_own()).sum();
                        written < x.removed.len() || x.runs.iter().any(|r| !r.is_own())
                    }
                    && *k < s.spans.len()
            }) {
                spans.insert(k);
            }
        }
    }
    for k in spans {
        let span = &s.spans[k];
        let op = &s.parts[span.stream].ops[span.op];
        let id = match op.args.get(1) {
            Some(lex::Tok::Dict(d)) => d
                .iter()
                .find(|k| k.0 == b"MCID")
                .and_then(|k| k.1.num())
                .map(|v| v as i64),
            _ => s
                .sites
                .iter()
                .find(|x| x.span == Some(k))
                .and_then(|x| x.mcid),
        };
        let new = id.map_or("\n/Span <<>> BDC".to_string(), |i| {
            format!("\n/Span <</MCID {i}>> BDC")
        });
        cuts.entry(span.stream)
            .or_default()
            .push((op.start, op.end, new.into_bytes()));
    }
    // Inner forms first: each change gives the form a new copy, which its parent then has to name.
    let mut res: HashMap<usize, Dictionary> = HashMap::new();
    let mut made = 0;
    while let Some((i, mut list)) = cuts.pop_last() {
        let part = &s.parts[i];
        list.sort_by_key(|c| c.0);
        let mut bytes = Vec::with_capacity(part.bytes.len() + 1024);
        let mut pos = 0;
        for (a, b, new) in list {
            bytes.extend_from_slice(&part.bytes[pos..a]);
            bytes.extend(new);
            pos = b;
        }
        bytes.extend_from_slice(&part.bytes[pos..]);
        let mut r = res.remove(&i).unwrap_or_else(|| part.res.clone());
        if let Some(n) = needs.get(&i).filter(|n| !n.is_empty()) {
            let mut f = scan::dict_of(doc, &r, b"Font").unwrap_or_default();
            for (k, id) in n {
                f.set(format!("{tag}{k}"), *id);
            }
            r.set("Font", f);
        }
        match (part.parent, part.form) {
            (Some((up, op)), Some(form)) => {
                let mut dict = match doc.get_object(form)? {
                    Object::Stream(s) => s.dict.clone(),
                    _ => Dictionary::new(),
                };
                for k in [&b"Filter"[..], b"DecodeParms", b"Length"] {
                    dict.remove(k);
                }
                dict.set("Resources", r);
                let mut st = Stream::new(dict, bytes);
                let _ = st.compress();
                let id = doc.add_object(st);
                let pr = res.entry(up).or_insert_with(|| s.parts[up].res.clone());
                let mut x = scan::dict_of(doc, pr, b"XObject").unwrap_or_default();
                let name = loop {
                    made += 1;
                    let n = format!("OfTx{made}");
                    if !x.has(n.as_bytes()) {
                        break n;
                    }
                };
                x.set(name.as_str(), id);
                pr.set("XObject", x);
                let o = &s.parts[up].ops[op];
                cuts.entry(up).or_default().push((
                    o.start,
                    o.end,
                    format!("\n/{name} Do").into_bytes(),
                ));
            }
            _ => {
                let mut st = Stream::new(dictionary! {}, bytes);
                let _ = st.compress();
                let id = doc.add_object(st);
                d.set("Contents", id);
                d.set("Resources", r);
            }
        }
    }
    structure(doc, &d, &scan::mcids(&s, &touched));
    doc.objects.insert(page, d.into());
    Ok(out)
}

/// The document's outline of headings and paragraphs can hold a second wording of the text, which would now be wrong.
fn structure(doc: &mut Document, page: &Dictionary, ids: &HashSet<i64>) {
    let Some(key) = page
        .get(b"StructParents")
        .ok()
        .and_then(|k| deref(doc, k).as_i64().ok())
    else {
        return;
    };
    let found = (|| {
        let root = scan::dict_of(doc, doc.catalog().ok()?, b"StructTreeRoot")?;
        let mut todo = vec![scan::dict_of(doc, &root, b"ParentTree")?];
        let mut steps = 0;
        while let Some(n) = todo.pop() {
            steps += 1;
            if steps > 10_000 {
                return None;
            }
            if let Ok(v) = n.get(b"Nums").and_then(|v| deref(doc, v).as_array()) {
                for p in v.as_chunks::<2>().0 {
                    if deref(doc, &p[0]).as_i64().ok() == Some(key) {
                        return deref(doc, &p[1]).as_array().ok().cloned();
                    }
                }
            }
            if let Ok(k) = n.get(b"Kids").and_then(|v| deref(doc, v).as_array()) {
                todo.extend(
                    k.iter()
                        .filter_map(|k| deref(doc, k).as_dict().ok().cloned()),
                );
            }
        }
        None
    })();
    let Some(list) = found else { return };
    for i in ids {
        let mut next = list.get(*i as usize).and_then(|o| o.as_reference().ok());
        for _ in 0..60 {
            let Some(id) = next else { break };
            let Ok(e) = doc.get_dictionary_mut(id) else {
                break;
            };
            e.remove(b"ActualText");
            next = e.get(b"P").ok().and_then(|p| p.as_reference().ok());
        }
    }
}

/// A page taken out of its document, ready to be changed again and again while someone types.
pub struct Draft {
    doc: Document,
    page: ObjectId,
}
impl Draft {
    pub fn new(doc: &Document, index: u32) -> Result<Draft, Error> {
        let page = doc
            .page_iter()
            .nth(index as usize)
            .ok_or("That page does not exist.")?;
        let (doc, page) = single_page(doc, page)?;
        Ok(Draft { doc, page })
    }
    pub fn blocks(&self) -> Result<PageBlocks, Error> {
        blocks(&self.doc, self.page)
    }
    /// The page with these changes, as a file with one page.
    pub fn with(&self, edits: &[&TextEdit]) -> Result<(Vec<u8>, Vec<Changed>), Error> {
        let mut doc = self.doc.clone();
        let mut fonts = Fonts::default();
        let r = apply(&mut doc, self.page, edits, &mut fonts)?;
        fonts.finish(&mut doc).map_err(Error::Other)?;
        // The picture alone counts here, so what is no longer used may stay inside.
        let mut out = vec![];
        doc.save_to(&mut out)
            .map_err(|e| Error::Other(e.to_string()))?;
        Ok((out, r))
    }
}

/// One page as a file of its own, with everything it needs and all annotations in their order. For showing changes
/// before they are saved.
pub fn single_page(doc: &Document, page: ObjectId) -> Result<(Document, ObjectId), Error> {
    let mut out = Document::with_version(doc.version.clone());
    let mut d = page_dict(doc, page);
    let root = out.new_object_id();
    // Follow only what the page uses. Other pages, which links lead to, stay out.
    let mut ids: HashMap<ObjectId, ObjectId> = HashMap::new();
    let new_page = out.new_object_id();
    ids.insert(page, new_page);
    d.remove(b"Parent");
    let mut todo: Vec<(ObjectId, Object)> = vec![(new_page, d.into())];
    let mut cat = dictionary! { "Type" => "Catalog", "Pages" => root };
    if let Ok(c) = doc.catalog() {
        for k in [&b"AcroForm"[..], b"OCProperties"] {
            if let Ok(v) = c.get(k) {
                cat.set(k, v.clone());
            }
        }
    }
    let cid = out.new_object_id();
    todo.push((cid, cat.into()));
    let is_page = |o: &Object| {
        o.as_dict()
            .ok()
            .and_then(|d| d.get(b"Type").ok()?.as_name().ok())
            .is_some_and(|n| n == b"Page" || n == b"Pages")
    };
    while let Some((id, mut o)) = todo.pop() {
        crate::map_refs(&mut o, &mut |r| {
            if *r == root && id == cid {
                return;
            }
            let old = *r;
            *r = *ids.entry(old).or_insert_with(|| {
                let n = out.new_object_id();
                let v = doc.get_object(old).cloned().unwrap_or(Object::Null);
                todo.push((n, if is_page(&v) { Object::Null } else { v }));
                n
            });
        });
        out.objects.insert(id, o);
    }
    if let Ok(d) = out.get_dictionary_mut(new_page) {
        d.set("Parent", root);
    }
    out.objects.insert(
        root,
        dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![new_page.into()] }.into(),
    );
    out.trailer.set("Root", cid);
    Ok((out, new_page))
}
