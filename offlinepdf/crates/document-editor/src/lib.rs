//! Writes a new PDF from untouched source files plus the edits kept in memory.
mod forms;
pub mod retext;
mod shapes;
mod shrink;
pub use shrink::Shrink;
pub mod sign;
pub mod text;
pub mod xfa;

use document_core::edit::{Decor, EditState, OutlineNode, PageRef, Uid};
pub use lopdf::Document;
use lopdf::{dictionary, Dictionary, LoadOptions, Object, ObjectId, Stream};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write;
use text::{n, shape, Fonts, Needs};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Other(String),
    #[error("The structure of this PDF could not be read: {0}")]
    Pdf(#[from] lopdf::Error),
    #[error("The password protection of this file cannot be kept while saving. Save a copy without a password instead.")]
    CannotKeepPassword,
    #[error("This PDF has a digital signature, which any change makes invalid.")]
    Signed,
    /// signing must start from a freshly written copy
    #[error("The structure of this file does not allow adding a signature to it as it is.")]
    Unsuited,
}
impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Error::Other(s.into())
    }
}

pub struct SourceFile {
    pub bytes: Vec<u8>,
    pub password: Option<String>,
    /// number of pages the viewer shows for this file
    pub count: u32,
}
/// What the caller provides on demand.
pub trait Host: Sync {
    /// A repaired copy without password protection, for files that cannot be read directly.
    fn repaired(&self, source: usize) -> Result<Vec<u8>, String>;
    /// PNG bytes of a placed picture.
    fn image(&self, key: &str) -> Result<Vec<u8>, String>;
}

#[derive(Clone, Default)]
pub enum Protection {
    /// as in the first source file
    #[default]
    Keep,
    Remove,
    Set {
        user: String,
        owner: String,
        /// permission bits of the PDF format
        permissions: u32,
        /// 32 random bytes
        key: [u8; 32],
    },
}
/// Recognised text for the invisible layer over a scan. `at` is the middle of the word's left edge in points from the top
/// left corner of the page as displayed; `angle` is clockwise in degrees.
#[derive(Clone, Debug)]
pub struct LayerWord {
    pub text: String,
    pub at: [f32; 2],
    pub w: f32,
    pub h: f32,
    pub angle: f32,
}
#[derive(Clone, Default)]
pub struct Options {
    /// searchable text to put on pages, by position
    pub layer: BTreeMap<usize, Vec<LayerWord>>,
    /// only these pages, for extracting and splitting
    pub only: Option<Vec<Uid>>,
    pub protection: Protection,
    pub shrink: Option<Shrink>,
    /// turn annotations and form fields into plain page content
    pub flatten: bool,
    /// go ahead although digital signatures are lost
    pub drop_signatures: bool,
    /// for {title} and {date}
    pub title: String,
    pub date: String,
    /// PDF date such as D:20260101120000Z
    pub now: String,
}

/// Builds the file. Runs on its own thread with a large stack, because hostile files nest deeply.
pub fn build(
    sources: Vec<SourceFile>,
    state: &EditState,
    options: &Options,
    host: &dyn Host,
) -> Result<Vec<u8>, Error> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("save".into())
            .stack_size(64 << 20)
            .spawn_scoped(s, || Builder::run(sources, state, options, host))
            .map_err(|e| Error::Other(e.to_string()))?
            .join()
            .unwrap_or_else(|_| Err("This PDF has a structure that could not be processed.".into()))
    })
}

/// Reads a document the way `build` does.
pub fn load(i: usize, s: &SourceFile, host: &dyn Host) -> Result<Document, Error> {
    deep(|| Ok(read(i, s, host)?.0))
}
/// Runs with a large stack, because hostile files nest deeply.
pub fn deep<T: Send>(f: impl FnOnce() -> Result<T, Error> + Send) -> Result<T, Error> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(s, f)
            .map_err(|e| Error::Other(e.to_string()))?
            .join()
            .unwrap_or_else(|_| Err("This PDF has a structure that could not be processed.".into()))
    })
}

// ---- small helpers ----------------------------------------------------------------------------------------------
pub(crate) fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map_or(&Object::Null, |x| x.1)
}
pub(crate) fn real(v: f32) -> Object {
    // Three decimals are far below what can be seen and keep files small.
    Object::Real((v as f64 * 1000.0).round() / 1000.0)
}
pub(crate) fn num(o: &Object) -> Option<f32> {
    match o {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(r) => Some(*r as f32),
        _ => None,
    }
}
pub(crate) fn name_of(o: &Object) -> String {
    o.as_name()
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .unwrap_or_default()
}
/// Text of a PDF string (UTF-16 with a mark, UTF-8 with a mark, or close to Latin-1).
pub(crate) fn string_of(o: &Object) -> String {
    let b = match o {
        Object::String(b, _) => b.as_slice(),
        Object::Name(b) => return String::from_utf8_lossy(b).into_owned(),
        _ => return String::new(),
    };
    match b {
        [0xFE, 0xFF, r @ ..] => String::from_utf16_lossy(
            &r.as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        ),
        [0xFF, 0xFE, r @ ..] => String::from_utf16_lossy(
            &r.as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        ),
        [0xEF, 0xBB, 0xBF, r @ ..] => String::from_utf8_lossy(r).into_owned(),
        _ => b.iter().map(|c| *c as char).collect(),
    }
}
pub(crate) fn text_string(s: &str) -> Object {
    if s.is_ascii() {
        return Object::string_literal(s);
    }
    let mut b = vec![0xFE, 0xFF];
    s.encode_utf16().for_each(|v| b.extend(v.to_be_bytes()));
    Object::String(b, lopdf::StringFormat::Hexadecimal)
}
pub(crate) fn rgb(hex: &str) -> [f32; 3] {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    [16, 8, 0].map(|s| ((v >> s) & 255) as f32 / 255.0)
}
pub(crate) fn rgb_ops(hex: &str, stroke: bool) -> String {
    let c = rgb(hex);
    format!(
        "{} {} {} {}\n",
        n(c[0]),
        n(c[1]),
        n(c[2]),
        if stroke { "RG" } else { "rg" }
    )
}
pub(crate) fn rect_of(doc: &Document, o: Option<&Object>) -> Option<[f32; 4]> {
    let v: Vec<f32> = deref(doc, o?)
        .as_array()
        .ok()?
        .iter()
        .filter_map(|x| num(deref(doc, x)))
        .collect();
    (v.len() == 4).then(|| {
        [
            v[0].min(v[2]),
            v[1].min(v[3]),
            v[0].max(v[2]),
            v[1].max(v[3]),
        ]
    })
}
fn map_refs(o: &mut Object, f: &mut impl FnMut(&mut ObjectId)) {
    match o {
        Object::Reference(id) => f(id),
        Object::Array(a) => a.iter_mut().for_each(|x| map_refs(x, f)),
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, x)| map_refs(x, f)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|(_, x)| map_refs(x, f)),
        _ => {}
    }
}
fn fill_tokens(s: &str, index: usize, count: usize, o: &Options) -> String {
    s.replace("{page}", &(index + 1).to_string())
        .replace("{pages}", &count.to_string())
        .replace("{title}", &o.title)
        .replace("{date}", &o.date)
}

