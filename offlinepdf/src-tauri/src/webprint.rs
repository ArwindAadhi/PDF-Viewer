//! Lays out web pages as PDF with the WebView2 that also shows the interface. The page runs no scripts, may load
//! nothing, and its window has no access to the app's commands.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]
use crate::state::lock;
use conversion_core::{Error, Paper, Result};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};
use tauri::http::Response;
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder};

/// Shared by all windows; WebView2 refuses windows of one data folder that differ in this.
/// --disable-features begins with Tauri's default list. Graphite compiles its GPU programs on first use, which
/// delayed the first page by about 145 ms. The rest stops the runtime's own background traffic.
pub const BROWSER_ARGS: &str = "--disable-skia-graphite --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --no-pings";
const POLICY: &str = "default-src 'none'; img-src data:; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'";
static PAGES: Mutex<Option<HashMap<u32, Vec<u8>>>> = Mutex::new(None);

/// Answers `print` addresses: each page can be fetched once.
pub fn serve(path: &str) -> Response<Vec<u8>> {
    let page = path
        .trim_matches('/')
        .parse()
        .ok()
        .and_then(|id| lock(&PAGES).as_mut()?.remove(&id));
    Response::builder()
        .status(if page.is_some() { 200 } else { 404 })
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Content-Security-Policy", POLICY)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
        .body(page.unwrap_or_default())
        .unwrap()
}

#[cfg(windows)]
pub fn print(
    app: &AppHandle,
    data: &Path,
    tmp: &Path,
    html: &str,
    paper: Paper,
    stop: &AtomicBool,
) -> Result<Vec<u8>> {
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler,
        PrintToPdfCompletedHandler,
    };
    use windows::core::{Interface, HSTRING};
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(&PAGES)
        .get_or_insert_default()
        .insert(id, html.as_bytes().to_vec());
    let failed = |e: String| Error::Other(format!("The pages could not be laid out: {e}"));
    let out = tmp.join("page.pdf");
    let window = WebviewWindowBuilder::new(
        app,
        format!("print-{id}"),
        WebviewUrl::External("about:blank".parse().unwrap()),
    )
    .visible(false)
    .focused(false)
    .skip_taskbar(true)
    .data_directory(data.join("webview"))
    .additional_browser_args(BROWSER_ARGS)
    .on_navigation(move |u| {
        u.as_str() == "about:blank" || u.as_str() == format!("http://print.localhost/{id}")
    })
    .build()
    .map_err(|e| failed(e.to_string()))?;
    let (tx, rx) = mpsc::channel::<std::result::Result<(), String>>();
    let file = HSTRING::from(out.as_os_str());
    let started = window.with_webview(move |v| {
        let begin = || -> windows::core::Result<()> {
            // SAFETY: called on the thread that owns the webview; every pointer comes from WebView2 itself.
            unsafe {
                let core = v.controller().CoreWebView2()?;
                let s = core.Settings()?;
                s.SetIsScriptEnabled(false)?;
                s.SetIsWebMessageEnabled(false)?;
                s.SetAreDevToolsEnabled(false)?;
                let set = v
                    .environment()
                    .cast::<ICoreWebView2Environment6>()?
                    .CreatePrintSettings()?;
                let (w, h) = if paper.landscape {
                    (paper.height, paper.width)
                } else {
                    (paper.width, paper.height)
                };
                set.SetPageWidth(w)?;
                set.SetPageHeight(h)?;
                set.SetMarginTop(paper.margin)?;
                set.SetMarginBottom(paper.margin)?;
                set.SetMarginLeft(paper.margin)?;
                set.SetMarginRight(paper.margin)?;
                set.SetShouldPrintBackgrounds(true)?;
                set.SetShouldPrintHeaderAndFooter(false)?;
                let (mut token, done) = (0i64, tx.clone());
                let mut once = false;
                core.add_NavigationCompleted(
                    &NavigationCompletedEventHandler::create(Box::new(move |core, args| {
                        let (Some(core), Some(args)) = (core, args) else {
                            return Ok(());
                        };
                        let mut at = windows::core::PWSTR::null();
                        core.Source(&mut at)?;
                        if once
                            || !webview2_com::take_pwstr(at).starts_with("http://print.localhost/")
                        {
                            return Ok(());
                        }
                        once = true;
                        let mut good = Default::default();
                        args.IsSuccess(&mut good)?;
                        if !good.as_bool() {
                            let _ = done.send(Err("the page did not load".into()));
                            return Ok(());
                        }
                        let end = done.clone();
                        core.cast::<ICoreWebView2_7>()?.PrintToPdf(
                            &file,
                            &set,
                            &PrintToPdfCompletedHandler::create(Box::new(move |r, ok| {
                                let _ = end.send(match r {
                                    Err(e) => Err(e.message()),
                                    Ok(()) if !ok => Err("printing failed".into()),
                                    Ok(()) => Ok(()),
                                });
                                Ok(())
                            })),
                        )
                    })),
                    &mut token,
                )?;
                core.Navigate(&HSTRING::from(format!("http://print.localhost/{id}")))
            }
        };
        if let Err(e) = begin() {
            let _ = tx.send(Err(e.message()));
        }
    });
    let t = Instant::now();
    let r = loop {
        if let Err(e) = &started {
            break Err(failed(e.to_string()));
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(r) => break r.map_err(failed),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break Err(failed("the browser engine stopped".into()))
            }
            Err(_) if stop.load(Ordering::Relaxed) => break Err(Error::Cancelled),
            Err(_) if t.elapsed() > Duration::from_secs(180) => {
                break Err(failed("it took longer than three minutes".into()))
            }
            Err(_) => {}
        }
    };
    let _ = window.destroy();
    if let Some(p) = lock(&PAGES).as_mut() {
        p.remove(&id);
    }
    r?;
    std::fs::read(&out).map_err(|e| failed(e.to_string()))
}
#[cfg(not(windows))]
pub fn print(
    _: &AppHandle,
    _: &Path,
    _: &Path,
    _: &str,
    _: Paper,
    _: &AtomicBool,
) -> Result<Vec<u8>> {
    Err("Laying out pages is only available on Windows so far.".into())
}
