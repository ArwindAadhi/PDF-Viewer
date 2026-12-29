//! Document library: listing, organising and file operations.
use crate::{files, protocol, state::*};
use document_storage::{Collection, DocRow, TextHit};
use pdf_engine::{prio, RenderSpec};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{ipc::Channel, State};

#[tauri::command(async)]
pub fn library(app: State<App>) -> Res<Vec<LibRow>> {
    // A drive or server that does not answer is asked once, not for every file on it.
    let mut roots = std::collections::HashMap::new();
    Ok(app
        .store
        .all()?
        .into_iter()
        .map(|d| LibRow {
            missing: {
                let p = Path::new(&d.path);
                let root = p.ancestors().last().unwrap_or(p).to_path_buf();
                !*roots.entry(root).or_insert_with_key(|r| r.exists()) || !p.exists()
            },
            category: document_core::kind::Kind::from_ext(&d.kind).category(),
            doc: d,
        })
        .collect())
}
#[derive(Serialize)]
pub struct LibRow {
    #[serde(flatten)]
    doc: DocRow,
    category: &'static str,
    missing: bool,
}

#[derive(Serialize, Default)]
pub struct Imported {
    added: u32,
    skipped: Vec<String>,
}
const MAX_IMPORT: usize = 20_000;

/// Adds files, or every supported file below a folder. Files stay where they are.
#[tauri::command(async)]
pub fn import(app: State<App>, paths: Vec<String>) -> Res<Imported> {
    let mut out = Imported::default();
    let mut todo: Vec<(PathBuf, bool)> = paths
        .into_iter()
        .map(|p| (PathBuf::from(p), true))
        .collect();
    let (mut seen, mut list) = (0, vec![]);
    while let Some((p, chosen)) = todo.pop() {
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
            todo.extend(
                std::fs::read_dir(&p)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| (e.path(), false)),
            );
            continue;
        }
        seen += 1;
        if seen > MAX_IMPORT {
            out.skipped
                .push(format!("Stopped after {MAX_IMPORT} files."));
            break;
        }
        let known = document_core::kind::Kind::from_ext(
            &p.extension().unwrap_or_default().to_string_lossy(),
        ) != document_core::kind::Kind::Unknown;
        if !chosen && !known {
            continue;
        }
        list.push(p);
    }
    // Looking into files is the slow part, mostly because of virus scanners.
    let n = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 6);
    let read: Vec<_> = std::thread::scope(|t| {
        let jobs: Vec<_> = list
            .chunks(list.len().div_ceil(n).max(1))
            .map(|c| {
                t.spawn(|| {
                    c.iter()
                        .map(|p| files::canonical(p).and_then(|p| files::facts(&p)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        jobs.into_iter()
            .flat_map(|j| j.join().unwrap_or_default())
            .collect()
    });
    for f in read {
        match f {
            Ok(f) if !f.kind.is_empty() => {
                let id = app.store.upsert(&f)?.id;
                app.store.set_flag(&[id], "in_library", true)?;
                out.added += 1;
            }
            Ok(f) => out
                .skipped
                .push(format!("{}: unsupported file type", f.name)),
            Err(e) => out.skipped.push(e),
        }
    }
    Ok(out)
}

#[tauri::command(async)]
pub fn flag(app: State<App>, ids: Vec<i64>, flag: String, on: bool) -> Res<()> {
    Ok(app.store.set_flag(&ids, &flag, on)?)
}
#[tauri::command(async)]
pub fn tag(app: State<App>, ids: Vec<i64>, add: Vec<String>, remove: Vec<String>) -> Res<()> {
    Ok(app.store.set_tags(&ids, &add, &remove)?)
}
#[tauri::command(async)]
pub fn forget_recent(app: State<App>, ids: Option<Vec<i64>>) -> Res<()> {
    Ok(app.store.forget_recent(ids.as_deref())?)
}
#[tauri::command(async)]
pub fn remove_entries(app: State<App>, ids: Vec<i64>) -> Res<()> {
    Ok(app.store.remove(&ids)?)
}
#[tauri::command(async)]
pub fn collections(app: State<App>) -> Res<Vec<Collection>> {
    Ok(app.store.collections()?)
}
#[tauri::command(async)]
pub fn collection_edit(
    app: State<App>,
    id: Option<i64>,
    name: Option<String>,
) -> Res<Vec<Collection>> {
    match (id, name) {
        (None, Some(n)) => drop(app.store.create_collection(&n)?),
        (Some(i), Some(n)) => app.store.rename_collection(i, &n)?,
        (Some(i), None) => app.store.delete_collection(i)?,
        _ => {}
    }
    Ok(app.store.collections()?)
}
#[tauri::command(async)]
pub fn collection_file(app: State<App>, collection: i64, ids: Vec<i64>, on: bool) -> Res<()> {
    Ok(app.store.file_in(collection, &ids, on)?)
}

pub fn not_open(app: &App, p: &Path) -> Res<()> {
    if lock(&app.docs).values().any(|d| d.path == p) {
        return Err(format!("{} is open. Close its tab first.", files::name(p)).into());
    }
    Ok(())
}
/// Renames without ever replacing an existing file.
/// Connects an entry with the place where the user found its file.
#[tauri::command(async)]
pub fn locate_file(app: State<App>, id: i64, path: String) -> Res<DocRow> {
    let d = app.store.get(id)?;
    let f = files::facts(&files::canonical(Path::new(&path))?)?;
    if f.kind != d.kind {
        return Err(format!("{} is not a {} file.", f.name, d.kind.to_uppercase()).into());
    }
    if app.store.by_path(&f.path)?.is_some_and(|o| o.id != id) {
        return Err(format!(
            "{} has its own entry in the library. Remove one of the two entries.",
            f.name
        )
        .into());
    }
    Ok(app.store.relocate(id, &f)?)
}

#[tauri::command(async)]
pub fn rename_file(app: State<App>, id: i64, name: String) -> Res<DocRow> {
    let d = app.store.get(id)?;
    let (from, name) = (PathBuf::from(&d.path), name.trim());
    if name.is_empty()
        || name.ends_with('.')
        || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        || name.chars().any(char::is_control)
    {
        return Err("That file name is not allowed in Windows.".into());
    }
    not_open(&app, &from)?;
    let mut to = from.with_file_name(name);
    if to.extension() != from.extension() {
        to = from.with_file_name(format!(
            "{name}.{}",
            from.extension().unwrap_or_default().to_string_lossy()
        ));
    }
    if to == from {
        return Ok(d);
    }
    // A change of letter case is the same file on Windows, so it is allowed.
    if to.exists()
        && files::canonical(&to)?.to_string_lossy().to_lowercase()
            != from.to_string_lossy().to_lowercase()
    {
        return Err(format!("{} already exists in that folder.", files::name(&to)).into());
    }
    std::fs::rename(&from, &to).map_err(|e| files::describe(&from, &e))?;
    Ok(app.store.relocate(id, &files::facts(&to)?)?)
}

/// First free name: "a.pdf", "a (2).pdf", ...
pub fn free_name(p: &Path) -> PathBuf {
    let (stem, ext) = (
        p.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        p.extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default(),
    );
    std::iter::once(p.to_path_buf())
        .chain((2..).map(|i| p.with_file_name(format!("{stem} ({i}){ext}"))))
        .find(|c| !c.exists())
        .unwrap()
}

/// Copies to a new file; fails if the target exists. A failed copy leaves nothing behind.
fn copy_new(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    let r = std::fs::File::open(from)
        .and_then(|mut f| std::io::copy(&mut f, &mut out))
        .and_then(|_| out.sync_all());
    drop(out);
    if r.is_err() {
        let _ = std::fs::remove_file(to);
    }
    r
}

/// Moves or copies into a folder. A taken name gets a number; nothing is replaced.
#[tauri::command(async)]
pub fn transfer(app: State<App>, ids: Vec<i64>, folder: String, copy: bool) -> Res<Vec<String>> {
    let folder = files::canonical(Path::new(&folder))?;
    let mut problems = vec![];
    for id in ids {
        let d = app.store.get(id)?;
        let from = PathBuf::from(&d.path);
        let one = || -> Res<()> {
            if !copy {
                not_open(&app, &from)?;
                if from.parent() == Some(&folder) {
                    return Ok(());
                }
            }
            let to = free_name(&folder.join(files::name(&from)));
            if copy {
                copy_new(&from, &to).map_err(|e| files::describe(&from, &e))?;
                let row = app.store.upsert(&files::facts(&to)?)?;
                app.store.set_flag(&[row.id], "in_library", true)?;
            } else {
                // Across drives a rename fails, so copy, check, then remove the original.
                if std::fs::rename(&from, &to).is_err() {
                    copy_new(&from, &to).map_err(|e| files::describe(&from, &e))?;
                    if hash(&from)? != hash(&to)? {
                        let _ = std::fs::remove_file(&to);
                        return Err(format!(
                            "{} did not copy correctly, so it was not moved.",
                            d.name
                        )
                        .into());
                    }
                    std::fs::remove_file(&from).map_err(|e| files::describe(&from, &e))?;
                }
                app.store.relocate(id, &files::facts(&to)?)?;
            }
            Ok(())
        };
        if let Err(e) = one() {
            problems.push(e.message);
        }
    }
    Ok(problems)
}

/// Phones have no bin. What is deleted there is the app's own copy; the interface says so before.
#[cfg(mobile)]
fn discard(app: &App, p: &Path) -> std::io::Result<()> {
    let folder = app.data.join("files/documents");
    match files::canonical(p) {
        Ok(c) if files::canonical(&folder).is_ok_and(|f| c.starts_with(f)) => {
            std::fs::remove_file(c)
        }
        _ => Err(std::io::ErrorKind::PermissionDenied.into()),
    }
}
#[cfg(desktop)]
fn discard(_: &App, p: &Path) -> Result<(), trash::Error> {
    trash::delete(p)
}

/// Sends files to the Recycle Bin.
#[tauri::command(async)]
pub fn recycle(app: State<App>, ids: Vec<i64>) -> Res<Vec<String>> {
    let mut problems = vec![];
    for id in ids {
        let d = app.store.get(id)?;
        let p = PathBuf::from(&d.path);
        let r = not_open(&app, &p).and_then(|_| {
            discard(&app, &p).map_err(|e| {
                format!("{} could not be moved to the Recycle Bin: {e}", d.name).into()
            })
        });
        match r {
            Ok(()) => app.store.remove(&[id])?,
            Err(e) => problems.push(e.message),
        }
    }
    Ok(problems)
}

fn hash(p: &Path) -> Res<String> {
    let mut h = blake3::Hasher::new();
    let f = std::fs::File::open(p).map_err(|e| files::describe(p, &e))?;
    h.update_reader(f).map_err(|e| files::describe(p, &e))?;
    Ok(h.finalize().to_hex().to_string())
}
/// Groups of files with identical content. Only files of equal size are read.
#[tauri::command(async)]
pub fn duplicates(app: State<App>) -> Res<Vec<Vec<i64>>> {
    let all: Vec<_> = app
        .store
        .all()?
        .into_iter()
        .filter(|d| Path::new(&d.path).exists())
        .collect();
    let mut by: std::collections::HashMap<(i64, String), Vec<i64>> = Default::default();
    for d in &all {
        if all.iter().filter(|x| x.size == d.size).count() < 2 {
            continue;
        }
        let h = match &d.hash {
            Some(h) => h.clone(),
            None => {
                let Ok(h) = hash(Path::new(&d.path)) else {
                    continue;
                };
                app.store.set_hash(d.id, &h)?;
                h
            }
        };
        by.entry((d.size, h)).or_default().push(d.id);
    }
    Ok(by.into_values().filter(|v| v.len() > 1).collect())
}

pub fn thumb(app: &App, id: &str) -> Res<Vec<u8>> {
    let d = app.store.get(id.parse().map_err(|_| "Bad request.")?)?;
    let key = format!("thumb|{}|{}-{}", d.path, d.size, d.mtime);
    if let Some(b) = app.thumbs.get(&key) {
        return Ok(b);
    }
    let p = Path::new(&d.path);
    let out = if d.kind == "pdf" {
        let e = app.engine()?;
        let (doc, _) = e.open_file(p, None)?;
        let r = e.sizes(doc, 0, 1, prio::THUMBNAIL).and_then(|s| {
            let k = 320.0 / s[0][0].max(s[0][1]);
            e.render(
                doc,
                RenderSpec::new(0, (s[0][0] * k) as u32, (s[0][1] * k) as u32),
                prio::THUMBNAIL,
                Arc::default(),
            )
        });
        e.close(doc);
        protocol::jpeg(&r?, 320, 80).ok_or("No preview.")?
    } else if matches!(
        d.kind.as_str(),
        "jpg" | "png" | "webp" | "tiff" | "bmp" | "gif"
    ) && d.size < 100 << 20
    {
        let img = crate::edit::read_image(&std::fs::read(p).map_err(|e| files::describe(p, &e))?)?
            .thumbnail(320, 320)
            .to_rgba8();
        let mut rgb = image::RgbImage::from_pixel(img.width(), img.height(), image::Rgb([255; 3]));
        for (a, b) in rgb.pixels_mut().zip(img.pixels()) {
            let k = b[3] as u32;
            for i in 0..3 {
                a[i] = ((b[i] as u32 * k + 255 * (255 - k)) / 255) as u8;
            }
        }
        let mut v = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 80)
            .encode_image(&rgb)
            .map_err(|e| e.to_string())?;
        v
    } else {
        return Err("No preview.".into());
    };
    app.thumbs.put(&key, &out);
    Ok(out)
}

#[derive(Serialize, Clone)]
pub struct IndexProgress {
    done: u32,
    total: u32,
    name: String,
}
/// Reads the text of library PDFs that changed since they were last indexed.
#[tauri::command(async)]
pub fn build_index(app: State<App>, id: String, on: Channel<IndexProgress>) -> Res<u32> {
    let stop = Arc::<std::sync::atomic::AtomicBool>::default();
    lock(&app.cancels).insert(id.clone(), stop.clone());
    let todo: Vec<_> = app
        .store
        .all()?
        .into_iter()
        .filter(|d| d.kind == "pdf" && !d.indexed && Path::new(&d.path).exists())
        .collect();
    let (e, total) = (app.engine()?, todo.len() as u32);
    let mut count = 0;
    for (i, d) in todo.iter().enumerate() {
        let _ = on.send(IndexProgress {
            done: i as u32,
            total,
            name: d.name.clone(),
        });
        // Encrypted or damaged files are skipped, not fatal.
        let Ok((doc, n)) = e.open_file(Path::new(&d.path), None) else {
            continue;
        };
        let mut pages = vec![];
        for p in 0..n {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            pages.push(
                e.text(doc, p, prio::BACKGROUND)
                    .map(|t| t.string())
                    .unwrap_or_default(),
            );
        }
        e.close(doc);
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        app.store
            .index(d.id, &format!("{}-{}", d.size, d.mtime), &pages)?;
        app.store.set_info(d.id, Some(n), None)?;
        count += 1;
    }
    lock(&app.cancels).remove(&id);
    Ok(count)
}
#[tauri::command(async)]
pub fn search_library(app: State<App>, query: String) -> Res<Vec<TextHit>> {
    Ok(app.store.search_text(&query, 200)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_replaces_files() {
        let d = std::env::temp_dir().join(format!("ofpdf-lib-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.pdf"), d.join("b.pdf"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&b, "two").unwrap();
        assert!(copy_new(&a, &b).is_err());
        assert_eq!(std::fs::read(&b).unwrap(), b"two");
        assert_eq!(free_name(&a), d.join("a (2).pdf"));
        assert!(copy_new(&d.join("none"), &d.join("c.pdf")).is_err() && !d.join("c.pdf").exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
