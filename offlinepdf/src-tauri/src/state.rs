//! Shared application state and open documents.
use crate::cache::{DiskCache, MemCache};
use crate::files;
use document_core::edit::{EditState, PageRef, Session, TextEdit, Uid};
use document_storage::Store;
use pdf_engine::{prio, DocId, Engine, PageGeom, PageText};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

pub type Res<T> = Result<T, AppError>;

/// `code` lets the interface react (for example, ask for a password).
#[derive(Debug, Serialize, Clone)]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
}
impl From<String> for AppError {
    fn from(message: String) -> Self {
        AppError {
            code: "error",
            message,
        }
    }
}
impl From<&str> for AppError {
    fn from(m: &str) -> Self {
        m.to_string().into()
    }
}
impl From<pdf_engine::PdfError> for AppError {
    fn from(e: pdf_engine::PdfError) -> Self {
        use pdf_engine::PdfError::*;
        AppError {
            code: match e {
                PasswordRequired => "password",
                Cancelled => "cancelled",
                Closed => "closed",
                _ => "error",
            },
            message: e.to_string(),
        }
    }
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One PDF file that pages come from. Index 0 is the opened document.
pub struct Source {
    pub path: PathBuf,
    pub stamp: String,
    pub engine: DocId,
    pub password: Option<String>,
    pub count: u32,
    /// displayed size per page; filled in fully by `load_sizes`
    pub sizes: Mutex<Vec<[f32; 2]>>,
    pub geoms: Mutex<HashMap<u32, PageGeom>>,
}

pub struct OpenDoc {
    pub id: u32,
    pub db: i64,
    pub path: PathBuf,
    pub encrypted: bool,
    pub sources: Mutex<Vec<Arc<Source>>>,
    pub session: Mutex<Session>,
    pub rev: AtomicU32,
    /// grows with every save, so pictures of the earlier file are not reused
    pub gen: u32,
    text: Mutex<TextCache>,
    /// text that is being typed and is not an editing step yet
    pub draft: Mutex<Option<TextEdit>>,
    pages: Mutex<Edited>,
}
/// Pages whose own text is changed are shown from a small document of their own.
#[derive(Default)]
struct Edited {
    /// the file that pages were taken from last
    whole: Option<(u32, Arc<document_editor::Document>)>,
    plain: Vec<((u32, u32), Arc<Plain>)>,
    drawn: Vec<(String, Arc<Drawn>)>,
}
pub struct Plain {
    pub draft: document_editor::retext::Draft,
    pub found: document_editor::retext::PageBlocks,
}
pub struct Drawn {
    engine: Engine,
    id: DocId,
    pub changed: Vec<document_editor::retext::Changed>,
}
impl Drop for Drawn {
    fn drop(&mut self) {
        self.engine.close(self.id);
    }
}
/// Where the picture and the text of a page come from. The document stays open as long as this exists.
pub struct Shown {
    pub engine: DocId,
    pub index: u32,
    pub changed: Option<Arc<Drawn>>,
}
struct Repair<'a>(&'a Engine, DocId);
impl document_editor::Host for Repair<'_> {
    fn repaired(&self, _: usize) -> Result<Vec<u8>, String> {
        self.0.normalized(self.1, true).map_err(|e| e.to_string())
    }
    fn image(&self, _: &str) -> Result<Vec<u8>, String> {
        Err("There are no pictures here.".into())
    }
}
#[derive(Default)]
struct TextCache {
    pages: HashMap<(u32, u32, String), (u64, Arc<PageText>)>,
    tick: u64,
}
const TEXT_PAGES: usize = 400;

