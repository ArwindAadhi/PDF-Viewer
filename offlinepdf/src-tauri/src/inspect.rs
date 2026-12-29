//! Looking into documents: contents, signatures, repeated pages, comparison; and smaller copies.
use crate::library::not_open;
use crate::save::{export_with, need, verify, write_file, Progress, COPY};
use crate::{files, state::*};
use document_core::compare::{compare, words, Kind, PageIn, Row};
use document_core::edit::{EditState, PageRef, Uid};
use document_editor::Shrink;
use pdf_engine::{prio, Engine, RenderSpec};
use pdf_inspect::{Report, Signature};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tauri::{ipc::Channel, State};

/// Hostile files nest deeply, so they are read on a thread with a large stack; a crash there is only an error.
pub fn aside<T: Send>(f: impl FnOnce() -> Result<T, String> + Send) -> Res<T> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(s, f)
            .map_err(|e| e.to_string())?
            .join()
            .unwrap_or_else(|_| Err("This PDF has a structure that could not be processed.".into()))
    })
    .map_err(Into::into)
}

#[derive(Serialize)]
pub struct Inspection {
    report: Report,
    signatures: Vec<Signature>,
    #[serde(rename = "fastView")]
    fast_view: bool,
}
/// Describes the file as it was opened, without unsaved edits.
#[tauri::command(async)]
pub fn inspect_document(app: State<App>, doc: u32) -> Res<Inspection> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let s = d.source(0)?;
    let (bytes, _) = e.bytes(s.engine)?;
    let locked = e.info(s.engine)?.encrypted;
    aside(|| {
        let pdf = pdf_inspect::load(&bytes, s.password.as_deref())?;
        Ok(Inspection {
            signatures: pdf_inspect::signatures(&bytes, &pdf),
            fast_view: pdf_inspect::fast_view(&bytes),
            report: pdf_inspect::report(&pdf, locked),
        })
    })
}
/// The Windows dialog has asked before an existing file is chosen.
#[tauri::command(async)]
pub fn save_attachment(app: State<App>, doc: u32, index: usize, path: PathBuf) -> Res<()> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let s = d.source(0)?;
    need(&e, &s, COPY, "extracting attached files")?;
    let (bytes, _) = e.bytes(s.engine)?;
    let (_, data) = aside(|| {
        pdf_inspect::attachment(&pdf_inspect::load(&bytes, s.password.as_deref())?, index)
    })?;
    not_open(&app, &files::canonical(&path).unwrap_or(path.clone()))?;
    write_file(&path, &data, true)
}

/// A task over many pages that reports how far it is and can be stopped.
struct Task<'a> {
    app: &'a App,
    id: String,
    stop: Arc<AtomicBool>,
    on: Channel<Progress>,
    sent: Instant,
}
impl<'a> Task<'a> {
    fn new(app: &'a App, id: String, on: Channel<Progress>) -> Self {
        let stop: Arc<AtomicBool> = Arc::default();
        lock(&app.cancels).insert(id.clone(), stop.clone());
        Task {
            app,
            id,
            stop,
            on,
            sent: Instant::now(),
        }
    }
    fn at(&mut self, done: usize, total: usize) -> Res<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(AppError {
                code: "cancelled",
                message: "Stopped.".into(),
            });
        }
        if self.sent.elapsed().as_millis() > 120 {
            self.sent = Instant::now();
            let _ = self.on.send(Progress {
                done,
                total,
                name: String::new(),
            });
        }
        Ok(())
    }
}
impl Drop for Task<'_> {
    fn drop(&mut self) {
        lock(&self.app.cancels).remove(&self.id);
    }
}