/// Page a destination leads to: an array, a name, or a dictionary holding one.
fn target(doc: &Document, dest: &Object, depth: usize) -> Option<Vec<Object>> {
    if depth > 8 {
        return None;
    }
    match deref(doc, dest) {
        Object::Array(a) => Some(a.clone()),
        Object::Dictionary(d) => target(doc, d.get(b"D").ok()?, depth + 1),
        Object::Name(k) => {
            let d = deref(doc, doc.catalog().ok()?.get(b"Dests").ok()?)
                .as_dict()
                .ok()?;
            target(doc, d.get(k).ok()?, depth + 1)
        }
        Object::String(k, _) => {
            let names = deref(doc, doc.catalog().ok()?.get(b"Names").ok()?)
                .as_dict()
                .ok()?;
            let v = lookup(doc, names.get(b"Dests").ok()?, k)?;
            target(doc, &v, depth + 1)
        }
        _ => None,
    }
}
/// Finds a name in a name tree. Every node is visited once, because a crafted file can point back at itself.
fn lookup(doc: &Document, root: &Object, key: &[u8]) -> Option<Object> {
    let (mut todo, mut seen) = (vec![root], HashSet::new());
    while let Some(node) = todo.pop() {
        let Ok(d) = deref(doc, node).as_dict() else {
            continue;
        };
        if !seen.insert(d as *const Dictionary) {
            continue;
        }
        if let Ok(v) = d.get(b"Names").and_then(|v| deref(doc, v).as_array()) {
            for p in v.as_chunks::<2>().0 {
                if matches!(deref(doc, &p[0]), Object::String(s, _) if s == key) {
                    return Some(p[1].clone());
                }
            }
        }
        let Ok(kids) = d.get(b"Kids").and_then(|v| deref(doc, v).as_array()) else {
            continue;
        };
        // Skip branches whose limits exclude the key.
        todo.extend(kids.iter().rev().filter(|k| {
            let limits = deref(doc, k)
                .as_dict()
                .ok()
                .and_then(|k| k.get(b"Limits").ok())
                .and_then(|l| deref(doc, l).as_array().ok());
            let end = |i: usize| match limits?.get(i).map(|x| deref(doc, x)) {
                Some(Object::String(s, _)) => Some(s.as_slice()),
                _ => None,
            };
            !matches!((end(0), end(1)), (Some(a), Some(b)) if key < a || key > b)
        }));
    }
    None
}
/// Destination of a link or outline entry inside its own document.
fn go_to(doc: &Document, d: &Dictionary) -> Option<Vec<Object>> {
    if let Ok(v) = d.get(b"Dest") {
        return target(doc, v, 0);
    }
    let a = deref(doc, d.get(b"A").ok()?).as_dict().ok()?;
    (name_of(a.get(b"S").ok()?) == "GoTo")
        .then(|| target(doc, a.get(b"D").ok()?, 0))
        .flatten()
}
fn is_go_to(doc: &Document, d: &Dictionary) -> bool {
    d.has(b"Dest")
        || d.get(b"A")
            .ok()
            .and_then(|a| deref(doc, a).as_dict().ok())
            .is_some_and(|a| a.get(b"S").is_ok_and(|s| name_of(s) == "GoTo"))
}
fn page_ref(dest: &[Object]) -> Option<ObjectId> {
    dest.first()?.as_reference().ok()
}

struct Builder<'a> {
    doc: Document,
    /// page objects of each source, in order
    pages: Vec<Vec<ObjectId>>,
    state: &'a EditState,
    options: &'a Options,
    host: &'a dyn Host,
    fonts: Fonts,
    images: shapes::Images,
    /// font of recognised text
    blank: Option<ObjectId>,
}

fn read(i: usize, s: &SourceFile, host: &dyn Host) -> Result<(Document, bool), Error> {
    let load = |b: &[u8], pw: Option<&str>| -> Result<Document, Error> {
        let mut d = Document::load_mem_with_options(
            b,
            LoadOptions {
                password: pw.map(String::from),
                ..Default::default()
            },
        )?;
        if d.is_encrypted() {
            d.decrypt(pw.unwrap_or(""))?;
        }
        let n = d.page_iter().count();
        if n != s.count as usize {
            return Err(Error::Other(format!(
                "{n} pages were found instead of {}.",
                s.count
            )));
        }
        Ok(d)
    };
    let own = document_core::lock::separate(&s.bytes);
    match load(own.as_deref().unwrap_or(&s.bytes), s.password.as_deref()) {
        Ok(d) => Ok((d, false)),
        Err(first) => match host.repaired(i) {
            Ok(b) => Ok((load(&b, None)?, true)),
            Err(_) => Err(first),
        },
    }
}

