//! Printing through the Windows spooler. Pages are drawn by PDFium straight onto the printer.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]
use crate::{save, state::*};
use document_editor::{build, Options, Protection};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{ipc::Channel, State};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Printer {
    name: String,
    default: bool,
    color: bool,
    duplex: bool,
    max_copies: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    printer: String,
    /// positions in the document as it is now
    pages: Vec<u32>,
    copies: u16,
    collate: bool,
    /// "one", "long" or "short"
    sides: String,
    gray: bool,
    /// true: shrink or enlarge to the paper; false: actual size
    fit: bool,
    date: String,
    /// for printers that write a file
    output: Option<String>,
}
/// Paper of a printer in device pixels.
#[derive(Clone, Copy, Debug)]
struct Paper {
    dpi: (i32, i32),
    printable: (i32, i32),
    paper: (i32, i32),
    offset: (i32, i32),
}
/// Where a page goes (x, y, width, height from the corner of the printable area).
fn place(p: &Paper, w: f32, h: f32, fit: bool) -> [i32; 4] {
    let (pw, ph) = (
        w as f64 / 72.0 * p.dpi.0 as f64,
        h as f64 / 72.0 * p.dpi.1 as f64,
    );
    if fit {
        // Compare in inches: printers can have different resolutions across and down.
        let k = (p.printable.0 as f64 / pw).min(p.printable.1 as f64 / ph);
        let (w, h) = (pw * k, ph * k);
        [
            ((p.printable.0 as f64 - w) / 2.0) as i32,
            ((p.printable.1 as f64 - h) / 2.0) as i32,
            w as i32,
            h as i32,
        ]
    } else {
        // Centred on the sheet; what falls outside the printable area is cut off.
        [
            ((p.paper.0 as f64 - pw) / 2.0) as i32 - p.offset.0,
            ((p.paper.1 as f64 - ph) / 2.0) as i32 - p.offset.1,
            pw as i32,
            ph as i32,
        ]
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Graphics::Printing::*;
    use windows::Win32::Storage::Xps::*;

    pub fn list() -> Res<Vec<Printer>> {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let (mut need, mut n) = (0, 0);
        unsafe {
            let _ = EnumPrintersW(flags, PCWSTR::null(), 4, None, &mut need, &mut n);
            if need == 0 {
                return Ok(vec![]);
            }
            // u64 keeps the structures at the start aligned.
            let mut buf = vec![0u64; need as usize / 8 + 1];
            let bytes =
                std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), need as usize);
            EnumPrintersW(flags, PCWSTR::null(), 4, Some(bytes), &mut need, &mut n)
                .map_err(|e| e.to_string())?;
            let items =
                std::slice::from_raw_parts(buf.as_ptr().cast::<PRINTER_INFO_4W>(), n as usize);
            let mut len = 0;
            let _ = GetDefaultPrinterW(None, &mut len);
            let mut d = vec![0u16; len as usize + 1];
            let ok = len > 0 && GetDefaultPrinterW(Some(PWSTR(d.as_mut_ptr())), &mut len).as_bool();
            let default = if ok {
                String::from_utf16_lossy(&d[..(len as usize).saturating_sub(1)])
            } else {
                String::new()
            };
            Ok(items
                .iter()
                .filter_map(|i| i.pPrinterName.to_string().ok())
                .map(|name| {
                    let h = HSTRING::from(&name);
                    let cap = |c| DeviceCapabilitiesW(&h, PCWSTR::null(), c, None, None);
                    Printer {
                        default: name == default,
                        color: cap(DC_COLORDEVICE) == 1,
                        duplex: cap(DC_DUPLEX) == 1,
                        max_copies: cap(DC_COPIES).max(1) as u32,
                        name,
                    }
                })
                .collect())
        }
    }

    struct Dc(HDC);
    impl Drop for Dc {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
    /// The printer's current settings, changed for this job only.
    fn settings(name: &HSTRING, job: &Job, copies: bool) -> Res<Vec<u64>> {
        unsafe {
            let mut h = PRINTER_HANDLE::default();
            OpenPrinterW(name, &mut h, None)
                .map_err(|e| format!("The printer could not be reached: {}", e.message()))?;
            let r = (|| {
                let size = DocumentPropertiesW(None, h, name, None, None, 0);
                if size <= 0 {
                    return Err("The printer driver did not answer.");
                }
                let mut buf = vec![0u64; size as usize / 8 + 1];
                let dm = buf.as_mut_ptr().cast::<DEVMODEW>();
                if DocumentPropertiesW(None, h, name, Some(dm), None, DM_OUT_BUFFER.0) < 0 {
                    return Err("The printer driver did not answer.");
                }
                let d = &mut *dm;
                d.dmFields |= DM_COLOR | DM_DUPLEX | DM_COPIES | DM_COLLATE | DM_ORIENTATION;
                d.dmColor = if job.gray {
                    DMCOLOR_MONOCHROME
                } else {
                    DMCOLOR_COLOR
                };
                d.dmDuplex = match job.sides.as_str() {
                    "long" => DMDUP_VERTICAL,
                    "short" => DMDUP_HORIZONTAL,
                    _ => DMDUP_SIMPLEX,
                };
                d.Anonymous1.Anonymous1.dmCopies = if copies { job.copies as i16 } else { 1 };
                d.dmCollate = if job.collate {
                    DMCOLLATE_TRUE
                } else {
                    DMCOLLATE_FALSE
                };
                let _ = DocumentPropertiesW(
                    None,
                    h,
                    name,
                    Some(dm),
                    Some(dm),
                    DM_IN_BUFFER.0 | DM_OUT_BUFFER.0,
                );
                Ok(buf)
            })();
            let _ = ClosePrinter(h);
            Ok(r?)
        }
    }

    pub fn print(
        engine: &pdf_engine::Engine,
        doc: pdf_engine::DocId,
        sizes: &[[f32; 2]],
        job: &Job,
        title: &str,
        stop: &AtomicBool,
        on: &dyn Fn(usize, usize),
    ) -> Res<usize> {
        let name = HSTRING::from(&job.printer);
        let info = list()?
            .into_iter()
            .find(|p| p.name == job.printer)
            .ok_or("That printer is no longer installed.")?;
        // Copies are repeated here when the driver cannot do it.
        let native = info.max_copies >= job.copies as u32;
        let mut dm = settings(&name, job, native)?;
        let rounds = if native { 1 } else { job.copies as usize };
        let order: Vec<u32> = if job.collate {
            (0..rounds)
                .flat_map(|_| job.pages.iter().copied())
                .collect()
        } else {
            job.pages
                .iter()
                .flat_map(|p| std::iter::repeat_n(*p, rounds))
                .collect()
        };
        unsafe {
            let dc = Dc(CreateDCW(
                PCWSTR::null(),
                &name,
                PCWSTR::null(),
                Some(dm.as_ptr().cast()),
            ));
            if dc.0.is_invalid() {
                return Err("The printer could not be started.".into());
            }
            let (title, output) = (HSTRING::from(title), job.output.as_ref().map(HSTRING::from));
            let di = DOCINFOW {
                cbSize: std::mem::size_of::<DOCINFOW>() as i32,
                lpszDocName: PCWSTR(title.as_ptr()),
                lpszOutput: output
                    .as_ref()
                    .map_or(PCWSTR::null(), |o| PCWSTR(o.as_ptr())),
                ..Default::default()
            };
            if StartDocW(dc.0, &di) <= 0 {
                // Also what Windows reports when its own "Save as" question is cancelled.
                return Err(AppError {
                    code: "cancelled",
                    message: "Printing was cancelled.".into(),
                });
            }
            let mut wide = None;
            let mut run = || -> Res<usize> {
                for (n, p) in order.iter().enumerate() {
                    if stop.load(Ordering::Relaxed) {
                        return Err(AppError {
                            code: "cancelled",
                            message: "Printing was stopped.".into(),
                        });
                    }
                    on(n, order.len());
                    let [w, h] = sizes[*p as usize];
                    // Turn the sheet to suit each page.
                    if wide != Some(w > h) {
                        wide = Some(w > h);
                        let d = &mut *dm.as_mut_ptr().cast::<DEVMODEW>();
                        d.Anonymous1.Anonymous1.dmOrientation = if w > h {
                            DMORIENT_LANDSCAPE
                        } else {
                            DMORIENT_PORTRAIT
                        } as i16;
                        ResetDCW(dc.0, d);
                    }
                    let cap = |i| GetDeviceCaps(Some(dc.0), i);
                    let paper = Paper {
                        dpi: (cap(LOGPIXELSX), cap(LOGPIXELSY)),
                        printable: (cap(HORZRES), cap(VERTRES)),
                        paper: (cap(PHYSICALWIDTH), cap(PHYSICALHEIGHT)),
                        offset: (cap(PHYSICALOFFSETX), cap(PHYSICALOFFSETY)),
                    };
                    if StartPage(dc.0) <= 0 {
                        return Err("The printer stopped accepting pages.".into());
                    }
                    engine.print_page(
                        doc,
                        *p,
                        dc.0 .0 as isize,
                        place(&paper, w, h, job.fit),
                        0,
                        job.gray,
                    )?;
                    if EndPage(dc.0) <= 0 {
                        return Err("The printer stopped accepting pages.".into());
                    }
                }
                Ok(order.len())
            };
            let r = run();
            if r.is_ok() {
                if EndDoc(dc.0) <= 0 {
                    return Err("The print job could not be finished.".into());
                }
            } else {
                AbortDoc(dc.0);
            }
            r
        }
    }
}