/// The page as displayed, without unsaved annotations.
fn picture(
    d: &OpenDoc,
    e: &Engine,
    st: &EditState,
    p: &PageRef,
    width: u32,
    stop: &Arc<AtomicBool>,
) -> Res<Option<Vec<u8>>> {
    let Some(src) = p.src else { return Ok(None) };
    let g = d.geometry(e, p)?;
    let (mut w, mut h) = (g.bbox[2] - g.bbox[0], g.bbox[3] - g.bbox[1]);
    if g.rot % 2 == 1 {
        std::mem::swap(&mut w, &mut h);
    }
    let height = (width as f32 * h / w.max(1.0)).clamp(1.0, 4.0 * width as f32) as u32;
    let spec = RenderSpec {
        rotate: p.rot,
        crop: p.crop,
        hide_annots: OpenDoc::hidden(st, p.uid),
        ..RenderSpec::new(p.index, width, height)
    };
    Ok(Some(
        e.render(d.source(src)?.engine, spec, prio::BACKGROUND, stop.clone())?
            .to_rgb(),
    ))
}

/// Pages that look exactly the same and contain the same text and edits, first one first.
#[tauri::command(async)]
pub fn repeated_pages(
    app: State<App>,
    doc: u32,
    id: String,
    on: Channel<Progress>,
) -> Res<Vec<Vec<Uid>>> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let st = lock(&d.session).state().clone();
    let mut t = Task::new(&app, id, on);
    let mut same: HashMap<blake3::Hash, Vec<Uid>> = HashMap::new();
    let mut order = vec![];
    for (i, p) in st.pages.iter().enumerate() {
        t.at(i, st.pages.len())?;
        let mut h = blake3::Hasher::new();
        // Large enough that a single changed letter shows.
        match picture(&d, &e, &st, p, 900, &t.stop)? {
            Some(v) => h.update(&v),
            None => h.update(format!("blank {:?}", p.blank).as_bytes()),
        };
        if let Some(src) = p.src {
            h.update(
                d.text(&e, src, p.index, prio::BACKGROUND)?
                    .string()
                    .as_bytes(),
            );
        }
        for a in st.annots.iter().filter(|a| a.page == p.uid) {
            h.update(format!("{:?}{:?}{}", a.kind, a.rect, a.text).as_bytes());
        }
        let h = h.finalize();
        let v = same.entry(h).or_default();
        if v.is_empty() {
            order.push(h);
        }
        v.push(p.uid);
    }
    Ok(order
        .into_iter()
        .filter_map(|h| same.remove(&h))
        .filter(|v| v.len() > 1)
        .collect())
}

/// Draws every page once and returns those that fail, with the reason.
#[tauri::command(async)]
pub fn check_pages(
    app: State<App>,
    doc: u32,
    id: String,
    on: Channel<Progress>,
) -> Res<Vec<(u32, String)>> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let st = lock(&d.session).state().clone();
    let mut t = Task::new(&app, id, on);
    let mut bad = vec![];
    for (i, p) in st.pages.iter().enumerate() {
        t.at(i, st.pages.len())?;
        match picture(&d, &e, &st, p, 300, &t.stop) {
            Err(x) if matches!(x.code, "closed" | "cancelled") => return Err(x),
            Err(x) => bad.push((i as u32 + 1, x.message)),
            Ok(_) => {}
        }
    }
    Ok(bad)
}