impl<'a> Builder<'a> {
    fn run(
        sources: Vec<SourceFile>,
        state: &'a EditState,
        options: &'a Options,
        host: &'a dyn Host,
    ) -> Result<Vec<u8>, Error> {
        let mut it = sources.into_iter().enumerate();
        let (_, first) = it.next().ok_or("There is no document to save.")?;
        let size = first.bytes.len();
        let protected = first.password.is_some();
        let (mut doc, repaired) = read(0, &first, host)?;
        drop(first);
        let lock = doc.encryption_state.take();
        if repaired && protected && matches!(options.protection, Protection::Keep) {
            return Err(Error::CannotKeepPassword);
        }
        for k in [
            &b"Prev"[..],
            b"XRefStm",
            b"Size",
            b"W",
            b"Index",
            b"Type",
            b"Filter",
            b"DecodeParms",
            b"Length",
        ] {
            doc.trailer.remove(k);
        }
        let signed: Vec<ObjectId> = forms::signatures(&doc);
        if !signed.is_empty() && !options.drop_signatures {
            return Err(Error::Signed);
        }
        let mut b = Builder {
            pages: vec![doc.page_iter().collect()],
            doc,
            state,
            options,
            host,
            fonts: Fonts::default(),
            images: Default::default(),
            blank: None,
        };
        for (i, s) in it {
            // Files that were inserted but are no longer used stay out.
            let used = state.pages.iter().any(|p| p.src == Some(i as u32));
            let pages = if used { b.import(i, &s)? } else { vec![] };
            b.pages.push(pages);
        }
        b.drop_signatures()?;
        b.assemble()?;
        std::mem::take(&mut b.fonts)
            .finish(&mut b.doc)
            .map_err(Error::Other)?;
        b.write(lock, size)
    }

    /// Adds all objects of another file under new numbers.
    fn import(&mut self, i: usize, s: &SourceFile) -> Result<Vec<ObjectId>, Error> {
        let (mut src, _) = read(i, s, self.host)?;
        let ids: Vec<ObjectId> = src.page_iter().collect();
        // Named destinations belong to the other file's catalog; make them direct.
        for p in &ids {
            for a in annots(&src, *p) {
                let Object::Reference(id) = a else { continue };
                let Ok(d) = src.get_dictionary(id) else {
                    continue;
                };
                if is_go_to(&src, d) {
                    let to = go_to(&src, d);
                    let d = src.get_dictionary_mut(id)?;
                    d.remove(b"A");
                    d.remove(b"Dest");
                    if let Some(t) = to {
                        d.set("Dest", t);
                    }
                }
            }
        }
        let form = forms::acroform(&src);
        let shift = self.doc.max_id;
        let mv = |id: &mut ObjectId| id.0 += shift;
        self.doc.max_id = shift
            .checked_add(
                src.max_id
                    .max(src.objects.keys().map(|k| k.0).max().unwrap_or(0)),
            )
            .ok_or("The combined document has too many objects.")?;
        for (mut id, mut o) in src.objects {
            mv(&mut id);
            map_refs(&mut o, &mut { mv });
            self.doc.objects.insert(id, o);
        }
        if src.version > self.doc.version {
            self.doc.version = src.version;
        }
        if let Some(f) = form {
            self.adopt_fields(f, shift, i)?;
        }
        Ok(ids.into_iter().map(|p| (p.0 + shift, p.1)).collect())
    }

    /// Adds the other file's form fields below one named parent, so equal names stay separate.
    fn adopt_fields(&mut self, f: Dictionary, shift: u32, i: usize) -> Result<(), Error> {
        let mut o = Object::Dictionary(f);
        map_refs(&mut o, &mut |id| id.0 += shift);
        let Object::Dictionary(f) = o else {
            return Ok(());
        };
        let kids: Vec<Object> = f
            .get(b"Fields")
            .ok()
            .and_then(|v| deref(&self.doc, v).as_array().ok())
            .cloned()
            .unwrap_or_default();
        if kids.is_empty() {
            return Ok(());
        }
        let mut base = forms::acroform(&self.doc).unwrap_or_default();
        let taken: HashSet<String> = forms::fields(&self.doc)
            .into_iter()
            .map(|f| f.name)
            .collect();
        let mut name = format!("Inserted{i}");
        while taken.iter().any(|t| t.starts_with(&name)) {
            name.push('_');
        }
        let mut parent =
            dictionary! { "T" => Object::string_literal(name), "Kids" => kids.clone() };
        for k in [&b"DA"[..], b"Q"] {
            if let Ok(v) = f.get(k) {
                parent.set(k, v.clone());
            }
        }
        let pid = self.doc.add_object(parent);
        for k in &kids {
            if let Ok(d) = k
                .as_reference()
                .and_then(|r| self.doc.get_dictionary_mut(r))
            {
                d.set("Parent", pid);
            }
        }
        let mut all = base
            .get(b"Fields")
            .ok()
            .and_then(|v| deref(&self.doc, v).as_array().ok())
            .cloned()
            .unwrap_or_default();
        all.push(pid.into());
        base.set("Fields", all);
        // Fonts that the fields' appearance strings name.
        let fonts_of = |doc: &Document, d: &Dictionary| {
            d.get(b"DR")
                .ok()
                .and_then(|r| deref(doc, r).as_dict().ok())
                .and_then(|r| r.get(b"Font").ok())
                .and_then(|r| deref(doc, r).as_dict().ok())
                .cloned()
                .unwrap_or_default()
        };
        let mut merged = fonts_of(&self.doc, &f);
        for (k, v) in fonts_of(&self.doc, &base).iter() {
            merged.set(k.clone(), v.clone());
        }
        let mut dr = base
            .get(b"DR")
            .ok()
            .and_then(|r| deref(&self.doc, r).as_dict().ok())
            .cloned()
            .unwrap_or_default();
        dr.set("Font", merged);
        base.set("DR", dr);
        let id = self.doc.add_object(base);
        self.doc.catalog_mut()?.set("AcroForm", id);
        Ok(())
    }