#[tauri::command(async)]
pub fn printers() -> Res<Vec<Printer>> {
    #[cfg(windows)]
    return win::list();
    #[cfg(not(windows))]
    Ok(vec![])
}

/// What is printed is what saving would write, with annotations and form values made part of the page.
pub fn printable(app: &App, d: &OpenDoc, date: &str) -> Res<Vec<u8>> {
    let e = app.engine()?;
    let st = lock(&d.session).state().clone();
    let sources = lock(&d.sources).clone();
    let o = Options {
        protection: Protection::Remove,
        flatten: true,
        drop_signatures: true,
        title: save::title_of(&st, &d.path),
        date: date.into(),
        now: save::pdf_now(),
        ..Default::default()
    };
    let host = save::AppHost {
        app,
        engine: e.clone(),
        sources: sources.clone(),
    };
    Ok(build(
        save::read_sources(&e, &sources, &st)?,
        &st,
        &o,
        &host,
    )?)
}

/// Hands a flattened copy to the printing window of the system: Android's own, or Preview on a Mac.
#[cfg(not(windows))]
#[tauri::command(async)]
pub fn print_copy(handle: tauri::AppHandle, app: State<App>, doc: u32, date: String) -> Res<()> {
    use tauri::Manager;
    let d = app.doc(doc)?;
    save::need(&app.engine()?, &*d.source(0)?, 4, "printing")?;
    let bytes = printable(&app, &d, &date)?;
    let dir = handle.path().app_cache_dir().map_err(|e| e.to_string())?;
    let dir = dir.join("out");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(crate::files::name(&d.path));
    save::write_file(&path, &bytes, true)?;
    #[cfg(target_os = "android")]
    crate::phone::print(&handle, &path)?;
    #[cfg(target_os = "macos")]
    std::process::Command::new("/usr/bin/open")
        .args(["-a", "Preview"])
        .arg(&path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command(async)]
pub fn print_document(
    app: State<App>,
    doc: u32,
    job: Job,
    id: String,
    on: Channel<save::Progress>,
) -> Res<usize> {
    let (d, e) = (app.doc(doc)?, app.engine()?);
    let st = lock(&d.session).state().clone();
    let sources = lock(&d.sources).clone();
    save::need(&e, &sources[0], 4, "printing")?;
    if job.pages.is_empty()
        || job.copies == 0
        || job.pages.iter().any(|p| *p as usize >= st.pages.len())
    {
        return Err("There are no pages to print.".into());
    }
    let stop: Arc<AtomicBool> = Arc::default();
    lock(&app.cancels).insert(id.clone(), stop.clone());
    let run = || -> Res<usize> {
        let _ = on.send(save::Progress {
            done: 0,
            total: job.pages.len(),
            name: "Preparing".into(),
        });
        let (handle, own) = match printable(&app, &d, &job.date) {
            Ok(b) => (e.open_bytes(b, None)?.0, true),
            // An unedited file that cannot be rewritten can still be printed as it is.
            Err(_) if !d.state().dirty => (sources[0].engine, false),
            Err(x) => return Err(x),
        };
        let sizes = e.sizes(
            handle,
            0,
            st.pages.len() as u32,
            pdf_engine::prio::INTERACTIVE,
        );
        #[cfg(windows)]
        let r = sizes.map_err(AppError::from).and_then(|s| {
            win::print(
                &e,
                handle,
                &s,
                &job,
                &crate::files::name(&d.path),
                &stop,
                &|done, total| {
                    let _ = on.send(save::Progress {
                        done,
                        total,
                        name: "Printing".into(),
                    });
                },
            )
        });
        #[cfg(not(windows))]
        let r = sizes
            .map_err(AppError::from)
            .and_then(|_| Err("Printing is only available on Windows.".into()));
        if own {
            e.close(handle);
        }
        r
    };
    let r = run();
    lock(&app.cancels).remove(&id);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_are_placed_on_paper() {
        // A4 at 600 dpi with 5 mm margins
        let p = Paper {
            dpi: (600, 600),
            printable: (4724, 6779),
            paper: (4960, 7016),
            offset: (118, 118),
        };
        let [x, y, w, h] = place(&p, 595.28, 841.89, false);
        assert!(
            (x + 118).abs() <= 1
                && (y + 118).abs() <= 1
                && (w - 4960).abs() <= 1
                && (h - 7015).abs() <= 1,
            "{x} {y} {w} {h}"
        );
        let [x, y, w, h] = place(&p, 595.28, 841.89, true);
        assert!(
            x >= 0 && y >= 0 && x + w <= 4724 && y + h <= 6779 && (w == 4724 || h >= 6678),
            "{x} {y} {w} {h}"
        );
    }
}
