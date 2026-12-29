//! Conversion queue: a few jobs at a time in the background, each with its own temporary folder.
use crate::library::free_name;
use crate::save::write_file;
use crate::{files, state::*, webprint};
use conversion_core::{office, targets, Error, Host, Job, Paper, Settings, Target};
use document_core::kind::{detect, Kind};
use document_storage::Conversion;
use pdf_engine::Engine;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

/// Two keep the computer usable; the PDF engine takes one page at a time anyway.
const WORKERS: usize = 2;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    id: u32,
    name: String,
    sources: Vec<String>,
    kind: Kind,
    target: String,
    /// waiting, running, done, failed or cancelled
    status: &'static str,
    /// "password" when one is needed
    code: Option<&'static str>,
    message: Option<String>,
    done: usize,
    total: usize,
    outputs: Vec<String>,
    ms: u64,
}
#[derive(Clone)]
struct Work {
    paths: Vec<(PathBuf, Kind)>,
    to: String,
    folder: Option<PathBuf>,
    settings: Settings,
    password: Option<String>,
}
struct Item {
    row: Row,
    work: Work,
    stop: Arc<AtomicBool>,
}
#[derive(Default)]
pub struct Queue {
    jobs: Mutex<(u32, Vec<Item>)>,
    wake: Condvar,
    /// held while a free file name is chosen and taken
    naming: Mutex<()>,
    started: Once,
}
impl Queue {
    pub fn stop_all(&self) {
        lock(&self.jobs)
            .1
            .iter()
            .for_each(|i| i.stop.store(true, Ordering::Relaxed));
    }
    fn change(&self, h: &AppHandle, id: u32, f: impl FnOnce(&mut Row)) {
        let row = {
            let mut g = lock(&self.jobs);
            let Some(i) = g.1.iter_mut().find(|i| i.row.id == id) else {
                return;
            };
            f(&mut i.row);
            i.row.clone()
        };
        let _ = h.emit_to("main", "conversion", row);
    }
}

fn office_exe(app: &App) -> Option<PathBuf> {
    let ui = app.store.setting("ui").unwrap_or_default();
    let own = ui
        .get("officeFolder")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    office::find(own.as_deref())
}

fn tesseract_exe(app: &App) -> Option<PathBuf> {
    let ui = app.store.setting("ui").unwrap_or_default();
    let own = ui
        .get("tesseractFolder")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    ocr_core::find_tesseract(own.as_deref())
}

struct Run<'a> {
    h: &'a AppHandle,
    app: &'a App,
    q: &'a Queue,
    id: u32,
    worker: usize,
    work: &'a Work,
    tmp: PathBuf,
    total: AtomicUsize,
    folder: Mutex<Option<PathBuf>>,
    outputs: Mutex<Vec<PathBuf>>,
}
fn clean(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .take(100)
        .collect();
    t.trim().trim_end_matches('.').to_string()
}
impl Host for Run<'_> {
    fn engine(&self) -> conversion_core::Result<Engine> {
        self.app.engine().map_err(|e| Error::Other(e.message))
    }
    fn print(
        &self,
        html: &str,
        paper: Paper,
        stop: &AtomicBool,
    ) -> conversion_core::Result<Vec<u8>> {
        webprint::print(self.h, &self.app.data, &self.tmp, html, paper, stop)
    }
    fn office(&self) -> Option<PathBuf> {
        office_exe(self.app)
    }
    fn office_profile(&self) -> PathBuf {
        self.app
            .data
            .join(format!("convert/office-{}", self.worker))
    }
    fn tesseract(&self) -> Option<PathBuf> {
        tesseract_exe(self.app)
    }
    fn now(&self) -> String {
        crate::save::pdf_now()
    }
    fn temp(&self) -> PathBuf {
        self.tmp.clone()
    }
    fn emit(&self, part: &str, ext: &str, b: &[u8]) -> conversion_core::Result<()> {
        let io = |e: AppError| Error::Other(e.message);
        let src = &self.work.paths[0].0;
        let mut dir = self
            .work
            .folder
            .clone()
            .or(src.parent().map(Path::to_path_buf))
            .ok_or("There is no folder for the result.")?;
        let mut stem = src
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if self.work.paths.len() > 1 {
            stem = format!("{stem} and {} more", self.work.paths.len() - 1);
        }
        let _one = lock(&self.q.naming);
        if self.total.load(Ordering::Relaxed) > 1 && part.starts_with("page ") {
            // Many pictures go into a folder of their own.
            let mut f = lock(&self.folder);
            if f.is_none() {
                let new = free_name(&dir.join(format!(
                    "{} {}",
                    clean(&stem).replace('.', "_"),
                    ext.to_uppercase()
                )));
                std::fs::create_dir(&new).map_err(|e| {
                    Error::Other(format!(
                        "The folder {} could not be made: {e}",
                        new.display()
                    ))
                })?;
                *f = Some(new);
            }
            dir = f.clone().unwrap();
        }
        let part = clean(part);
        let name = if part.is_empty() {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} - {part}.{ext}")
        };
        let to = free_name(&dir.join(name));
        write_file(&to, b, false).map_err(io)?;
        lock(&self.outputs).push(to);
        Ok(())
    }
    fn progress(&self, done: usize, total: usize) {
        self.total.store(total, Ordering::Relaxed);
        self.q
            .change(self.h, self.id, |r| (r.done, r.total) = (done, total));
    }
}

