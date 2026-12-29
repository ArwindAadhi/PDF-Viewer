//! The helper process: PDFium with XFA and V8 behind a pipe. It has no rights, see `sandbox.rs`.
#![allow(non_snake_case)]
use crate::{receive, send};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::os::raw::{c_char, c_int, c_ulong};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

type Ptr = *mut c_void;
macro_rules! api {
    ($($name:ident: fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        struct Api { $($name: unsafe extern "C" fn($($t),*) $(-> $r)?,)* _lib: libloading::Library }
        impl Api {
            unsafe fn load(path: &Path) -> Result<Self, libloading::Error> {
                let lib = libloading::Library::new(path)?;
                $(let $name = *lib.get::<unsafe extern "C" fn($($t),*) $(-> $r)?>(concat!(stringify!($name), "\0").as_bytes())?;)*
                Ok(Api { $($name,)* _lib: lib })
            }
        }
    };
}
api! {
    FPDF_InitLibrary: fn();
    FPDF_LoadMemDocument64: fn(*const u8, usize, *const c_char) -> Ptr;
    FPDF_CloseDocument: fn(Ptr);
    FPDF_GetFormType: fn(Ptr) -> c_int;
    FPDFDOC_InitFormFillEnvironment: fn(Ptr, *mut Info) -> Ptr;
    FPDF_LoadXFA: fn(Ptr) -> c_int;
    FPDF_SetFormFieldHighlightColor: fn(Ptr, c_int, c_ulong);
    FPDF_SetFormFieldHighlightAlpha: fn(Ptr, u8);
    FORM_DoDocumentJSAction: fn(Ptr);
    FORM_DoDocumentOpenAction: fn(Ptr);
    FPDF_GetPageCount: fn(Ptr) -> c_int;
    FPDF_LoadPage: fn(Ptr, c_int) -> Ptr;
    FPDF_ClosePage: fn(Ptr);
    FORM_OnAfterLoadPage: fn(Ptr, Ptr);
    FORM_OnBeforeClosePage: fn(Ptr, Ptr);
    FPDF_GetPageWidthF: fn(Ptr) -> f32;
    FPDF_GetPageHeightF: fn(Ptr) -> f32;
    FPDF_DeviceToPage: fn(Ptr, c_int, c_int, c_int, c_int, c_int, c_int, c_int, *mut f64, *mut f64) -> c_int;
    FPDFBitmap_CreateEx: fn(c_int, c_int, c_int, Ptr, c_int) -> Ptr;
    FPDFBitmap_FillRect: fn(Ptr, c_int, c_int, c_int, c_int, c_ulong);
    FPDFBitmap_Destroy: fn(Ptr);
    FPDF_RenderPageBitmap: fn(Ptr, Ptr, c_int, c_int, c_int, c_int, c_int, c_int);
    FPDF_FFLDraw: fn(Ptr, Ptr, Ptr, c_int, c_int, c_int, c_int, c_int, c_int);
    FORM_OnMouseMove: fn(Ptr, Ptr, c_int, f64, f64) -> c_int;
    FORM_OnMouseWheel: fn(Ptr, Ptr, c_int, *const [f32; 2], c_int, c_int) -> c_int;
    FORM_OnLButtonDown: fn(Ptr, Ptr, c_int, f64, f64) -> c_int;
    FORM_OnLButtonUp: fn(Ptr, Ptr, c_int, f64, f64) -> c_int;
    FORM_OnLButtonDoubleClick: fn(Ptr, Ptr, c_int, f64, f64) -> c_int;
    FORM_OnKeyDown: fn(Ptr, Ptr, c_int, c_int) -> c_int;
    FORM_OnChar: fn(Ptr, Ptr, c_int, c_int) -> c_int;
    FORM_GetSelectedText: fn(Ptr, Ptr, Ptr, c_ulong) -> c_ulong;
    FORM_ReplaceSelection: fn(Ptr, Ptr, *const u16);
    FORM_SelectAllText: fn(Ptr, Ptr) -> c_int;
    FORM_Undo: fn(Ptr, Ptr) -> c_int;
    FORM_Redo: fn(Ptr, Ptr) -> c_int;
    FORM_ForceToKillFocus: fn(Ptr) -> c_int;
    FPDFPage_HasFormFieldAtPoint: fn(Ptr, Ptr, f64, f64) -> c_int;
    FPDF_SaveAsCopy: fn(Ptr, *mut Writer, c_ulong) -> c_int;
    FPDF_GetXFAPacketCount: fn(Ptr) -> c_int;
    FPDF_GetXFAPacketName: fn(Ptr, c_int, Ptr, c_ulong) -> c_ulong;
    FPDF_GetXFAPacketContent: fn(Ptr, c_int, Ptr, c_ulong, *mut c_ulong) -> c_int;
}
/// FPDF_FORMFILLINFO, version 2
#[repr(C)]
struct Info {
    version: c_int,
    basic: [*const c_void; 15],
    js: *mut Js,
    xfa_disabled: c_int,
    xfa: [*const c_void; 17],
}
/// IPDF_JSPLATFORM, version 2
#[repr(C)]
struct Js {
    version: c_int,
    calls: [*const c_void; 9],
    info: *mut Info,
    isolate: Ptr,
    slot: u32,
}
#[repr(C)]
struct Writer {
    version: c_int,
    write: unsafe extern "C" fn(*mut Writer, *const u8, c_ulong) -> c_int,
    out: Vec<u8>,
}
type Timer = (Duration, Instant, unsafe extern "C" fn(c_int));

thread_local! {
    static API: Cell<Option<&'static Api>> = const { Cell::new(None) };
    static FORM: Cell<Ptr> = const { Cell::new(null_mut()) };
    static PAGES: RefCell<BTreeMap<c_int, Ptr>> = const { RefCell::new(BTreeMap::new()) };
    static DIRTY: RefCell<BTreeSet<c_int>> = const { RefCell::new(BTreeSet::new()) };
    static TIMERS: RefCell<BTreeMap<c_int, Timer>> = const { RefCell::new(BTreeMap::new()) };
    static CURSOR: Cell<c_int> = const { Cell::new(0) };
    static CURRENT: Cell<c_int> = const { Cell::new(0) };
    static RELAYOUT: Cell<bool> = const { Cell::new(false) };
    /// questions the form may still ask before the user does something again
    static ASKS: Cell<u32> = const { Cell::new(10) };
}
fn api() -> &'static Api {
    API.get().expect("loaded")
}