    fn assemble(&mut self) -> Result<(), Error> {
        let mut state = self.state.clone();
        if let Some(only) = &self.options.only {
            let set: HashSet<_> = only.iter().collect();
            state.pages.retain(|p| set.contains(&p.uid));
        }
        if state.pages.is_empty() {
            return Err("There are no pages to save.".into());
        }
        // Values first: flattening and page copies must show them.
        forms::fill(&mut self.doc, &state.form, &mut self.fonts)?;

        let originals: Vec<ObjectId> = self.pages.concat();
        let mut used: HashSet<ObjectId> = HashSet::new();
        let mut out: Vec<ObjectId> = Vec::with_capacity(state.pages.len());
        let count = state.pages.len();
        let root = self.doc.new_object_id();
        // Links must find pages wherever they moved, so inherited attributes are read before anything changes.
        let flat: HashMap<ObjectId, Dictionary> = state
            .pages
            .iter()
            .filter_map(|p| self.source_page(p))
            .map(|id| (id, inherited(&self.doc, id)))
            .collect();
        for p in &state.pages {
            let id = match self.source_page(p) {
                None => {
                    if p.src.is_some() {
                        return Err("A page of a source file is missing.".into());
                    }
                    let [w, h] = p.blank.unwrap_or([595.0, 842.0]);
                    self.doc.add_object(dictionary! {
                        "Type" => "Page", "MediaBox" => vec![0.into(), 0.into(), real(w), real(h)], "Resources" => dictionary! {},
                    })
                }
                Some(id) if used.insert(id) => {
                    self.doc.objects.insert(id, flat[&id].clone().into());
                    id
                }
                Some(id) => self.copy_page(&flat[&id])?,
            };
            self.doc.get_dictionary_mut(id)?.set("Parent", root);
            out.push(id);
        }

        // Copies were made from unedited pages; now apply what belongs to each page.
        for (i, (p, id)) in state.pages.iter().zip(&out).enumerate() {
            let texts: Vec<_> = state.texts.iter().filter(|t| t.page == p.uid).collect();
            if !texts.is_empty() {
                retext::apply(&mut self.doc, *id, &texts, &mut self.fonts)?;
            }
            let own = self
                .doc
                .get_dictionary(*id)?
                .get(b"Rotate")
                .ok()
                .and_then(|r| num(deref(&self.doc, r)))
                .map_or(0, |r| (r as i64 / 90).rem_euclid(4));
            let rot = (own + p.rot as i64) % 4;
            let d = self.doc.get_dictionary_mut(*id)?;
            if rot == 0 {
                d.remove(b"Rotate");
            } else {
                d.set("Rotate", rot * 90);
            }
            if let Some(c) = p.crop {
                d.set("CropBox", c.map(real).to_vec());
                for k in [&b"TrimBox"[..], b"BleedBox", b"ArtBox"] {
                    d.remove(k);
                }
            }
            self.page_annots(&state, p.uid, *id)?;
            if let Some(words) = self.options.layer.get(&i) {
                self.text_layer(*id, words, rot as u8)?;
            }
            if let Some(decor) = &state.decor {
                self.decorate(*id, decor, i, count, rot as u8)?;
            }
        }

        let kept: HashSet<ObjectId> = out.iter().copied().collect();
        let gone: Vec<ObjectId> = originals
            .into_iter()
            .filter(|p| !kept.contains(p))
            .collect();
        self.drop_pages(&gone, &kept)?;
        let order_changed = self.pages[0] != out;
        self.doc.objects.insert(
            root,
            dictionary! { "Type" => "Pages", "Count" => out.len() as i64, "Kids" => out.iter().map(|p| Object::Reference(*p)).collect::<Vec<_>>() }.into(),
        );
        let extract = self.options.only.is_some();
        let cat = self.doc.catalog_mut()?;
        cat.set("Pages", root);
        if order_changed || extract {
            cat.remove(b"PageLabels");
        }
        if extract {
            // An extract must not carry along attachments, scripts or the structure of other pages.
            for k in [
                &b"Names"[..],
                b"OpenAction",
                b"AA",
                b"StructTreeRoot",
                b"MarkInfo",
                b"Metadata",
                b"Outlines",
                b"Threads",
            ] {
                cat.remove(k);
            }
        } else if !gone.is_empty() {
            cat.remove(b"StructTreeRoot");
            cat.remove(b"MarkInfo");
        }
        if !extract {
            if let Some(o) = &state.outline {
                let map: HashMap<Uid, ObjectId> = state
                    .pages
                    .iter()
                    .map(|p| p.uid)
                    .zip(out.iter().copied())
                    .collect();
                self.write_outline(o, &map)?;
            } else if !gone.is_empty() {
                self.repair_outline(&kept)?;
            }
        }
        if self.options.flatten {
            for id in &out {
                self.flatten(*id, |_| true)?;
            }
            self.doc.catalog_mut()?.remove(b"AcroForm");
        }
        self.info(&state)?;
        Ok(())
    }

    /// Signatures cannot survive a rewrite. Their picture stays on the page as plain content, never as a signature.
    fn drop_signatures(&mut self) -> Result<(), Error> {
        let signed: HashSet<ObjectId> = forms::signatures(&self.doc).into_iter().collect();
        if signed.is_empty() {
            return Ok(());
        }
        for p in self.pages.concat() {
            let hit = |doc: &Document, a: &Object| {
                a.as_reference().is_ok_and(|r| signed.contains(&r)) && doc.get_dictionary(p).is_ok()
            };
            if annots(&self.doc, p).iter().any(|a| hit(&self.doc, a)) {
                let flat = inherited(&self.doc, p);
                self.doc.objects.insert(p, flat.into());
                self.flatten_some(p, &signed)?;
            }
        }
        forms::prune(&mut self.doc, &signed)?;
        if let Some(mut f) = forms::acroform(&self.doc) {
            f.remove(b"SigFlags");
            let id = self.doc.add_object(f);
            self.doc.catalog_mut()?.set("AcroForm", id);
        }
        self.doc.catalog_mut()?.remove(b"Perms");
        Ok(())
    }

    fn source_page(&self, p: &PageRef) -> Option<ObjectId> {
        self.pages
            .get(p.src? as usize)?
            .get(p.index as usize)
            .copied()
    }

    /// A second copy of a page. Its form fields become plain content, since a field cannot live on two pages.
    fn copy_page(&mut self, d: &Dictionary) -> Result<ObjectId, Error> {
        let mut d = d.clone();
        d.remove(b"StructParents");
        let id = self.doc.add_object(d.clone());
        let mut list = vec![];
        for a in array(&self.doc, d.get(b"Annots").ok()) {
            let Ok(mut x) = deref(&self.doc, &a).as_dict().cloned() else {
                continue;
            };
            if x.get(b"Subtype").is_ok_and(|s| name_of(s) == "Popup") {
                continue;
            }
            for k in [&b"Popup"[..], b"IRT", b"StructParent"] {
                x.remove(k);
            }
            x.set("P", id);
            list.push(self.doc.add_object(x).into());
        }
        self.doc
            .get_dictionary_mut(id)?
            .set("Annots", Object::Array(list));
        self.flatten(id, |s| s == "Widget")?;
        Ok(id)
    }