fn worker(h: AppHandle, n: usize) {
    let (app, q) = (h.state::<App>(), h.state::<Queue>());
    loop {
        let (id, work, stop) = {
            let mut g = lock(&q.jobs);
            loop {
                if let Some(i) = g.1.iter_mut().find(|i| i.row.status == "waiting") {
                    i.row.status = "running";
                    break (i.row.id, i.work.clone(), i.stop.clone());
                }
                g = q.wake.wait(g).unwrap_or_else(|e| e.into_inner());
            }
        };
        q.change(&h, id, |_| {});
        let (t, begun) = (
            Instant::now(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as i64),
        );
        let run = Run {
            h: &h,
            app: &app,
            q: &q,
            id,
            worker: n,
            work: &work,
            tmp: app.data.join(format!("convert/job-{id}")),
            total: 0.into(),
            folder: Default::default(),
            outputs: Default::default(),
        };
        let r = std::fs::create_dir_all(&run.tmp)
            .map_err(|e| Error::Other(format!("No temporary folder: {e}")))
            .and_then(|()| {
                // A damaged file must not take the app down with it.
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if work.paths.len() > 1 {
                        return conversion_core::pictures_to_pdf(
                            &work.paths,
                            &work.settings,
                            &run,
                            &stop,
                        );
                    }
                    let (path, kind) = &work.paths[0];
                    conversion_core::convert(
                        &Job {
                            path,
                            kind: *kind,
                            to: &work.to,
                            password: work.password.as_deref(),
                            settings: &work.settings,
                            stop: &stop,
                        },
                        &run,
                    )
                }))
                .unwrap_or_else(|_| {
                    Err("The file could not be converted. It may be damaged.".into())
                })
            });
        let _ = std::fs::remove_dir_all(&run.tmp);
        let mut outputs = std::mem::take(&mut *lock(&run.outputs));
        if r.is_err() {
            // Half a result helps nobody. These files were all made by this job.
            outputs
                .drain(..)
                .for_each(|p| drop(std::fs::remove_file(p)));
            if let Some(f) = lock(&run.folder).take() {
                let _ = std::fs::remove_dir(f);
            }
        }
        let (status, code, message) = match r {
            Ok(()) => ("done", None, None),
            Err(Error::Cancelled) => ("cancelled", None, None),
            Err(e @ Error::Password) => ("failed", Some("password"), Some(e.to_string())),
            Err(e) => ("failed", None, Some(e.to_string())),
        };
        let outputs: Vec<String> = outputs
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let ms = t.elapsed().as_millis() as u64;
        let _ = app.store.add_conversion(&Conversion {
            id: 0,
            source: work.paths[0].0.to_string_lossy().into_owned(),
            target: work.to.clone(),
            outputs: outputs.clone(),
            status: status.into(),
            message: message.clone(),
            started: begun,
            ms: ms as i64,
        });
        q.change(&h, id, |r| {
            (r.status, r.code, r.message, r.outputs, r.ms) = (status, code, message, outputs, ms);
        });
    }
}