#[derive(Serialize)]
pub struct Difference {
    #[serde(flatten)]
    row: Row,
    /// same words, but the pictures of the pages differ
    look: bool,
}
#[tauri::command(async)]
pub fn compare_documents(
    app: State<App>,
    a: u32,
    b: u32,
    id: String,
    on: Channel<Progress>,
) -> Res<Vec<Difference>> {
    let e = app.engine()?;
    let docs = [app.doc(a)?, app.doc(b)?];
    let st = docs.each_ref().map(|d| lock(&d.session).state().clone());
    let mut t = Task::new(&app, id, on);
    let total = 2 * (st[0].pages.len() + st[1].pages.len());
    let mut done = 0;
    let mut pages: [Vec<PageIn>; 2] = [vec![], vec![]];
    for k in 0..2 {
        for p in &st[k].pages {
            t.at(done, total)?;
            done += 1;
            let words = match p.src {
                Some(src) => words(&docs[k].text(&e, src, p.index, prio::BACKGROUND)?.chars),
                None => vec![],
            };
            // Pages without text are recognised by their looks.
            let key = if words.is_empty() {
                format!(
                    "\0{}",
                    picture(&docs[k], &e, &st[k], p, 200, &t.stop)?
                        .map_or("blank".into(), |v| blake3::hash(&v).to_string())
                )
            } else {
                words
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            pages[k].push(PageIn { words, key });
        }
    }
    let rows = compare(&pages[0], &pages[1]);
    let (n, half) = (rows.len().max(1), done);
    rows.into_iter()
        .enumerate()
        .map(|(i, row)| {
            t.at(half + (total - half) * i / n, total)?;
            let mut look = false;
            if let (Kind::Same, Some(x), Some(y)) = (row.kind, row.a, row.b) {
                let p = picture(&docs[0], &e, &st[0], &st[0].pages[x], 500, &t.stop)?;
                let q = picture(&docs[1], &e, &st[1], &st[1].pages[y], 500, &t.stop)?;
                look = match (p, q) {
                    (Some(p), Some(q)) => p.len() != q.len() || differ(&p, &q),
                    (None, None) => false,
                    (Some(v), None) | (None, Some(v)) => v.iter().any(|c| *c < 250),
                };
            }
            Ok(Difference { row, look })
        })
        .collect()
}
/// Small differences at the edges of letters come from the program that made the file and do not count.
fn differ(p: &[u8], q: &[u8]) -> bool {
    let far = p
        .as_chunks::<3>()
        .0
        .iter()
        .zip(q.as_chunks::<3>().0)
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 60))
        .count();
    far > (p.len() / 3 / 10_000).max(8)
}

#[derive(Serialize)]
pub struct Smaller {
    path: String,
    before: u64,
    after: u64,
    /// false if the copy would not have been smaller; then nothing was written
    written: bool,
}
/// Writes a smaller copy with the unsaved edits. The open document stays as it is.
#[tauri::command(async)]
pub fn smaller_copy(
    app: State<App>,
    doc: u32,
    path: PathBuf,
    dpi: Option<f32>,
    quality: u8,
    date: String,
) -> Res<Smaller> {
    let d = app.doc(doc)?;
    let known = files::canonical(&path).unwrap_or(path.clone());
    not_open(&app, &known)?;
    let before = files::facts(&d.path)?.size as u64;
    let shrink = Some(Shrink {
        dpi: dpi.map(|d| d.clamp(50.0, 600.0)),
        quality,
    });
    let bytes = export_with(&app, &d, None, &date, shrink, true)?;
    let mut r = Smaller {
        path: path.to_string_lossy().into_owned(),
        before,
        after: bytes.len() as u64,
        written: (bytes.len() as u64) < before - before / 100,
    };
    if r.written {
        write_file(&path, &bytes, true)?;
        r.path = crate::save::register(&app, &path)?;
    }
    Ok(r)
}

/// A folder of its own for one task, removed when the task ends in any way.
struct Folder(PathBuf);
impl Folder {
    fn new(app: &App) -> Res<Self> {
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).map_err(|e| e.to_string())?;
        // The start of the app clears "convert", should it ever crash in between.
        let f = app
            .data
            .join(format!("convert/job-w{:016x}", u64::from_le_bytes(r)));
        std::fs::create_dir_all(&f).map_err(|e| e.to_string())?;
        Ok(Folder(f))
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// Writes a copy, with the unsaved edits, that browsers can show while it is still loading.
#[tauri::command(async)]
pub fn fast_copy(
    app: State<App>,
    doc: u32,
    path: PathBuf,
    date: String,
    drop_signatures: bool,
) -> Res<String> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    not_open(&app, &files::canonical(&path).unwrap_or(path.clone()))?;
    let bytes = export_with(&app, &d, None, &date, None, drop_signatures)?;
    let password = d.source(0)?.password.clone();
    let tmp = Folder::new(&app)?;
    let out = conversion_core::linear::linearize(
        &app.qpdf,
        &bytes,
        password.as_deref(),
        &tmp.0,
        &AtomicBool::new(false),
    )
    .map_err(|e| e.to_string())?;
    let pages = lock(&d.session).state().pages.len();
    verify(&e, &out, password.as_deref(), pages)?;
    write_file(&path, &out, true)?;
    crate::save::register(&app, &path)
}