    fn page_annots(&mut self, state: &EditState, uid: Uid, page: ObjectId) -> Result<(), Error> {
        let mine: Vec<_> = state.annots.iter().filter(|a| a.page == uid).collect();
        let removed: BTreeSet<&str> = state
            .removed
            .iter()
            .filter(|r| r.0 == uid)
            .map(|r| r.1.as_str())
            .chain(mine.iter().map(|a| a.id.as_str()))
            .collect();
        if removed.is_empty() {
            return Ok(());
        }
        let old = annots(&self.doc, page);
        let (mut keep, mut dropped) = (vec![], HashSet::new());
        for (i, a) in old.into_iter().enumerate() {
            let d = deref(&self.doc, &a).as_dict().ok();
            let nm = d
                .and_then(|d| d.get(b"NM").ok())
                .map(|s| string_of(deref(&self.doc, s)))
                .unwrap_or_default();
            if removed.contains(nm.as_str())
                || (nm.is_empty() && removed.contains(format!("#{i}").as_str()))
            {
                dropped.extend(a.as_reference().ok());
            } else {
                keep.push(a);
            }
        }
        // Pop-up windows and replies go with the annotation they belong to.
        keep.retain(|a| {
            deref(&self.doc, a).as_dict().map_or(true, |d| {
                ![&b"Parent"[..], b"IRT"].iter().any(|k| {
                    name_of(d.get(b"Subtype").unwrap_or(&Object::Null)) != "Widget"
                        && d.get(k)
                            .and_then(Object::as_reference)
                            .is_ok_and(|r| dropped.contains(&r))
                })
            })
        });
        for a in mine {
            let mut kit = shapes::Kit {
                fonts: &mut self.fonts,
                images: &mut self.images,
                host: self.host,
                now: &self.options.now,
            };
            keep.push(shapes::build(&mut self.doc, page, a, &mut kit)?.into());
        }
        self.doc
            .get_dictionary_mut(page)?
            .set("Annots", Object::Array(keep));
        Ok(())
    }

    fn page_box(&self, page: ObjectId) -> [f32; 4] {
        let Ok(d) = self.doc.get_dictionary(page) else {
            return [0.0, 0.0, 612.0, 792.0];
        };
        let ok = |r: &[f32; 4]| r[2] - r[0] > 0.0 && r[3] - r[1] > 0.0;
        let m = rect_of(&self.doc, d.get(b"MediaBox").ok())
            .filter(ok)
            .unwrap_or([0.0, 0.0, 612.0, 792.0]);
        match rect_of(&self.doc, d.get(b"CropBox").ok()).filter(ok) {
            Some(c) => {
                let x = [
                    c[0].max(m[0]),
                    c[1].max(m[1]),
                    c[2].min(m[2]),
                    c[3].min(m[3]),
                ];
                if ok(&x) {
                    x
                } else {
                    m
                }
            }
            None => m,
        }
    }

    /// Draws extra content over a page whose own drawing state must not leak into it.
    fn add_content(
        &mut self,
        page: ObjectId,
        objects: &[(String, ObjectId)],
        ops: String,
    ) -> Result<(), Error> {
        let d = self.doc.get_dictionary(page)?;
        let mut res = d
            .get(b"Resources")
            .ok()
            .and_then(|r| deref(&self.doc, r).as_dict().ok())
            .cloned()
            .unwrap_or_default();
        let mut x = res
            .get(b"XObject")
            .ok()
            .and_then(|r| deref(&self.doc, r).as_dict().ok())
            .cloned()
            .unwrap_or_default();
        for (k, id) in objects {
            x.set(k.as_str(), *id);
        }
        res.set("XObject", x);
        let mut parts = match d.get(b"Contents") {
            Ok(Object::Reference(r)) => match self.doc.get_object(*r) {
                Ok(Object::Array(a)) => a.clone(),
                Ok(_) => vec![(*r).into()],
                _ => vec![],
            },
            Ok(Object::Array(a)) => a.clone(),
            _ => vec![],
        };
        parts.insert(
            0,
            self.doc
                .add_object(Stream::new(dictionary! {}, b"q\n".to_vec()))
                .into(),
        );
        parts.push(
            self.doc
                .add_object(Stream::new(
                    dictionary! {},
                    format!("\nQ\n{ops}").into_bytes(),
                ))
                .into(),
        );
        let d = self.doc.get_dictionary_mut(page)?;
        d.set("Contents", parts);
        d.set("Resources", res);
        Ok(())
    }

    /// Text that is not painted, but can be found, selected and copied.
    fn text_layer(&mut self, page: ObjectId, words: &[LayerWord], rot: u8) -> Result<(), Error> {
        let font = match self.blank {
            Some(f) => f,
            None => {
                let f = text::blank_font(&mut self.doc).map_err(Error::Other)?;
                *self.blank.insert(f)
            }
        };
        let b = self.page_box(page);
        let (m, ..) = shapes::upright(b, rot);
        let mut c = shapes::cm(m) + "BT 3 Tr\n";
        for k in words {
            // The font knows 16-bit characters; rare signs beyond them are left out.
            let mut t: Vec<char> = k
                .text
                .trim()
                .chars()
                .filter(|c| (*c as u32) < 0x1_0000)
                .collect();
            if t.is_empty() || !(k.w > 0.0 && k.h > 0.0) {
                continue;
            }
            // Right-to-left words are stored as they stand on the page, which is what readers expect.
            if t.iter()
                .any(|c| matches!(*c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefc))
            {
                t.reverse();
            }
            // Stretched, so that a selection covers exactly the printed word. Every sign is half an em wide.
            let sx = k.w / (t.len() as f32 * 0.5 * k.h);
            let (s, co) = k.angle.to_radians().sin_cos();
            // y points down here, so the text itself is flipped upright; its baseline lies a third below the middle.
            let (x, y) = (k.at[0] - s * k.h * 0.3, k.at[1] + co * k.h * 0.3);
            let hex: String = t
                .iter()
                .chain([&' '])
                .map(|c| format!("{:04X}", *c as u32))
                .collect();
            let _ = writeln!(
                c,
                "/F {} Tf {:.5} {:.5} {:.5} {:.5} {} {} Tm <{hex}> Tj",
                n(k.h),
                co * sx,
                s * sx,
                s,
                -co,
                n(x),
                n(y)
            );
        }
        c.push_str("ET\n");
        let form = shapes::form(
            &mut self.doc,
            b,
            c,
            dictionary! { "Font" => dictionary! { "F" => font } },
        );
        self.add_content(
            page,
            &[("OfPdfText".into(), form)],
            "/OfPdfText Do\n".into(),
        )
    }