#[derive(Serialize)]
pub struct Format {
    kind: Kind,
    category: &'static str,
    targets: Vec<Target>,
}
#[derive(Serialize)]
pub struct Info {
    languages: Vec<ocr_core::Language>,
    tesseract: Option<String>,
    office: Option<String>,
    formats: Vec<Format>,
}
#[tauri::command(async)]
pub fn convert_info(app: State<App>) -> Info {
    let office = office_exe(&app);
    use Kind::*;
    let formats = [
        Pdf, Docx, Doc, Odt, Rtf, Xlsx, Xls, Ods, Csv, Pptx, Ppt, Odp, Txt, Md, Html, Epub, Jpg,
        Png, Webp, Tiff, Bmp, Gif, Svg,
    ]
    .map(|kind| Format {
        kind,
        category: kind.category(),
        targets: targets(kind, office.is_some()),
    })
    .into();
    let tess = tesseract_exe(&app);
    Info {
        languages: ocr_core::languages(tess.as_deref()),
        tesseract: tess.map(|p| p.to_string_lossy().into_owned()),
        office: office.map(|p| p.to_string_lossy().into_owned()),
        formats,
    }
}

#[derive(Serialize)]
pub struct Probed {
    path: String,
    name: String,
    size: u64,
    kind: Kind,
    pages: Option<u32>,
    locked: bool,
    error: Option<String>,
}
fn kind_of(p: &Path) -> std::io::Result<(Kind, u64)> {
    let mut f = std::fs::File::open(p)?;
    let (len, mut b) = (f.metadata()?.len(), vec![]);
    f.by_ref().take(8192).read_to_end(&mut b)?;
    Ok((
        detect(&b, &p.extension().unwrap_or_default().to_string_lossy()),
        len,
    ))
}
/// Looks at the content of chosen files; the name alone is not trusted.
#[tauri::command(async)]
pub fn convert_probe(app: State<App>, paths: Vec<String>) -> Vec<Probed> {
    paths
        .into_iter()
        .map(|path| {
            let mut r = Probed {
                name: files::name(Path::new(&path)),
                path,
                size: 0,
                kind: Kind::Unknown,
                pages: None,
                locked: false,
                error: None,
            };
            let p = match files::canonical(Path::new(&r.path)) {
                Ok(p) if p.is_file() => p,
                Ok(_) => {
                    r.error = Some("This is a folder. Add the files in it instead.".into());
                    return r;
                }
                Err(e) => {
                    r.error = Some(e);
                    return r;
                }
            };
            r.path = p.to_string_lossy().into_owned();
            match kind_of(&p) {
                Ok((k, n)) => (r.kind, r.size) = (k, n),
                Err(e) => r.error = Some(format!("The file could not be read: {e}")),
            }
            if r.kind == Kind::Pdf {
                match app.open_source(&p, None) {
                    Ok(s) => {
                        r.pages = Some(s.count);
                        if let Ok(e) = app.engine() {
                            e.close(s.engine);
                        }
                    }
                    Err(e) if e.code == "password" => r.locked = true,
                    Err(e) => r.error = Some(e.message),
                }
            } else if r.kind == Kind::Unknown && r.error.is_none() {
                r.error = Some("This kind of file is not supported.".into());
            }
            r
        })
        .collect()
}