// ---- what the form may ask of its surroundings
unsafe extern "C" fn nothing(_: Ptr) -> usize {
    0 // no files, addresses, mail, printing or menus, whatever the arguments are
}
unsafe extern "C" fn invalidate(_: Ptr, page: Ptr, _: f64, _: f64, _: f64, _: f64) {
    let i = PAGES.with_borrow(|p| p.iter().find(|(_, q)| **q == page).map(|(i, _)| *i));
    if let Some(i) = i {
        DIRTY.with_borrow_mut(|d| d.insert(i));
    }
}
unsafe extern "C" fn set_cursor(_: Ptr, c: c_int) {
    CURSOR.set(c);
}
unsafe extern "C" fn set_timer(_: Ptr, ms: c_int, f: unsafe extern "C" fn(c_int)) -> c_int {
    TIMERS.with_borrow_mut(|t| {
        if t.len() >= 1000 {
            return 0;
        }
        let id = t.keys().next_back().map_or(1, |k| k + 1);
        let every = Duration::from_millis(ms.max(10) as u64);
        t.insert(id, (every, Instant::now() + every, f));
        id
    })
}
unsafe extern "C" fn kill_timer(_: Ptr, id: c_int) {
    TIMERS.with_borrow_mut(|t| t.remove(&id));
}
#[repr(C)]
#[derive(Default)]
struct Time([u16; 8]);
unsafe extern "C" fn local_time(_: Ptr) -> Time {
    #[cfg(windows)]
    {
        let t = windows::Win32::System::SystemInformation::GetLocalTime();
        Time([
            t.wYear,
            t.wMonth,
            t.wDayOfWeek,
            t.wDay,
            t.wHour,
            t.wMinute,
            t.wSecond,
            t.wMilliseconds,
        ])
    }
    #[cfg(not(windows))]
    Time::default()
}
unsafe extern "C" fn get_page(_: Ptr, doc: Ptr, i: c_int) -> Ptr {
    page(doc, i)
}
unsafe extern "C" fn current_page(_: Ptr, doc: Ptr) -> Ptr {
    page(doc, CURRENT.get())
}
unsafe extern "C" fn current_index(_: Ptr, _: Ptr) -> c_int {
    CURRENT.get()
}
unsafe extern "C" fn set_current(_: Ptr, _: Ptr, i: c_int) {
    CURRENT.set(i.max(0));
}
unsafe extern "C" fn view_rect(
    _: Ptr,
    page: Ptr,
    l: *mut f64,
    t: *mut f64,
    r: *mut f64,
    b: *mut f64,
) {
    (*l, *t) = (0.0, 0.0);
    *r = (api().FPDF_GetPageWidthF)(page) as f64;
    *b = (api().FPDF_GetPageHeightF)(page) as f64;
}
unsafe extern "C" fn page_event(_: Ptr, _: c_int, _: c_ulong) {
    RELAYOUT.set(true);
}
unsafe fn text(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let n = (0..4000).take_while(|i| *p.add(*i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}
unsafe extern "C" fn alert(_: Ptr, msg: *const u16, _: *const u16, kind: c_int, _: c_int) -> c_int {
    const OK_CANCEL_NO_YES: [c_int; 4] = [1, 2, 3, 4];
    let decline = [1, 2, 3, 2].get(kind as usize).copied().unwrap_or(1);
    if ASKS.get() == 0 {
        return decline; // a form that never stops asking
    }
    ASKS.set(ASKS.get() - 1);
    let q = json!({ "ask": { "text": text(msg), "kind": kind } });
    if send(&mut std::io::stdout().lock(), &q, &[]).is_err() {
        std::process::exit(0);
    }
    match receive(&mut std::io::stdin().lock()) {
        Ok((v, _)) => v["value"]
            .as_i64()
            .map(|v| v as c_int)
            .filter(|v| OK_CANCEL_NO_YES.contains(v))
            .unwrap_or(decline),
        Err(_) => std::process::exit(0),
    }
}
unsafe extern "C" fn write(w: *mut Writer, p: *const u8, n: c_ulong) -> c_int {
    (*w).out
        .extend_from_slice(std::slice::from_raw_parts(p, n as usize));
    1
}

unsafe fn page(doc: Ptr, i: c_int) -> Ptr {
    if let Some(p) = PAGES.with_borrow(|p| p.get(&i).copied()) {
        return p;
    }
    if i < 0 || i >= (api().FPDF_GetPageCount)(doc) {
        return null_mut();
    }
    let p = (api().FPDF_LoadPage)(doc, i);
    if !p.is_null() {
        PAGES.with_borrow_mut(|m| m.insert(i, p));
        if !FORM.get().is_null() {
            (api().FORM_OnAfterLoadPage)(p, FORM.get());
        }
    }
    p
}
unsafe fn drop_pages() {
    for p in PAGES.take().into_values() {
        (api().FORM_OnBeforeClosePage)(p, FORM.get());
        (api().FPDF_ClosePage)(p);
    }
}
unsafe fn sizes(doc: Ptr) -> Vec<[f32; 2]> {
    (0..(api().FPDF_GetPageCount)(doc).min(2000))
        .map(|i| match page(doc, i) {
            p if p.is_null() => [612.0, 792.0],
            p => [
                (api().FPDF_GetPageWidthF)(p),
                (api().FPDF_GetPageHeightF)(p),
            ],
        })
        .collect()
}

/// PDFium writes a line break before every text; without this correction values would move at each saving.
fn clean(xml: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(xml.len());
    for (i, c) in xml.iter().enumerate() {
        let added = *c == b'\n'
            && i > 0
            && xml[i - 1] == b'>'
            && xml.get(i + 1).is_some_and(|n| *n != b'<');
        if !added {
            out.push(*c);
        }
    }
    out
}

struct Open {
    doc: Ptr,
    form: Ptr,
    /// size of every page when it was last told to the app
    told: Vec<[f32; 2]>,
    start: Vec<u8>,
    // PDFium keeps pointers to these
    _bytes: Vec<u8>,
    _info: Box<Info>,
    _js: Box<Js>,
}
impl Open {
    unsafe fn new(library: &Path, bytes: Vec<u8>, password: Option<&str>) -> Result<Open, String> {
        let a: &'static Api =
            Box::leak(Box::new(Api::load(library).map_err(|e| {
                format!("The engine for XFA forms could not be loaded: {e}")
            })?));
        API.set(Some(a));
        (a.FPDF_InitLibrary)();
        let pw = password.and_then(|p| std::ffi::CString::new(p).ok());
        let doc = (a.FPDF_LoadMemDocument64)(
            bytes.as_ptr(),
            bytes.len(),
            pw.as_ref().map_or(null(), |p| p.as_ptr()),
        );
        if doc.is_null() {
            return Err("The form could not be opened.".into());
        }
        let no = nothing as *const c_void;
        let mut js = Box::new(Js {
            version: 2,
            calls: [no; 9],
            info: null_mut(),
            isolate: null_mut(),
            slot: 0,
        });
        js.calls[0] = alert as *const c_void;
        let mut info = Box::new(Info {
            version: 2,
            basic: [
                no,
                invalidate as _,
                no,
                set_cursor as _,
                set_timer as _,
                kill_timer as _,
                local_time as _,
                no,
                get_page as _,
                current_page as _,
                no,
                no,
                no,
                no,
                no,
            ],
            js: &mut *js,
            xfa_disabled: 0,
            xfa: [no; 17],
        });
        info.xfa[1] = current_index as _;
        info.xfa[2] = set_current as _;
        info.xfa[4] = view_rect as _;
        info.xfa[5] = page_event as _;
        js.info = &mut *info;
        let form = (a.FPDFDOC_InitFormFillEnvironment)(doc, &mut *info);
        FORM.set(form);
        if form.is_null()
            || !matches!((a.FPDF_GetFormType)(doc), 2 | 3)
            || (a.FPDF_LoadXFA)(doc) == 0
        {
            return Err("This XFA form is damaged or uses something that is not supported.".into());
        }
        (a.FPDF_SetFormFieldHighlightColor)(form, 0, 0xFFE4DD);
        (a.FPDF_SetFormFieldHighlightAlpha)(form, 100);
        (a.FORM_DoDocumentJSAction)(form);
        (a.FORM_DoDocumentOpenAction)(form);
        let mut o = Open {
            doc,
            form,
            told: vec![],
            start: vec![],
            _bytes: bytes,
            _info: info,
            _js: js,
        };
        o.start = o.data()?;
        Ok(o)
    }
    /// The XML with everything that was filled in.
    unsafe fn data(&self) -> Result<Vec<u8>, String> {
        let a = api();
        let mut w = Writer {
            version: 1,
            write,
            out: vec![],
        };
        if (a.FPDF_SaveAsCopy)(self.doc, &mut w, 3) == 0 {
            return Err("The data of the form could not be read.".into());
        }
        let doc = (a.FPDF_LoadMemDocument64)(w.out.as_ptr(), w.out.len(), null());
        let mut found = None;
        for i in 0..(a.FPDF_GetXFAPacketCount)(doc).max(0) {
            let mut name = [0u8; 64];
            (a.FPDF_GetXFAPacketName)(doc, i, name.as_mut_ptr() as _, 64);
            let mut n = 0;
            (a.FPDF_GetXFAPacketContent)(doc, i, null_mut(), 0, &mut n);
            let mut b = vec![0u8; n as usize];
            (a.FPDF_GetXFAPacketContent)(doc, i, b.as_mut_ptr() as _, n, &mut n);
            let one = name.starts_with(b"datasets\0");
            // A form can also be one piece with everything in it.
            let cut = part(&b).map(|r| b[r].to_vec());
            if one || (found.is_none() && cut.is_some()) {
                found = Some(cut.unwrap_or(b));
            }
        }
        (a.FPDF_CloseDocument)(doc);
        found
            .map(|b| clean(&b))
            .ok_or("This form does not keep its data in a way that can be saved.".into())
    }
    /// What changed, for the app to draw again.
    unsafe fn news(&mut self) -> Value {
        if RELAYOUT.take() {
            drop_pages();
            self.told.clear();
        }
        let dirty = DIRTY.take();
        let mut v = json!({ "dirty": dirty, "cursor": CURSOR.get(), "current": CURRENT.get() });
        let now = if (api().FPDF_GetPageCount)(self.doc) as usize != self.told.len() {
            sizes(self.doc)
        } else {
            return v;
        };
        self.told = now;
        v["pages"] = json!(self.told);
        v
    }
    unsafe fn render(&mut self, i: c_int, width: f64) -> Result<(Value, Vec<u8>), String> {
        let a = api();
        let p = page(self.doc, i);
        if p.is_null() {
            return Err("This page is no longer part of the form.".into());
        }
        let (w, h) = (
            (a.FPDF_GetPageWidthF)(p) as f64,
            (a.FPDF_GetPageHeightF)(p) as f64,
        );
        let mut s = width.clamp(16.0, 6000.0) / w.max(1.0);
        s = s.min((30e6 / (w * h).max(1.0)).sqrt());
        let (x, y) = (((w * s) as c_int).max(1), ((h * s) as c_int).max(1));
        let mut data = vec![0xFFu8; x as usize * y as usize * 4];
        let bmp = (a.FPDFBitmap_CreateEx)(x, y, 3, data.as_mut_ptr() as _, x * 4);
        if bmp.is_null() {
            return Err("There is not enough memory to show this page.".into());
        }
        let flags = 0x1 | 0x10; // annotations; red first
        (a.FPDFBitmap_FillRect)(bmp, 0, 0, x, y, 0xFFFF_FFFF);
        (a.FPDF_RenderPageBitmap)(bmp, p, 0, 0, x, y, 0, flags);
        (a.FPDF_FFLDraw)(self.form, bmp, p, 0, 0, x, y, 0, flags);
        (a.FPDFBitmap_Destroy)(bmp);
        data.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|c| c[3] = 255);
        Ok((json!({ "w": x, "h": y }), data))
    }
    unsafe fn event(&mut self, v: &Value) -> Value {
        let a = api();
        let int = |k: &str| v[k].as_i64().unwrap_or(0) as c_int;
        let (kind, mods, i) = (
            v["kind"].as_str().unwrap_or(""),
            int("mods"),
            v["page"].as_i64().map(|p| p as c_int),
        );
        if kind != "move" && kind != "tick" {
            ASKS.set(10);
        }
        if let Some(i) = i {
            CURRENT.set(i);
        }
        let f = self.form;
        let p = page(self.doc, CURRENT.get());
        let mut more = json!({});
        if kind == "tick" {
            let now = Instant::now();
            let due: Vec<_> = TIMERS.with_borrow_mut(|t| {
                t.iter_mut()
                    .filter(|(_, t)| t.1 <= now)
                    .map(|(id, t)| {
                        t.1 = now + t.0;
                        (*id, t.2)
                    })
                    .collect()
            });
            for (id, call) in due {
                if TIMERS.with_borrow(|t| t.contains_key(&id)) {
                    call(id);
                }
            }
        } else if kind == "leave" {
            (a.FORM_ForceToKillFocus)(f);
        } else if !p.is_null() {
            let (mut x, mut y) = (0.0, 0.0);
            let (w, h) = (
                (a.FPDF_GetPageWidthF)(p) * 10.0,
                (a.FPDF_GetPageHeightF)(p) * 10.0,
            );
            let at = |k: &str| (v[k].as_f64().unwrap_or(0.0) * 10.0) as c_int;
            (a.FPDF_DeviceToPage)(
                p,
                0,
                0,
                w as c_int,
                h as c_int,
                0,
                at("x"),
                at("y"),
                &mut x,
                &mut y,
            );
            match kind {
                "move" => drop((a.FORM_OnMouseMove)(f, p, mods, x, y)),
                "down" => {
                    (a.FORM_OnMouseMove)(f, p, mods, x, y);
                    (a.FORM_OnLButtonDown)(f, p, mods, x, y);
                    more["field"] = json!((a.FPDFPage_HasFormFieldAtPoint)(f, p, x, y));
                }
                "up" => drop((a.FORM_OnLButtonUp)(f, p, mods, x, y)),
                "double" => drop((a.FORM_OnLButtonDoubleClick)(f, p, mods, x, y)),
                "wheel" => drop((a.FORM_OnMouseWheel)(
                    f,
                    p,
                    mods,
                    &[x as f32, y as f32],
                    0,
                    int("by"),
                )),
                "key" => drop((a.FORM_OnKeyDown)(f, p, int("key"), mods)),
                "type" => {
                    for c in v["text"].as_str().unwrap_or("").encode_utf16() {
                        (a.FORM_OnChar)(f, p, c as c_int, mods);
                    }
                }
                "paste" => {
                    let t: Vec<u16> = v["text"]
                        .as_str()
                        .unwrap_or("")
                        .encode_utf16()
                        .filter(|c| *c != 0)
                        .chain([0])
                        .collect();
                    (a.FORM_ReplaceSelection)(f, p, t.as_ptr());
                }
                "copy" => {
                    let n = (a.FORM_GetSelectedText)(f, p, null_mut(), 0);
                    let mut t = vec![0u16; n as usize / 2 + 1];
                    (a.FORM_GetSelectedText)(f, p, t.as_mut_ptr() as _, n);
                    more["text"] = text(t.as_ptr()).into();
                }
                "all" => drop((a.FORM_SelectAllText)(f, p)),
                "undo" => drop((a.FORM_Undo)(f, p)),
                "redo" => drop((a.FORM_Redo)(f, p)),
                _ => {}
            }
        }
        let mut n = self.news();
        if let (Some(n), Some(m)) = (n.as_object_mut(), more.as_object()) {
            n.extend(m.clone());
        }
        n
    }
}
/// The data inside a form that is one piece.
fn part(b: &[u8]) -> Option<std::ops::Range<usize>> {
    let find = |n: &[u8], from: usize| {
        b.get(from..)?
            .windows(n.len())
            .position(|w| w == n)
            .map(|i| i + from)
    };
    let a = find(b"<xfa:datasets", 0)?;
    let end = b"</xfa:datasets>";
    Some(a..find(end, a)? + end.len())
}

pub fn run() {
    let mut open: Option<Open> = None;
    loop {
        // The input must be free again while the form runs, because the form may ask something.
        let next = receive(&mut std::io::stdin().lock());
        let Ok((v, blob)) = next else { break };
        let r = unsafe { handle(&mut open, &v, blob) };
        let (v, blob) = r.unwrap_or_else(|e| (json!({ "error": e }), vec![]));
        if send(&mut std::io::stdout().lock(), &v, &blob).is_err() {
            break;
        }
    }
    // Everything ends with the process; taking the engine apart would only be a chance to fail.
    std::process::exit(0);
}
unsafe fn handle(
    open: &mut Option<Open>,
    v: &Value,
    blob: Vec<u8>,
) -> Result<(Value, Vec<u8>), String> {
    let op = v["op"].as_str().unwrap_or("");
    if op == "open" && open.is_none() {
        let o = open.insert(Open::new(
            Path::new(v["library"].as_str().unwrap_or("")),
            blob,
            v["password"].as_str(),
        )?);
        return Ok((o.news(), vec![]));
    }
    #[cfg(debug_assertions)]
    if op == "probe" {
        // The tests ask here whether Windows really refuses everything.
        let read = std::fs::read(v["file"].as_str().unwrap_or("")).is_ok();
        let write = std::fs::write(v["target"].as_str().unwrap_or(""), "x").is_ok();
        let net = v["address"]
            .as_str()
            .and_then(|a| a.parse().ok())
            .is_some_and(|a| {
                std::net::TcpStream::connect_timeout(&a, Duration::from_secs(2)).is_ok()
            });
        let run = std::process::Command::new("C:\\Windows\\System32\\whoami.exe")
            .spawn()
            .is_ok();
        return Ok((
            json!({ "read": read, "write": write, "net": net, "run": run }),
            vec![],
        ));
    }
    #[cfg(debug_assertions)]
    if op == "hang" {
        std::thread::sleep(Duration::from_secs(600));
    }
    let o = open.as_mut().ok_or("No form is open.")?;
    match op {
        "render" => o.render(
            v["page"].as_i64().unwrap_or(0) as c_int,
            v["width"].as_f64().unwrap_or(800.0),
        ),
        "event" => Ok((o.event(v), vec![])),
        "data" => {
            // The value of the field that is being filled in counts as well.
            (api().FORM_ForceToKillFocus)(o.form);
            let d = o.data()?;
            let mut n = o.news();
            n["changed"] = (d != o.start).into();
            Ok((n, d))
        }
        _ => Err("Unknown request.".into()),
    }
}