    fn decorate(
        &mut self,
        page: ObjectId,
        decor: &Decor,
        index: usize,
        count: usize,
        rot: u8,
    ) -> Result<(), Error> {
        let b = self.page_box(page);
        let (m, w, h) = shapes::upright(b, rot);
        let (mut needs, mut c) = (Needs::default(), shapes::cm(m));
        let mut gs = Dictionary::new();
        if let Some(bg) = &decor.background {
            // Multiplying tints white paper even where the page paints its own white background.
            gs.set("GB", dictionary! { "BM" => "Multiply" });
            let _ = writeln!(
                c,
                "q /GB gs {}0 0 {} {} re f Q",
                rgb_ops(bg, false),
                n(w),
                n(h)
            );
        }
        if let Some(k) = decor
            .watermark
            .as_ref()
            .filter(|k| !k.text.trim().is_empty())
        {
            gs.set(
                "GW",
                dictionary! { "ca" => real(k.opacity.clamp(0.0, 1.0)) },
            );
            let (s, co) = k.angle.to_radians().sin_cos();
            let line = shape(&fill_tokens(&k.text, index, count, self.options), true);
            let _ = write!(
                c,
                "q /GW gs {}{}",
                shapes::cm([co, -s, s, co, w / 2.0, h / 2.0]),
                rgb_ops(&k.color, false)
            );
            self.fonts.draw(
                &mut self.doc,
                &mut needs,
                &mut c,
                &line,
                -line.width * k.size / 2.0,
                k.size * 0.35,
                k.size,
                true,
            );
            c.push_str("Q\n");
        }
        if !(decor.skip_first && index == 0) {
            c += &rgb_ops(&decor.color, false);
            let size = decor.size;
            for (band, y) in [
                (&decor.header, 24.0 + size * 0.35),
                (&decor.footer, h - 24.0 + size * 0.35),
            ] {
                for (k, t) in [&band.left, &band.center, &band.right]
                    .into_iter()
                    .enumerate()
                {
                    if t.is_empty() {
                        continue;
                    }
                    let line = shape(&fill_tokens(t, index, count, self.options), false);
                    let x = [
                        36.0,
                        (w - line.width * size) / 2.0,
                        w - 36.0 - line.width * size,
                    ][k];
                    self.fonts
                        .draw(&mut self.doc, &mut needs, &mut c, &line, x, y, size, true);
                }
            }
        }
        let form = shapes::form(
            &mut self.doc,
            b,
            c,
            dictionary! { "Font" => needs.dict(), "ExtGState" => gs },
        );
        self.add_content(
            page,
            &[("OfPdfDecor".into(), form)],
            "/Artifact <</Type /Pagination>> BDC /OfPdfDecor Do EMC\n".into(),
        )
    }