#[derive(Serialize, Clone)]
pub struct PageView {
    pub uid: Uid,
    pub w: f32,
    pub h: f32,
    /// changes whenever the rendered picture would change
    pub key: String,
    pub blank: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocState {
    pub id: u32,
    pub rev: u32,
    pub dirty: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub pages: Vec<PageView>,
    pub annots: Vec<document_core::edit::Annot>,
    pub removed: Vec<(Uid, String)>,
    pub form: std::collections::BTreeMap<String, String>,
    pub decor: Option<document_core::edit::Decor>,
    pub meta: Option<std::collections::BTreeMap<String, String>>,
    pub outline: Option<Vec<document_core::edit::OutlineNode>>,
}

#[derive(Serialize, Deserialize)]
pub struct Recovery {
    pub sources: Vec<String>,
    pub state: EditState,
}

impl OpenDoc {
    pub fn new(id: u32, db: i64, path: PathBuf, encrypted: bool, main: Arc<Source>) -> Self {
        let n = main.count;
        OpenDoc {
            id,
            db,
            path,
            encrypted,
            sources: Mutex::new(vec![main]),
            session: Mutex::new(Session::new(n)),
            rev: AtomicU32::new(1),
            gen: 0,
            text: Mutex::default(),
            draft: Mutex::default(),
            pages: Mutex::default(),
        }
    }
    /// The same document after saving: pages keep their ids, history starts over.
    pub fn saved(
        &self,
        db: i64,
        path: PathBuf,
        encrypted: bool,
        main: Arc<Source>,
        uids: &[Uid],
    ) -> Self {
        let mut d = OpenDoc::new(self.id, db, path, encrypted, main);
        d.gen = self.gen + 1;
        d.rev = AtomicU32::new(self.rev.load(Ordering::Relaxed) + 1);
        d.session = Mutex::new(Session::reopened(uids, lock(&self.session).next_uid()));
        d
    }
    pub fn source(&self, i: u32) -> Res<Arc<Source>> {
        lock(&self.sources)
            .get(i as usize)
            .cloned()
            .ok_or_else(|| "A source file is no longer open.".into())
    }
    pub fn page(&self, uid: Uid) -> Res<PageRef> {
        lock(&self.session)
            .state()
            .pages
            .iter()
            .find(|p| p.uid == uid)
            .cloned()
            .ok_or_else(|| "That page is no longer in the document.".into())
    }
    /// Annotations of the source page that must not be drawn: removed, or replaced by an edited copy.
    pub fn hidden(state: &EditState, uid: Uid) -> Vec<String> {
        let mut v: Vec<String> = state
            .removed
            .iter()
            .filter(|r| r.0 == uid)
            .map(|r| r.1.clone())
            .collect();
        v.extend(
            state
                .annots
                .iter()
                .filter(|a| a.page == uid)
                .map(|a| a.id.clone()),
        );
        v
    }
    pub fn page_key(state: &EditState, p: &PageRef) -> String {
        let crop = p
            .crop
            .map(|c| format!("{:.1}_{:.1}_{:.1}_{:.1}", c[0], c[1], c[2], c[3]))
            .unwrap_or_default();
        let gone: Vec<_> = state
            .removed
            .iter()
            .filter(|r| r.0 == p.uid)
            .map(|r| r.1.as_str())
            .collect();
        let gone = if gone.is_empty() {
            String::new()
        } else {
            blake3::hash(gone.join("|").as_bytes()).to_hex()[..10].to_string()
        };
        format!(
            "{}.{}.{}.{crop}.{gone}.{}",
            p.src.map_or("b".into(), |s| s.to_string()),
            p.index,
            p.rot,
            Self::text_key(state, p.uid)
        )
    }
    /// Stands for the changes in the page's own text; empty without any.
    pub fn text_key(state: &EditState, uid: Uid) -> String {
        let mut h = blake3::Hasher::new();
        let mut any = false;
        for t in state.texts.iter().filter(|t| t.page == uid) {
            any = true;
            h.update(&t.block.to_le_bytes());
            h.update(&(t.text.len() as u64).to_le_bytes());
            h.update(t.text.as_bytes());
        }
        if any {
            h.finalize().to_hex()[..20].to_string()
        } else {
            String::new()
        }
    }
    /// The edits as the user sees them now, including text that is still being typed.
    pub fn now(&self) -> Arc<EditState> {
        let s = lock(&self.session).state().clone();
        self.with_draft(s)
    }
    fn with_draft(&self, s: Arc<EditState>) -> Arc<EditState> {
        let Some(t) = lock(&self.draft).clone() else {
            return s;
        };
        let mut s = (*s).clone();
        s.texts.retain(|x| (x.page, x.block) != (t.page, t.block));
        if t.text != t.was {
            s.texts.push(t);
            s.texts.sort_by_key(|t| (t.page, t.block));
        }
        Arc::new(s)
    }
    /// The page without changes, with the pieces of text that can be changed.
    pub fn plain(&self, e: &Engine, src: u32, index: u32) -> Res<Arc<Plain>> {
        let mut g = lock(&self.pages);
        if let Some(i) = g.plain.iter().position(|x| x.0 == (src, index)) {
            let x = g.plain.remove(i);
            g.plain.push(x);
            return Ok(g.plain.last().unwrap().1.clone());
        }
        let whole = match &g.whole {
            Some((s, d)) if *s == src => d.clone(),
            _ => {
                let s = self.source(src)?;
                let file = document_editor::SourceFile {
                    bytes: e.bytes(s.engine)?.0,
                    password: s.password.clone(),
                    count: s.count,
                };
                let d = Arc::new(document_editor::load(0, &file, &Repair(e, s.engine))?);
                g.whole = Some((src, d.clone()));
                d
            }
        };
        let p = Arc::new(document_editor::deep(|| {
            let draft = document_editor::retext::Draft::new(&whole, index)?;
            Ok(Plain {
                found: draft.blocks()?,
                draft,
            })
        })?);
        if g.plain.len() >= 8 {
            g.plain.remove(0);
        }
        g.plain.push(((src, index), p.clone()));
        Ok(p)
    }
    /// Frees what only editing text needs.
    pub fn text_done(&self) {
        lock(&self.pages).whole = None;
    }
    pub fn shown(&self, e: &Engine, st: &EditState, p: &PageRef) -> Res<Shown> {
        let src = p.src.ok_or("This page is empty.")?;
        let key = Self::text_key(st, p.uid);
        if key.is_empty() {
            return Ok(Shown {
                engine: self.source(src)?.engine,
                index: p.index,
                changed: None,
            });
        }
        let key = format!("{src}.{}.{key}", p.index);
        let give = |d: &Arc<Drawn>| Shown {
            engine: d.id,
            index: 0,
            changed: Some(d.clone()),
        };
        let find = |g: &mut Edited| {
            let i = g.drawn.iter().position(|x| x.0 == key)?;
            let x = g.drawn.remove(i);
            g.drawn.push(x);
            Some(give(&g.drawn.last().unwrap().1))
        };
        if let Some(s) = find(&mut lock(&self.pages)) {
            return Ok(s);
        }
        let plain = self.plain(e, src, p.index)?;
        let edits: Vec<_> = st.texts.iter().filter(|t| t.page == p.uid).collect();
        let (bytes, changed) = document_editor::deep(|| plain.draft.with(&edits))?;
        let d = Arc::new(Drawn {
            engine: e.clone(),
            id: e.open_bytes(bytes, None)?.0,
            changed,
        });
        let mut g = lock(&self.pages);
        if let Some(s) = find(&mut g) {
            return Ok(s);
        }
        if g.drawn.len() >= 12 {
            g.drawn.remove(0);
        }
        g.drawn.push((key, d.clone()));
        Ok(give(&d))
    }
    pub fn geometry(&self, e: &Engine, p: &PageRef) -> Res<PageGeom> {
        let g = match p.src {
            None => {
                let b = p.blank.unwrap_or([595.0, 842.0]);
                PageGeom {
                    bbox: [0.0, 0.0, b[0], b[1]],
                    rot: 0,
                }
            }
            Some(s) => self.source_geometry(e, s, p.index)?,
        };
        Ok(PageGeom {
            bbox: p.crop.unwrap_or(g.bbox),
            rot: (g.rot + p.rot) & 3,
        })
    }
    pub fn source_geometry(&self, e: &Engine, src: u32, index: u32) -> Res<PageGeom> {
        let s = self.source(src)?;
        if let Some(g) = lock(&s.geoms).get(&index) {
            return Ok(*g);
        }
        let g = e.geometry(s.engine, index, prio::VISIBLE)?;
        lock(&s.geoms).insert(index, g);
        Ok(g)
    }
    pub fn views(&self, state: &EditState) -> Vec<PageView> {
        let sources = lock(&self.sources).clone();
        let sizes: Vec<_> = sources.iter().map(|s| lock(&s.sizes).clone()).collect();
        state
            .pages
            .iter()
            .map(|p| {
                let [mut w, mut h] = match (p.crop, p.src) {
                    (Some(c), src) => {
                        let own = src
                            .and_then(|s| lock(&sources[s as usize].geoms).get(&p.index).copied())
                            .map_or(0, |g| g.rot);
                        let d = [c[2] - c[0], c[3] - c[1]];
                        if own % 2 == 1 {
                            [d[1], d[0]]
                        } else {
                            d
                        }
                    }
                    (_, None) => p.blank.unwrap_or([595.0, 842.0]),
                    (_, Some(s)) => sizes[s as usize]
                        .get(p.index as usize)
                        .copied()
                        .unwrap_or([595.0, 842.0]),
                };
                if p.rot % 2 == 1 {
                    std::mem::swap(&mut w, &mut h);
                }
                PageView {
                    uid: p.uid,
                    w,
                    h,
                    key: format!("{}.{}", Self::page_key(state, p), self.gen),
                    blank: p.src.is_none(),
                }
            })
            .collect()
    }
    pub fn state(&self) -> DocState {
        let s = lock(&self.session);
        let st = &*self.with_draft(s.state().clone());
        let typed = st.texts != s.state().texts;
        DocState {
            id: self.id,
            rev: self.rev.load(Ordering::Relaxed),
            dirty: s.dirty() || typed,
            can_undo: s.can_undo(),
            can_redo: s.can_redo(),
            pages: self.views(st),
            annots: st.annots.clone(),
            removed: st.removed.iter().cloned().collect(),
            form: st.form.clone(),
            decor: st.decor.clone(),
            meta: st.meta.clone(),
            outline: st.outline.clone(),
        }
    }
    pub fn text(&self, e: &Engine, st: &EditState, p: &PageRef, prio: u8) -> Res<Arc<PageText>> {
        let key = (
            p.src.ok_or("This page is empty.")?,
            p.index,
            Self::text_key(st, p.uid),
        );
        {
            let mut t = lock(&self.text);
            t.tick += 1;
            let now = t.tick;
            if let Some(x) = t.pages.get_mut(&key) {
                x.0 = now;
                return Ok(x.1.clone());
            }
        }
        let s = self.shown(e, st, p)?;
        let v = Arc::new(e.text(s.engine, s.index, prio)?);
        let mut t = lock(&self.text);
        if t.pages.len() >= TEXT_PAGES {
            if let Some(k) = t.pages.iter().min_by_key(|x| x.1 .0).map(|x| x.0.clone()) {
                t.pages.remove(&k);
            }
        }
        let now = t.tick;
        t.pages.insert(key, (now, v.clone()));
        Ok(v)
    }
}

pub struct App {
    pub engine: OnceLock<Result<Engine, String>>,
    pub engine_ready: (Mutex<bool>, std::sync::Condvar),
    pub store: Store,
    pub data: PathBuf,
    /// arranges files for fast web view
    pub qpdf: PathBuf,
    pub docs: Mutex<HashMap<u32, Arc<OpenDoc>>>,
    pub mem: MemCache,
    pub previews: Arc<DiskCache>,
    pub thumbs: DiskCache,
    pub cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub next: AtomicU32,
    pub started: std::time::Instant,
    /// files from the command line or a second launch, until the interface collects them
    pub pending: Mutex<Vec<String>>,
    pub renders: AtomicU64,
    /// the file the app was started with, opened before the interface asks for it
    pub early: Mutex<Option<(PathBuf, Arc<Source>)>>,
    pub early_pic: Mutex<Option<(DocId, u32, pdf_engine::Bitmap)>>,
    /// width of the last first picture of a page, a good guess for the next start
    pub last_width: AtomicU32,
}

impl App {
    pub fn engine(&self) -> Res<Engine> {
        let mut g = lock(&self.engine_ready.0);
        while !*g {
            g = self
                .engine_ready
                .1
                .wait(g)
                .unwrap_or_else(|e| e.into_inner());
        }
        drop(g);
        self.engine.get().unwrap().clone().map_err(Into::into)
    }
    pub fn start_engine(&self, dll: &Path) {
        let engine = Engine::start(dll).map_err(|e| e.to_string());
        if let Err(e) = &engine {
            eprintln!("The PDF engine did not start: {e}");
        }
        let _ = self.engine.set(engine);
        *lock(&self.engine_ready.0) = true;
        self.engine_ready.1.notify_all();
    }
    pub fn doc(&self, id: u32) -> Res<Arc<OpenDoc>> {
        lock(&self.docs).get(&id).cloned().ok_or(AppError {
            code: "closed",
            message: "That document is no longer open.".into(),
        })
    }
    /// While the window is still loading, opens the file the app was started with and draws the page it will show.
    pub fn open_early(&self) {
        let Some(path) = lock(&self.pending).first().map(PathBuf::from) else {
            return;
        };
        let Ok(path) = files::canonical(&path) else {
            return;
        };
        let mut early = lock(&self.early);
        let Ok(source) = self.open_source(&path, None) else {
            return;
        };
        let page = self
            .store
            .by_path(&path.to_string_lossy())
            .ok()
            .flatten()
            .map_or(0, |r| {
                (r.page.max(0) as u32).min(source.count.saturating_sub(1))
            });
        let [w, h] = lock(&source.sizes)[page as usize];
        let engine = source.engine;
        // The picture is locked before the document becomes available, so a request for it waits instead of drawing again.
        let mut pic = lock(&self.early_pic);
        *early = Some((path, source));
        drop(early);
        let width = self
            .store
            .setting("lastWidth")
            .and_then(|v| v.as_u64())
            .unwrap_or(980)
            .clamp(200, 4000) as f32;
        let height = (width * h / w).clamp(1.0, 6000.0);
        let spec = pdf_engine::RenderSpec {
            budget: Some(std::time::Duration::from_millis(150)),
            ..pdf_engine::RenderSpec::new(page, width.round() as u32, height.round() as u32)
        };
        if let Ok(e) = self.engine() {
            if let Ok(b) = e.render(engine, spec, prio::PREVIEW, Arc::default()) {
                *pic = Some((engine, page, b));
            }
        }
    }
    /// Opens a PDF as a page source. Sizes beyond the first pages are estimated until `load_sizes`.
    pub fn open_source(&self, path: &Path, password: Option<&str>) -> Res<Arc<Source>> {
        let e = self.engine()?;
        let stamp = files::facts(path)?.stamp();
        let (engine, count) = e.open_file(path, password).map_err(|x| match x {
            pdf_engine::PdfError::Io(_) => AppError::from(
                std::fs::File::open(path)
                    .err()
                    .map_or(x.to_string(), |io| files::describe(path, &io)),
            ),
            x => x.into(),
        })?;
        let mut sizes = e.sizes(engine, 0, count.min(200), prio::PREVIEW)?;
        sizes.resize(count as usize, sizes[0]);
        Ok(Arc::new(Source {
            path: path.into(),
            stamp,
            engine,
            password: password.map(String::from),
            count,
            sizes: Mutex::new(sizes),
            geoms: Mutex::default(),
        }))
    }
    pub fn load_sizes(&self, s: &Source) -> Res<()> {
        let e = self.engine()?;
        for from in (200..s.count).step_by(500) {
            let part = e.sizes(s.engine, from, from + 500, prio::NEARBY)?;
            lock(&s.sizes)[from as usize..from as usize + part.len()].copy_from_slice(&part);
        }
        Ok(())
    }
}