#[derive(Deserialize)]
pub struct Wish {
    path: String,
    to: String,
    password: Option<String>,
}
/// Queues one job per file, or a single one when pictures are joined into a PDF.
#[tauri::command(async)]
pub fn convert_start(
    h: AppHandle,
    app: State<App>,
    q: State<Queue>,
    items: Vec<Wish>,
    settings: Settings,
    folder: Option<String>,
    combine: bool,
) -> Res<Vec<Row>> {
    let folder = match folder {
        Some(f) => Some(
            files::canonical(Path::new(&f))
                .ok()
                .filter(|f| f.is_dir())
                .ok_or("The chosen folder does not exist any more.")?,
        ),
        None => None,
    };
    let office = office_exe(&app).is_some();
    let mut works = vec![];
    for i in items {
        let p = files::canonical(Path::new(&i.path))?;
        let (kind, _) = kind_of(&p).map_err(|e| e.to_string())?;
        if !targets(kind, office).iter().any(|t| t.ext == i.to) {
            return Err(format!(
                "{} cannot be converted to {}.",
                files::name(&p),
                i.to.to_uppercase()
            )
            .into());
        }
        works.push(Work {
            paths: vec![(p, kind)],
            to: i.to,
            folder: folder.clone(),
            settings: settings.clone(),
            password: i.password.filter(|p| !p.is_empty()),
        });
    }
    if combine {
        if works.iter().any(|w| w.paths[0].1.category() != "image") {
            return Err("Only pictures can be joined this way.".into());
        }
        let paths: Vec<_> = works.iter().map(|w| w.paths[0].clone()).collect();
        works = works
            .into_iter()
            .take(1)
            .map(|w| Work {
                paths: paths.clone(),
                to: "pdf".into(),
                ..w
            })
            .collect();
    }
    Ok(add(&h, &q, works))
}
fn add(h: &AppHandle, q: &Queue, works: Vec<Work>) -> Vec<Row> {
    let mut g = lock(&q.jobs);
    let mut rows = vec![];
    for work in works {
        g.0 += 1;
        let first = files::name(&work.paths[0].0);
        let row = Row {
            id: g.0,
            name: if work.paths.len() > 1 {
                format!("{first} and {} more", work.paths.len() - 1)
            } else {
                first
            },
            sources: work
                .paths
                .iter()
                .map(|p| p.0.to_string_lossy().into_owned())
                .collect(),
            kind: work.paths[0].1,
            target: work.to.clone(),
            status: "waiting",
            code: None,
            message: None,
            done: 0,
            total: 0,
            outputs: vec![],
            ms: 0,
        };
        rows.push(row.clone());
        g.1.push(Item {
            row,
            work,
            stop: Default::default(),
        });
    }
    drop(g);
    q.started.call_once(|| {
        for n in 0..WORKERS {
            let h = h.clone();
            std::thread::Builder::new()
                .name(format!("convert-{n}"))
                .spawn(move || worker(h, n))
                .expect("thread");
        }
    });
    q.wake.notify_all();
    rows
}
#[tauri::command]
pub fn convert_jobs(q: State<Queue>) -> Vec<Row> {
    lock(&q.jobs).1.iter().map(|i| i.row.clone()).collect()
}
#[tauri::command(async)]
pub fn convert_cancel(h: AppHandle, q: State<Queue>, ids: Vec<u32>) {
    for id in ids {
        if let Some(i) = lock(&q.jobs).1.iter().find(|i| i.row.id == id) {
            i.stop.store(true, Ordering::Relaxed);
        }
        q.change(&h, id, |r| {
            if r.status == "waiting" {
                r.status = "cancelled";
            }
        });
    }
}
/// Runs a failed or stopped job again as a new one.
#[tauri::command(async)]
pub fn convert_retry(
    h: AppHandle,
    q: State<Queue>,
    id: u32,
    password: Option<String>,
) -> Res<Vec<Row>> {
    let mut w = {
        let mut g = lock(&q.jobs);
        let at =
            g.1.iter()
                .position(|i| i.row.id == id && matches!(i.row.status, "failed" | "cancelled"))
                .ok_or("This conversion is no longer in the list.")?;
        g.1.remove(at).work
    };
    w.password = password.filter(|p| !p.is_empty()).or(w.password);
    Ok(add(&h, &q, vec![w]))
}
/// Takes finished jobs off the list. The files stay.
#[tauri::command]
pub fn convert_clear(q: State<Queue>) {
    lock(&q.jobs)
        .1
        .retain(|i| matches!(i.row.status, "waiting" | "running"));
}
#[tauri::command(async)]
pub fn conversion_history(app: State<App>, limit: u32) -> Res<Vec<Conversion>> {
    Ok(app.store.conversions(limit)?)
}
#[tauri::command(async)]
pub fn clear_conversion_history(app: State<App>) -> Res<()> {
    Ok(app.store.clear_conversions()?)
}
/// Checks a folder that the user chose for LibreOffice.
#[tauri::command(async)]
pub fn check_office(folder: String) -> Res<String> {
    let dir = files::canonical(Path::new(&folder))?;
    match office::find(Some(&dir)) {
        Some(p) if p.starts_with(&dir) => Ok(dir.to_string_lossy().into_owned()),
        _ => Err("LibreOffice was not found in this folder. Choose the folder that contains \"program\".".into()),
    }
}
/// The same for Tesseract.
#[tauri::command(async)]
pub fn check_tesseract(folder: String) -> Res<String> {
    let dir = files::canonical(Path::new(&folder))?;
    match ocr_core::find_tesseract(Some(&dir)) {
        Some(p) if p.starts_with(&dir) => Ok(dir.to_string_lossy().into_owned()),
        _ => Err("tesseract.exe was not found in this folder.".into()),
    }
}
/// Folders of jobs that were running when the app ended last time.
pub fn sweep(data: &Path) {
    for d in std::fs::read_dir(data.join("convert"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if d.file_name().to_string_lossy().starts_with("job-") {
            let _ = std::fs::remove_dir_all(d.path());
        }
    }
}