    /// Draws annotations of the chosen kinds into the page and removes them.
    fn flatten(&mut self, page: ObjectId, which: impl Fn(&str) -> bool) -> Result<(), Error> {
        self.flatten_if(page, |k, _| which(k))
    }
    fn flatten_some(&mut self, page: ObjectId, ids: &HashSet<ObjectId>) -> Result<(), Error> {
        self.flatten_if(page, |_, a| {
            a.as_reference().is_ok_and(|r| ids.contains(&r))
        })
    }
    fn flatten_if(
        &mut self,
        page: ObjectId,
        which: impl Fn(&str, &Object) -> bool,
    ) -> Result<(), Error> {
        let (mut keep, mut draw, mut ops) = (vec![], vec![], String::new());
        for a in annots(&self.doc, page) {
            let Ok(d) = deref(&self.doc, &a).as_dict() else {
                continue;
            };
            let kind = d.get(b"Subtype").map(name_of).unwrap_or_default();
            if !which(&kind, &a) || kind == "Link" {
                keep.push(a);
                continue;
            }
            let flags = d.get(b"F").ok().and_then(num).unwrap_or(0.0) as i64;
            if flags & (2 | 32) != 0 || kind == "Popup" {
                continue;
            }
            let look = d
                .get(b"AP")
                .ok()
                .and_then(|x| deref(&self.doc, x).as_dict().ok())
                .and_then(|x| x.get(b"N").ok())
                .and_then(|x| match deref(&self.doc, x) {
                    Object::Dictionary(states) => states
                        .get(d.get(b"AS").ok()?.as_name().ok()?)
                        .ok()?
                        .as_reference()
                        .ok(),
                    Object::Stream(_) => x.as_reference().ok(),
                    _ => None,
                });
            let (Some(id), Some(r)) = (look, rect_of(&self.doc, d.get(b"Rect").ok())) else {
                continue;
            };
            let Ok(Object::Stream(s)) = self.doc.get_object(id) else {
                continue;
            };
            let bb = rect_of(&self.doc, s.dict.get(b"BBox").ok()).unwrap_or([0.0, 0.0, 1.0, 1.0]);
            let m: Vec<f32> = array(&self.doc, s.dict.get(b"Matrix").ok())
                .iter()
                .filter_map(num)
                .collect();
            let m: [f32; 6] = m.try_into().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            // Fit the transformed box of the appearance onto the annotation's rectangle.
            let pts = [
                (bb[0], bb[1]),
                (bb[2], bb[1]),
                (bb[0], bb[3]),
                (bb[2], bb[3]),
            ]
            .map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]));
            let lo = pts
                .iter()
                .fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
            let hi = pts
                .iter()
                .fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
            if hi.0 - lo.0 <= 0.0 || hi.1 - lo.1 <= 0.0 {
                continue;
            }
            let (sx, sy) = ((r[2] - r[0]) / (hi.0 - lo.0), (r[3] - r[1]) / (hi.1 - lo.1));
            let name = format!("OfPdfFlat{}_{}", id.0, draw.len());
            let _ = writeln!(
                ops,
                "q {}/{name} Do Q",
                shapes::cm([sx, 0.0, 0.0, sy, r[0] - lo.0 * sx, r[1] - lo.1 * sy])
            );
            draw.push((name, id));
        }
        if !draw.is_empty() {
            for (_, id) in &draw {
                if let Ok(Object::Stream(s)) = self.doc.get_object_mut(*id) {
                    s.dict.set("Type", "XObject");
                    s.dict.set("Subtype", "Form");
                }
            }
            self.add_content(page, &draw, ops)?;
        }
        self.doc
            .get_dictionary_mut(page)?
            .set("Annots", Object::Array(keep));
        Ok(())
    }

    /// Removes pages and everything that points at them.
    fn drop_pages(&mut self, gone: &[ObjectId], kept: &HashSet<ObjectId>) -> Result<(), Error> {
        if gone.is_empty() {
            return Ok(());
        }
        let mut lost = HashSet::new();
        for p in gone {
            lost.extend(
                annots(&self.doc, *p)
                    .iter()
                    .filter_map(|a| a.as_reference().ok()),
            );
        }
        forms::prune(&mut self.doc, &lost)?;
        for p in kept {
            let list = annots(&self.doc, *p);
            let before = list.len();
            let keep: Vec<Object> = list
                .into_iter()
                .filter(|a| match deref(&self.doc, a).as_dict() {
                    Ok(d) if is_go_to(&self.doc, d) => go_to(&self.doc, d)
                        .and_then(|t| page_ref(&t))
                        .is_some_and(|t| kept.contains(&t)),
                    _ => true,
                })
                .collect();
            if keep.len() != before {
                self.doc
                    .get_dictionary_mut(*p)?
                    .set("Annots", Object::Array(keep));
            }
        }
        let open =
            self.doc
                .catalog()?
                .get(b"OpenAction")
                .ok()
                .and_then(|o| match deref(&self.doc, o) {
                    Object::Array(a) => page_ref(a),
                    Object::Dictionary(d) => {
                        target(&self.doc, d.get(b"D").ok()?, 0).and_then(|t| page_ref(&t))
                    }
                    _ => None,
                });
        if open.is_some_and(|p| !kept.contains(&p)) {
            self.doc.catalog_mut()?.remove(b"OpenAction");
        }
        for p in gone.iter().chain(&lost) {
            self.doc.objects.remove(p);
        }
        Ok(())
    }

    fn repair_outline(&mut self, kept: &HashSet<ObjectId>) -> Result<(), Error> {
        let Some(root) = self
            .doc
            .catalog()?
            .get(b"Outlines")
            .and_then(Object::as_reference)
            .ok()
        else {
            return Ok(());
        };
        fn level(
            doc: &mut Document,
            parent: ObjectId,
            kept: &HashSet<ObjectId>,
            seen: &mut HashSet<ObjectId>,
            depth: usize,
        ) -> Vec<ObjectId> {
            let mut out = vec![];
            let mut next = doc
                .get_dictionary(parent)
                .ok()
                .and_then(|d| d.get(b"First").ok()?.as_reference().ok());
            while let Some(id) = next.filter(|id| depth < 60 && seen.insert(*id)) {
                next = doc
                    .get_dictionary(id)
                    .ok()
                    .and_then(|d| d.get(b"Next").ok()?.as_reference().ok());
                let kids = level(doc, id, kept, seen, depth + 1);
                let Ok(d) = doc.get_dictionary(id) else {
                    continue;
                };
                let dead = is_go_to(doc, d)
                    && go_to(doc, d)
                        .and_then(|t| page_ref(&t))
                        .is_none_or(|p| !kept.contains(&p));
                if dead && kids.is_empty() {
                    continue;
                }
                if let Ok(d) = doc.get_dictionary_mut(id) {
                    if dead {
                        d.remove(b"Dest");
                        d.remove(b"A");
                    }
                }
                chain(doc, id, &kids);
                out.push(id);
            }
            out
        }
        let top = level(&mut self.doc, root, kept, &mut HashSet::new(), 0);
        if top.is_empty() {
            self.doc.catalog_mut()?.remove(b"Outlines");
        } else {
            chain(&mut self.doc, root, &top);
        }
        Ok(())
    }

    fn write_outline(
        &mut self,
        nodes: &[OutlineNode],
        pages: &HashMap<Uid, ObjectId>,
    ) -> Result<(), Error> {
        if nodes.is_empty() {
            self.doc.catalog_mut()?.remove(b"Outlines");
            return Ok(());
        }
        fn add(
            b: &mut Builder,
            nodes: &[OutlineNode],
            pages: &HashMap<Uid, ObjectId>,
            depth: usize,
        ) -> Vec<ObjectId> {
            nodes
                .iter()
                .map(|o| {
                    let mut d = dictionary! { "Title" => text_string(&o.title) };
                    if let Some(p) = o.page.and_then(|p| pages.get(&p)) {
                        let top = b.page_box(*p)[3];
                        d.set("Dest", vec![(*p).into(), "XYZ".into(), Object::Null, real(top), Object::Null]);
                    } else if let Some(u) = &o.uri {
                        d.set("A", dictionary! { "S" => "URI", "URI" => Object::string_literal(u.as_str()) });
                    }
                    let id = b.doc.add_object(d);
                    let kids = if depth < 60 { add(b, &o.children, pages, depth + 1) } else { vec![] };
                    chain(&mut b.doc, id, &kids);
                    id
                })
                .collect()
        }
        let root = self.doc.add_object(dictionary! { "Type" => "Outlines" });
        let top = add(self, nodes, pages, 0);
        chain(&mut self.doc, root, &top);
        self.doc.catalog_mut()?.set("Outlines", root);
        Ok(())
    }

    fn info(&mut self, state: &EditState) -> Result<(), Error> {
        let mut d = self
            .doc
            .trailer
            .get(b"Info")
            .ok()
            .and_then(|i| deref(&self.doc, i).as_dict().ok())
            .cloned()
            .unwrap_or_default();
        if let Some(meta) = &state.meta {
            for (k, v) in meta {
                if v.is_empty() {
                    d.remove(k.as_bytes());
                } else {
                    d.set(k.as_str(), text_string(v));
                }
            }
            // The XML copy of the same details would now contradict them.
            self.doc.catalog_mut()?.remove(b"Metadata");
        }
        if !self.options.now.is_empty() {
            d.set("ModDate", Object::string_literal(self.options.now.as_str()));
        }
        let id = self.doc.add_object(d);
        self.doc.trailer.set("Info", id);
        Ok(())
    }

    fn write(
        mut self,
        lock: Option<lopdf::EncryptionState>,
        size: usize,
    ) -> Result<Vec<u8>, Error> {
        self.doc.prune_objects();
        if let Some(s) = self.options.shrink {
            shrink::shrink(&mut self.doc, s);
            if self.doc.version.as_str() < "1.5" {
                self.doc.version = "1.5".into();
            }
        }
        let doc = &mut self.doc;
        // Encryption depends on the first ID, so it is never changed; the second one marks this version.
        let first = array(doc, doc.trailer.get(b"ID").ok()).into_iter().next();
        let mut h = [0u8; 16];
        for (i, b) in self
            .options
            .now
            .bytes()
            .chain((size as u64).to_le_bytes())
            .chain((doc.objects.len() as u64).to_le_bytes())
            .enumerate()
        {
            h[i % 16] = h[i % 16].wrapping_mul(31).wrapping_add(b ^ i as u8);
        }
        let second = Object::String(h.to_vec(), lopdf::StringFormat::Hexadecimal);
        let first = first
            .filter(|f| matches!(f, Object::String(..)))
            .unwrap_or_else(|| second.clone());
        doc.trailer.set("ID", vec![first, second]);
        match &self.options.protection {
            Protection::Remove => {}
            Protection::Keep => {
                if let Some(s) = &lock {
                    doc.encrypt(s)?;
                }
            }
            Protection::Set {
                user,
                owner,
                permissions,
                key,
            } => {
                use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
                let filter: std::sync::Arc<dyn CryptFilter> =
                    std::sync::Arc::new(Aes256CryptFilter);
                let s = lopdf::EncryptionState::try_from(lopdf::EncryptionVersion::V5 {
                    encrypt_metadata: true,
                    crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
                    file_encryption_key: key,
                    stream_filter: b"StdCF".to_vec(),
                    string_filter: b"StdCF".to_vec(),
                    owner_password: owner,
                    user_password: user,
                    permissions: lopdf::Permissions::from_bits_truncate(*permissions as u64),
                })?;
                if doc.version.as_str() < "1.7" {
                    doc.version = "1.7".into();
                }
                doc.encrypt(&s)?;
            }
        }
        let mut out = Vec::with_capacity(size + size / 8);
        let modern = self.options.shrink.is_some()
            || matches!(
                doc.reference_table.cross_reference_type,
                lopdf::xref::XrefType::CrossReferenceStream
            );
        if modern && !doc.is_encrypted() {
            doc.save_modern(&mut out)
        } else {
            doc.save_to(&mut out)
        }
        .map_err(|e| Error::Other(e.to_string()))?;
        Ok(out)
    }
}

fn array(doc: &Document, o: Option<&Object>) -> Vec<Object> {
    o.and_then(|o| deref(doc, o).as_array().ok())
        .cloned()
        .unwrap_or_default()
}
fn annots(doc: &Document, page: ObjectId) -> Vec<Object> {
    doc.get_dictionary(page)
        .map(|d| array(doc, d.get(b"Annots").ok()))
        .unwrap_or_default()
}
/// The page dictionary with everything it inherits from its parents.
fn inherited(doc: &Document, page: ObjectId) -> Dictionary {
    let mut d = doc.get_dictionary(page).cloned().unwrap_or_default();
    let mut up = d.get(b"Parent").and_then(Object::as_reference).ok();
    for _ in 0..60 {
        let Some(p) = up.and_then(|id| doc.get_dictionary(id).ok()) else {
            break;
        };
        for k in [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"] {
            if !d.has(k) {
                if let Ok(v) = p.get(k) {
                    d.set(k, v.clone());
                }
            }
        }
        up = p.get(b"Parent").and_then(Object::as_reference).ok();
    }
    d.set("Type", "Page");
    d
}
/// Links outline entries to their parent and neighbours.
fn chain(doc: &mut Document, parent: ObjectId, kids: &[ObjectId]) {
    for (i, k) in kids.iter().enumerate() {
        if let Ok(d) = doc.get_dictionary_mut(*k) {
            d.set("Parent", parent);
            d.remove(b"Prev");
            d.remove(b"Next");
            if i > 0 {
                d.set("Prev", kids[i - 1]);
            }
            if let Some(n) = kids.get(i + 1) {
                d.set("Next", *n);
            }
        }
    }
    if let Ok(d) = doc.get_dictionary_mut(parent) {
        for k in [&b"First"[..], b"Last", b"Count"] {
            d.remove(k);
        }
        if let (Some(a), Some(b)) = (kids.first(), kids.last()) {
            d.set("First", *a);
            d.set("Last", *b);
            d.set("Count", kids.len() as i64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_name_tree_that_points_at_itself_ends() {
        let mut d = Document::with_version("1.7");
        let (root, leaf) = (d.new_object_id(), d.new_object_id());
        d.objects.insert(leaf, dictionary! { "Limits" => vec![Object::string_literal("a"), Object::string_literal("c")], "Names" => vec![Object::string_literal("b"), 7.into()] }.into());
        d.objects.insert(
            root,
            dictionary! { "Kids" => vec![root.into(), root.into(), leaf.into()] }.into(),
        );
        assert_eq!(lookup(&d, &root.into(), b"b"), Some(7.into()));
        assert_eq!(lookup(&d, &root.into(), b"missing"), None);
    }
}
