//! PDFium wrapper. PDFium is not thread-safe, so one thread owns every document and runs
//! prioritised jobs. Long renders pause for more urgent work and stop when cancelled.
mod ffi;
mod queue;
use ffi::*;
use queue::{Job, Queue};
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::{c_ulong, c_void, CString};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

pub type DocId = u64;

/// Lower value runs first.
pub mod prio {
    pub const PREVIEW: u8 = 0;
    pub const VISIBLE: u8 = 1;
    pub const INTERACTIVE: u8 = 2;
    pub const NEARBY: u8 = 3;
    pub const THUMBNAIL: u8 = 4;
    pub const BACKGROUND: u8 = 6;
    pub const CLOSE: u8 = 9;
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum PdfError {
    #[error("This PDF needs a password.")]
    PasswordRequired,
    #[error("The file could not be read: {0}")]
    Io(String),
    #[error("This file is not a PDF, or it is too damaged to open.")]
    Damaged,
    #[error("This PDF uses a security method that is not supported.")]
    UnsupportedSecurity,
    #[error("Page {0} could not be loaded.")]
    BadPage(u32),
    #[error("The document is closed.")]
    Closed,
    #[error("Cancelled.")]
    Cancelled,
    #[error("The page is too large to render at this size.")]
    TooLarge,
    #[error("PDF engine error: {0}")]
    Engine(String),
}
pub type Result<T> = std::result::Result<T, PdfError>;

/// Geometry in PDF user space (origin bottom-left, before rotation).
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct PageGeom {
    /// left, bottom, right, top of the visible box
    pub bbox: [f32; 4],
    /// clockwise quarter turns
    pub rot: u8,
}

#[derive(Clone, Debug, Serialize)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<u32>,
    pub uri: Option<String>,
    pub children: Vec<OutlineItem>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Link {
    pub rect: [f32; 4],
    pub page: Option<u32>,
    pub uri: Option<String>,
}

/// `subtype` uses PDFium's FPDF_ANNOT_* numbers (2 link, 20 widget, 16 popup).
#[derive(Clone, Debug, Serialize)]
pub struct AnnotInfo {
    pub index: u32,
    pub name: String,
    pub subtype: i32,
    pub contents: String,
    pub author: String,
    /// this app's own editable description, if it wrote the annotation
    pub data: String,
    pub rect: [f32; 4],
    pub flags: i32,
    pub field: Option<FieldInfo>,
}

/// `kind` uses PDFium's FPDF_FORMFIELD_* numbers (1 button, 2 check box, 3 radio, 4 combo, 5 list, 6 text, 7 signature).
#[derive(Clone, Debug, Serialize)]
pub struct FieldInfo {
    pub name: String,
    pub kind: i32,
    pub value: String,
    pub flags: i32,
    pub options: Vec<String>,
    pub checked: bool,
    pub export: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PageText {
    pub chars: Vec<char>,
    /// left, bottom, right, top per char in user space
    pub boxes: Vec<[f32; 4]>,
    pub sizes: Vec<f32>,
    pub bold: Vec<bool>,
}
impl PageText {
    pub fn string(&self) -> String {
        self.chars.iter().collect()
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DocInfo {
    pub pages: u32,
    pub version: i32,
    pub encrypted: bool,
    pub permissions: u32,
    pub meta: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct RenderSpec {
    pub page: u32,
    pub width: u32,
    pub height: u32,
    /// extra clockwise quarter turns on top of the page's own rotation
    pub rotate: u8,
    /// visible area override in user space
    pub crop: Option<[f32; 4]>,
    /// stop after this long and return what has been drawn so far
    pub budget: Option<Duration>,
    /// annotations to leave out, as "nm" or "#index"
    pub hide_annots: Vec<String>,
    pub draw_annots: bool,
}
impl RenderSpec {
    pub fn new(page: u32, width: u32, height: u32) -> Self {
        Self {
            page,
            width,
            height,
            rotate: 0,
            crop: None,
            budget: None,
            hide_annots: vec![],
            draw_annots: true,
        }
    }
}

/// 24-bit BGR rows, top-down, each padded to 4 bytes (the pixel layout of a BMP file).
#[derive(Clone)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub data: Vec<u8>,
    pub complete: bool,
}
impl Bitmap {
    pub fn to_bmp(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(54 + self.data.len());
        v.extend_from_slice(b"BM");
        for x in [54 + self.data.len() as u32, 0, 54, 40, self.width] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v.extend_from_slice(&(-(self.height as i32)).to_le_bytes());
        v.extend_from_slice(&[1, 0, 24, 0]);
        v.extend_from_slice(&[0; 24]);
        v.extend_from_slice(&self.data);
        v
    }
    pub fn to_rgb(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity((self.width * self.height * 3) as usize);
        for row in self.data.chunks_exact(self.stride) {
            for p in row[..self.width as usize * 3].as_chunks::<3>().0 {
                out.extend_from_slice(&[p[2], p[1], p[0]]);
            }
        }
        out
    }
}

pub const MAX_PIXELS: u64 = 120_000_000;
const BGR: i32 = 2;
const ANNOT_FLAG: i32 = 0x01;
const HIDDEN: i32 = 2;
const WIDGET: i32 = 20;

/// Positional file reader with a small block cache; never holds the whole file in memory.
struct Source {
    file: File,
    len: u64,
    block: Vec<u8>,
    block_at: u64,
}
const BLOCK: usize = 64 * 1024;

fn read_at(f: &File, buf: &mut [u8], at: u64) -> std::io::Result<usize> {
    #[cfg(windows)]
    return std::os::windows::fs::FileExt::seek_read(f, buf, at);
    #[cfg(unix)]
    return std::os::unix::fs::FileExt::read_at(f, buf, at);
}
impl Source {
    fn read(&mut self, mut at: u64, mut out: &mut [u8]) -> bool {
        if at + out.len() as u64 > self.len {
            return false;
        }
        while !out.is_empty() {
            if out.len() >= BLOCK {
                match read_at(&self.file, out, at) {
                    Ok(n) if n > 0 => {
                        at += n as u64;
                        out = &mut out[n..];
                        continue;
                    }
                    _ => return false,
                }
            }
            let start = at - at % BLOCK as u64;
            if self.block_at != start || self.block.is_empty() {
                self.block.resize(BLOCK, 0);
                let mut have = 0;
                while have < BLOCK {
                    match read_at(&self.file, &mut self.block[have..], start + have as u64) {
                        Ok(0) => break,
                        Ok(n) => have += n,
                        Err(_) => {
                            self.block.clear();
                            return false;
                        }
                    }
                }
                self.block.truncate(have);
                self.block_at = start;
            }
            let off = (at - start) as usize;
            if off >= self.block.len() {
                return false;
            }
            let n = out.len().min(self.block.len() - off);
            out[..n].copy_from_slice(&self.block[off..off + n]);
            at += n as u64;
            out = &mut out[n..];
        }
        true
    }
}
unsafe extern "C" fn get_block(p: *mut c_void, pos: c_ulong, buf: *mut u8, size: c_ulong) -> i32 {
    let src = &mut *(p as *mut Source);
    src.read(
        pos as u64,
        std::slice::from_raw_parts_mut(buf, size as usize),
    ) as i32
}

struct Doc {
    ptr: Ptr,
    form: Ptr,
    // These must outlive `ptr`; PDFium keeps raw pointers to them.
    _form_info: Option<Box<FormFillInfo>>,
    _access: Option<Box<FileAccess>>,
    source: *mut Source,
    _mem: Option<Vec<u8>>,
    pages: u32,
}

struct OpenPage {
    doc: DocId,
    index: u32,
    ptr: Ptr,
    busy: bool,
}
const OPEN_PAGES: usize = 12;

pub(crate) struct Ctx {
    api: Api,
    docs: HashMap<DocId, Doc>,
    open: Vec<OpenPage>,
    queue: Arc<Queue>,
    current: u8,
    depth: u8,
}

struct PauseState<'a> {
    cancel: &'a AtomicBool,
    queue: &'a Queue,
    prio: u8,
    may_yield: bool,
    deadline: std::cell::Cell<Option<Instant>>,
}
unsafe extern "C" fn need_pause(p: *mut Pause) -> i32 {
    let s = &*((*p).user as *const PauseState);
    (s.cancel.load(Ordering::Relaxed)
        || (s.may_yield && s.queue.top() < s.prio)
        || s.deadline.get().is_some_and(|d| Instant::now() >= d)) as i32
}

impl Ctx {
    fn doc(&self, id: DocId) -> Result<&Doc> {
        self.docs.get(&id).ok_or(PdfError::Closed)
    }

    fn acquire(&mut self, id: DocId, index: u32) -> Result<Ptr> {
        let doc = self.doc(id)?;
        if index >= doc.pages {
            return Err(PdfError::BadPage(index + 1));
        }
        if let Some(i) = self
            .open
            .iter()
            .position(|p| p.doc == id && p.index == index && !p.busy)
        {
            let mut p = self.open.remove(i);
            p.busy = true;
            let ptr = p.ptr;
            self.open.push(p);
            return Ok(ptr);
        }
        let ptr = unsafe { (self.api.FPDF_LoadPage)(doc.ptr, index as i32) };
        if ptr.is_null() {
            return Err(PdfError::BadPage(index + 1));
        }
        while self.open.len() >= OPEN_PAGES {
            let Some(i) = self.open.iter().position(|p| !p.busy) else {
                break;
            };
            let old = self.open.remove(i);
            unsafe { (self.api.FPDF_ClosePage)(old.ptr) };
        }
        self.open.push(OpenPage {
            doc: id,
            index,
            ptr,
            busy: true,
        });
        Ok(ptr)
    }

    fn release(&mut self, ptr: Ptr) {
        if let Some(p) = self.open.iter_mut().find(|p| p.ptr == ptr) {
            p.busy = false;
        }
    }

    fn with_page<R>(
        &mut self,
        id: DocId,
        index: u32,
        f: impl FnOnce(&mut Self, Ptr) -> Result<R>,
    ) -> Result<R> {
        let p = self.acquire(id, index)?;
        let r = f(self, p);
        self.release(p);
        r
    }

    fn finish_open(&mut self, id: DocId, mut doc: Doc) -> Result<u32> {
        if doc.ptr.is_null() {
            let code = unsafe { (self.api.FPDF_GetLastError)() };
            free_source(doc.source);
            return Err(match code {
                4 => PdfError::PasswordRequired,
                5 => PdfError::UnsupportedSecurity,
                2 => PdfError::Io("access failed".into()),
                _ => PdfError::Damaged,
            });
        }
        let n = unsafe { (self.api.FPDF_GetPageCount)(doc.ptr) };
        if n <= 0 {
            unsafe { (self.api.FPDF_CloseDocument)(doc.ptr) };
            free_source(doc.source);
            return Err(PdfError::Damaged);
        }
        doc.pages = n as u32;
        self.docs.insert(id, doc);
        Ok(n as u32)
    }

    fn open_file(&mut self, id: DocId, path: &Path, password: Option<&str>) -> Result<u32> {
        let io = |e: std::io::Error| PdfError::Io(e.to_string());
        let file = File::open(path).map_err(io)?;
        let len = file.metadata().map_err(io)?.len();
        if len == 0 {
            return Err(PdfError::Damaged);
        }
        if len > u32::MAX as u64 {
            return Err(PdfError::Io("files over 4 GB are not supported".into()));
        }
        let source = Box::into_raw(Box::new(Source {
            file,
            len,
            block: vec![],
            block_at: 0,
        }));
        let mut access = Box::new(FileAccess {
            len: len as _,
            get_block,
            param: source as *mut c_void,
        });
        let pw = c_password(password)?;
        let ptr = unsafe {
            (self.api.FPDF_LoadCustomDocument)(
                &mut *access,
                pw.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            )
        };
        self.finish_open(
            id,
            Doc {
                ptr,
                form: std::ptr::null_mut(),
                _form_info: None,
                _access: Some(access),
                source,
                _mem: None,
                pages: 0,
            },
        )
    }

    fn open_mem(&mut self, id: DocId, data: Vec<u8>, password: Option<&str>) -> Result<u32> {
        let pw = c_password(password)?;
        let ptr = unsafe {
            (self.api.FPDF_LoadMemDocument64)(
                data.as_ptr() as _,
                data.len(),
                pw.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            )
        };
        self.finish_open(
            id,
            Doc {
                ptr,
                form: std::ptr::null_mut(),
                _form_info: None,
                _access: None,
                source: std::ptr::null_mut(),
                _mem: Some(data),
                pages: 0,
            },
        )
    }

    fn close(&mut self, id: DocId) {
        let Some(doc) = self.docs.remove(&id) else {
            return;
        };
        let api = &self.api;
        self.open.retain(|p| {
            if p.doc == id {
                unsafe { (api.FPDF_ClosePage)(p.ptr) };
            }
            p.doc != id
        });
        unsafe {
            if !doc.form.is_null() {
                (api.FPDFDOC_ExitFormFillEnvironment)(doc.form);
            }
            (api.FPDF_CloseDocument)(doc.ptr);
        }
        free_source(doc.source);
    }

    fn geometry(&mut self, id: DocId, index: u32) -> Result<PageGeom> {
        self.with_page(id, index, |c, p| {
            let mut r = RectF::default();
            unsafe {
                if (c.api.FPDF_GetPageBoundingBox)(p, &mut r) == 0 {
                    return Err(PdfError::BadPage(index + 1));
                }
                Ok(PageGeom {
                    bbox: [r.left, r.bottom, r.right, r.top],
                    rot: ((c.api.FPDFPage_GetRotation)(p) & 3) as u8,
                })
            }
        })
    }

    /// The form handle draws field values that have no stored appearance.
    fn form(&mut self, id: DocId) -> Ptr {
        let init = self.api.FPDFDOC_InitFormFillEnvironment;
        let Some(doc) = self.docs.get_mut(&id) else {
            return std::ptr::null_mut();
        };
        if doc._form_info.is_none() {
            let mut info = Box::new(FormFillInfo {
                version: 1,
                callbacks: [0; 40],
            });
            doc.form = unsafe { init(doc.ptr, &mut *info) };
            doc._form_info = Some(info);
        }
        doc.form
    }

    fn render(&mut self, id: DocId, spec: &RenderSpec, cancel: &AtomicBool) -> Result<Bitmap> {
        if cancel.load(Ordering::Relaxed) {
            return Err(PdfError::Cancelled);
        }
        let (w, h) = (spec.width.max(1), spec.height.max(1));
        if w as u64 * h as u64 > MAX_PIXELS {
            return Err(PdfError::TooLarge);
        }
        let started = Instant::now();
        let form = if spec.draw_annots {
            self.form(id)
        } else {
            std::ptr::null_mut()
        };
        let geom = if spec.crop.is_some() {
            Some(self.geometry(id, spec.page)?)
        } else {
            None
        };
        self.with_page(id, spec.page, |c, page| {
            let (sx, sy, sw, sh) = match (spec.crop, geom) {
                (Some(crop), Some(g)) => placement(g, crop, spec.rotate, w, h),
                _ => (0, 0, w as i32, h as i32),
            };
            let stride = (w as usize * 3 + 3) & !3;
            let mut data = vec![0xFFu8; stride * h as usize];
            let hidden = c.hide(page, &spec.hide_annots);
            let bmp = unsafe {
                (c.api.FPDFBitmap_CreateEx)(
                    w as i32,
                    h as i32,
                    BGR,
                    data.as_mut_ptr() as _,
                    stride as i32,
                )
            };
            if bmp.is_null() {
                return Err(PdfError::Engine("bitmap".into()));
            }
            let flags = if spec.draw_annots { ANNOT_FLAG } else { 0 };
            let queue = c.queue.clone();
            let state = PauseState {
                cancel,
                queue: &queue,
                prio: c.current,
                may_yield: c.depth < 2,
                deadline: std::cell::Cell::new(spec.budget.map(|b| started + b)),
            };
            let mut pause = Pause {
                version: 1,
                need_to_pause_now: need_pause,
                user: &state as *const _ as *mut c_void,
            };
            let rot = (spec.rotate & 3) as i32;
            let mut status = unsafe {
                (c.api.FPDF_RenderPageBitmap_Start)(
                    bmp, page, sx, sy, sw, sh, rot, flags, &mut pause,
                )
            };
            let mut outcome = Ok(true);
            while status == 1 {
                if cancel.load(Ordering::Relaxed) {
                    outcome = Err(PdfError::Cancelled);
                    break;
                }
                if state.deadline.get().is_some_and(|d| Instant::now() >= d) {
                    if data.iter().any(|v| *v != 0xFF) {
                        outcome = Ok(false);
                        break;
                    }
                    // An empty sheet is no preview, so drawing goes on until there is something to see.
                    state
                        .deadline
                        .set(Some(Instant::now() + Duration::from_millis(25)));
                }
                c.run_urgent();
                status = unsafe { (c.api.FPDF_RenderPage_Continue)(page, &mut pause) };
            }
            if status == 3 {
                outcome = Err(PdfError::Engine("render failed".into()));
            }
            for (i, flags) in hidden {
                c.set_flags(page, i, flags);
            }
            unsafe {
                (c.api.FPDF_RenderPage_Close)(page);
                if !form.is_null() && matches!(outcome, Ok(true)) {
                    (c.api.FPDF_FFLDraw)(form, bmp, page, sx, sy, sw, sh, rot, flags);
                }
                (c.api.FPDFBitmap_Destroy)(bmp);
            }
            outcome.map(|complete| Bitmap {
                width: w,
                height: h,
                stride,
                data,
                complete,
            })
        })
    }

    /// Hides annotations for one render and returns their previous flags.
    fn hide(&self, page: Ptr, names: &[String]) -> Vec<(i32, i32)> {
        let mut out = vec![];
        if names.is_empty() {
            return out;
        }
        for (i, a) in self.raw_annots(page, std::ptr::null_mut()) {
            if names.contains(&format!("#{i}")) || (!a.name.is_empty() && names.contains(&a.name)) {
                out.push((i, a.flags));
                self.set_flags(page, i, a.flags | HIDDEN);
            }
        }
        out
    }
    fn set_flags(&self, page: Ptr, index: i32, flags: i32) {
        unsafe {
            let an = (self.api.FPDFPage_GetAnnot)(page, index);
            if !an.is_null() {
                (self.api.FPDFAnnot_SetFlags)(an, flags);
                (self.api.FPDFPage_CloseAnnot)(an);
            }
        }
    }
    fn raw_annots(&self, page: Ptr, form: Ptr) -> Vec<(i32, AnnotInfo)> {
        let a = &self.api;
        let mut out = vec![];
        unsafe {
            for i in 0..(a.FPDFPage_GetAnnotCount)(page).min(20_000) {
                let an = (a.FPDFPage_GetAnnot)(page, i);
                if an.is_null() {
                    continue;
                }
                let get = |k: &std::ffi::CStr| {
                    utf16(|b, n| (a.FPDFAnnot_GetStringValue)(an, k.as_ptr(), b as _, n))
                };
                let mut r = RectF::default();
                (a.FPDFAnnot_GetRect)(an, &mut r);
                let subtype = (a.FPDFAnnot_GetSubtype)(an);
                let field = (subtype == WIDGET && !form.is_null()).then(|| FieldInfo {
                    name: utf16(|b, n| (a.FPDFAnnot_GetFormFieldName)(form, an, b, n)),
                    kind: (a.FPDFAnnot_GetFormFieldType)(form, an),
                    value: utf16(|b, n| (a.FPDFAnnot_GetFormFieldValue)(form, an, b, n)),
                    flags: (a.FPDFAnnot_GetFormFieldFlags)(form, an),
                    options: (0..(a.FPDFAnnot_GetOptionCount)(form, an).clamp(0, 2000))
                        .map(|k| utf16(|b, n| (a.FPDFAnnot_GetOptionLabel)(form, an, k, b, n)))
                        .collect(),
                    checked: (a.FPDFAnnot_IsChecked)(form, an) != 0,
                    export: utf16(|b, n| (a.FPDFAnnot_GetFormFieldExportValue)(form, an, b, n)),
                });
                let field = field.map(|mut f: FieldInfo| {
                    // Choices store a code; show the label that belongs to it.
                    if let Some(k) = (0..f.options.len())
                        .find(|k| (a.FPDFAnnot_IsOptionSelected)(form, an, *k as i32) != 0)
                    {
                        f.value = f.options[k].clone();
                    }
                    f
                });
                out.push((
                    i,
                    AnnotInfo {
                        index: i as u32,
                        name: get(c"NM"),
                        subtype,
                        contents: get(c"Contents"),
                        author: get(c"T"),
                        data: get(c"OfflinePDF"),
                        rect: [r.left, r.bottom, r.right, r.top],
                        flags: (a.FPDFAnnot_GetFlags)(an),
                        field,
                    },
                ));
                (a.FPDFPage_CloseAnnot)(an);
            }
        }
        out
    }

    /// Runs queued jobs that outrank the one in progress.
    fn run_urgent(&mut self) {
        let mine = self.current;
        while let Some(job) = self.queue.pop_above(mine) {
            self.exec(job);
        }
        self.current = mine;
    }

    fn exec(&mut self, job: Job) {
        let saved = self.current;
        self.current = job.prio;
        self.depth += 1;
        (job.run)(self);
        self.depth -= 1;
        self.current = saved;
    }

    fn text(&mut self, id: DocId, index: u32) -> Result<PageText> {
        self.with_page(id, index, |c, page| unsafe {
            let a = &c.api;
            let tp = (a.FPDFText_LoadPage)(page);
            if tp.is_null() {
                return Err(PdfError::BadPage(index + 1));
            }
            let n = (a.FPDFText_CountChars)(tp).max(0);
            let mut t = PageText::default();
            let mut high = 0u32;
            for i in 0..n {
                let u = (a.FPDFText_GetUnicode)(tp, i);
                let ch = match u {
                    0xD800..=0xDBFF => {
                        high = u;
                        continue;
                    }
                    0xDC00..=0xDFFF if high != 0 => {
                        char::from_u32(0x10000 + ((high - 0xD800) << 10) + (u - 0xDC00))
                    }
                    // PDFium reports a line-end hyphen as U+0002 or U+FFFE
                    2 | 0xFFFE => Some('-'),
                    13 => None,
                    _ => char::from_u32(u),
                };
                high = 0;
                let Some(ch) = ch.filter(|c| *c == '\n' || *c == '\t' || !c.is_control()) else {
                    continue;
                };
                let mut r = RectF::default();
                (a.FPDFText_GetLooseCharBox)(tp, i, &mut r);
                t.chars.push(ch);
                t.boxes.push([r.left, r.bottom, r.right, r.top]);
                t.sizes.push((a.FPDFText_GetFontSize)(tp, i) as f32);
                t.bold.push((a.FPDFText_GetFontWeight)(tp, i) >= 600);
            }
            (a.FPDFText_ClosePage)(tp);
            Ok(t)
        })
    }

    fn outline(&mut self, id: DocId) -> Result<Vec<OutlineItem>> {
        let doc = self.doc(id)?.ptr;
        let mut budget = 20_000;
        Ok(self.outline_level(doc, std::ptr::null_mut(), 0, &mut budget))
    }
    fn outline_level(
        &self,
        doc: Ptr,
        parent: Ptr,
        depth: u8,
        budget: &mut u32,
    ) -> Vec<OutlineItem> {
        let a = &self.api;
        let mut out = vec![];
        if depth > 24 {
            return out;
        }
        unsafe {
            let mut b = (a.FPDFBookmark_GetFirstChild)(doc, parent);
            while !b.is_null() && *budget > 0 {
                *budget -= 1;
                let title = utf16(|p, n| (a.FPDFBookmark_GetTitle)(b, p as _, n));
                let (page, uri) = self.target(
                    doc,
                    (a.FPDFBookmark_GetDest)(doc, b),
                    (a.FPDFBookmark_GetAction)(b),
                );
                out.push(OutlineItem {
                    title,
                    page,
                    uri,
                    children: self.outline_level(doc, b, depth + 1, budget),
                });
                b = (a.FPDFBookmark_GetNextSibling)(doc, b);
            }
        }
        out
    }
    unsafe fn target(&self, doc: Ptr, mut dest: Ptr, action: Ptr) -> (Option<u32>, Option<String>) {
        let a = &self.api;
        if dest.is_null() && !action.is_null() {
            match (a.FPDFAction_GetType)(action) {
                1 => dest = (a.FPDFAction_GetDest)(doc, action),
                3 => {
                    let mut buf = vec![
                            0u8;
                            ((a.FPDFAction_GetURIPath)(doc, action, std::ptr::null_mut(), 0)
                                as usize)
                                .min(65536)
                        ];
                    (a.FPDFAction_GetURIPath)(doc, action, buf.as_mut_ptr() as _, buf.len() as _);
                    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
                    return (
                        None,
                        Some(String::from_utf8_lossy(&buf[..end]).into_owned()),
                    );
                }
                _ => {}
            }
        }
        if dest.is_null() {
            return (None, None);
        }
        (
            u32::try_from((a.FPDFDest_GetDestPageIndex)(doc, dest)).ok(),
            None,
        )
    }

    fn links(&mut self, id: DocId, index: u32) -> Result<Vec<Link>> {
        let doc = self.doc(id)?.ptr;
        self.with_page(id, index, |c, page| unsafe {
            let a = &c.api;
            let (mut pos, mut link, mut out) = (0, std::ptr::null_mut(), vec![]);
            while (a.FPDFLink_Enumerate)(page, &mut pos, &mut link) != 0 && out.len() < 5000 {
                let mut r = RectF::default();
                (a.FPDFLink_GetAnnotRect)(link, &mut r);
                let (page, uri) = c.target(
                    doc,
                    (a.FPDFLink_GetDest)(doc, link),
                    (a.FPDFLink_GetAction)(link),
                );
                if page.is_some() || uri.is_some() {
                    out.push(Link {
                        rect: [r.left, r.bottom, r.right, r.top],
                        page,
                        uri,
                    });
                }
            }
            Ok(out)
        })
    }

    fn info(&mut self, id: DocId) -> Result<DocInfo> {
        let d = self.doc(id)?;
        let a = &self.api;
        unsafe {
            let mut version = 0;
            (a.FPDF_GetFileVersion)(d.ptr, &mut version);
            let mut meta = HashMap::new();
            for k in [
                "Title",
                "Author",
                "Subject",
                "Keywords",
                "Creator",
                "Producer",
                "CreationDate",
                "ModDate",
            ] {
                let key = CString::new(k).unwrap();
                let v = utf16(|b, n| (a.FPDF_GetMetaText)(d.ptr, key.as_ptr(), b as _, n));
                if !v.is_empty() {
                    meta.insert(k.to_string(), v);
                }
            }
            Ok(DocInfo {
                pages: d.pages,
                version,
                encrypted: (a.FPDF_GetSecurityHandlerRevision)(d.ptr) >= 0,
                permissions: (a.FPDF_GetDocPermissions)(d.ptr) as _,
                meta,
            })
        }
    }

    /// Writes PDFium's own (repaired) copy of the document.
    fn normalized(&mut self, id: DocId, remove_security: bool) -> Result<Vec<u8>> {
        unsafe extern "C" fn write(w: *mut FileWrite, data: *const c_void, n: c_ulong) -> i32 {
            (*w).out
                .extend_from_slice(std::slice::from_raw_parts(data as *const u8, n as usize));
            1
        }
        let mut w = FileWrite {
            version: 1,
            write_block: write,
            out: vec![],
        };
        let ok = unsafe {
            (self.api.FPDF_SaveAsCopy)(
                self.doc(id)?.ptr,
                &mut w,
                if remove_security { 3 } else { 2 },
            )
        };
        if ok == 0 {
            return Err(PdfError::Engine(
                "the document could not be rewritten".into(),
            ));
        }
        Ok(w.out)
    }
}

fn free_source(s: *mut Source) {
    if !s.is_null() {
        drop(unsafe { Box::from_raw(s) });
    }
}

fn c_password(p: Option<&str>) -> Result<Option<CString>> {
    p.map(|p| CString::new(p).map_err(|_| PdfError::PasswordRequired))
        .transpose()
}

/// Calls a PDFium "buffer, byte length" getter twice and decodes UTF-16LE.
fn utf16(f: impl Fn(*mut u16, c_ulong) -> c_ulong) -> String {
    let n = (f(std::ptr::null_mut(), 0) as usize).min(1 << 20);
    if n < 4 {
        return String::new();
    }
    let mut b = vec![0u16; n / 2];
    f(b.as_mut_ptr(), n as c_ulong);
    let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..end])
}

/// Where the whole page must be drawn so that `crop` exactly fills a w x h bitmap.
fn placement(g: PageGeom, crop: [f32; 4], extra: u8, w: u32, h: u32) -> (i32, i32, i32, i32) {
    let b = g.bbox;
    let (pw, ph) = (b[2] - b[0], b[3] - b[1]);
    // margins cut from left, top, right, bottom in unrotated view
    let m = [
        crop[0] - b[0],
        b[3] - crop[3],
        b[2] - crop[2],
        crop[1] - b[1],
    ];
    let r = ((g.rot + extra) & 3) as usize;
    let (left, top) = (m[(4 - r) % 4], m[(5 - r) % 4]);
    let (vw, vh, cw, ch) = if r.is_multiple_of(2) {
        (pw, ph, crop[2] - crop[0], crop[3] - crop[1])
    } else {
        (ph, pw, crop[3] - crop[1], crop[2] - crop[0])
    };
    // clamp so a tiny crop cannot request an enormous virtual page
    let (kx, ky) = (
        (w as f32 / cw.max(1.0)).min(200.0),
        (h as f32 / ch.max(1.0)).min(200.0),
    );
    (
        (-left * kx).round() as i32,
        (-top * ky).round() as i32,
        (vw * kx).round() as i32,
        (vh * ky).round() as i32,
    )
}

/// Cheap handle to the engine thread.
#[derive(Clone)]
pub struct Engine {
    queue: Arc<Queue>,
    next: Arc<AtomicU64>,
}

impl Engine {
    pub fn start(dll: &Path) -> Result<Engine> {
        let queue = Arc::new(Queue::default());
        let (tx, rx) = mpsc::channel();
        let (q, dll) = (queue.clone(), PathBuf::from(dll));
        std::thread::Builder::new()
            .name("pdfium".into())
            .stack_size(16 << 20)
            .spawn(move || {
                let api = match unsafe { Api::load(&dll) } {
                    Ok(a) => a,
                    Err(e) => return drop(tx.send(Err(PdfError::Engine(e.to_string())))),
                };
                unsafe { (api.FPDF_InitLibrary)() };
                let _ = tx.send(Ok(()));
                let mut ctx = Ctx {
                    api,
                    docs: HashMap::new(),
                    open: vec![],
                    queue: q.clone(),
                    current: u8::MAX,
                    depth: 0,
                };
                loop {
                    let job = q.pop_wait();
                    ctx.exec(job);
                }
            })
            .map_err(|e| PdfError::Engine(e.to_string()))?;
        rx.recv()
            .map_err(|_| PdfError::Engine("engine thread stopped".into()))??;
        Ok(Engine {
            queue,
            next: Arc::new(AtomicU64::new(1)),
        })
    }

    fn submit<R: Send + 'static>(
        &self,
        prio: u8,
        f: impl FnOnce(&mut Ctx) -> R + Send + 'static,
    ) -> mpsc::Receiver<R> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.queue
            .push(prio, Box::new(move |c| drop(tx.send(f(c)))));
        rx
    }
    fn call<R: Send + 'static>(
        &self,
        prio: u8,
        f: impl FnOnce(&mut Ctx) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        self.submit(prio, f)
            .recv()
            .unwrap_or_else(|_| Err(PdfError::Engine("engine thread stopped".into())))
    }

    pub fn open_file(&self, path: &Path, password: Option<&str>) -> Result<(DocId, u32)> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (path, pw) = (path.to_owned(), password.map(str::to_owned));
        self.call(prio::PREVIEW, move |c| {
            c.open_file(id, &path, pw.as_deref())
        })
        .map(|n| (id, n))
    }
    pub fn open_bytes(&self, data: Vec<u8>, password: Option<&str>) -> Result<(DocId, u32)> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let pw = password.map(str::to_owned);
        self.call(prio::PREVIEW, move |c| c.open_mem(id, data, pw.as_deref()))
            .map(|n| (id, n))
    }
    /// Draws a page on a Windows printer. `dc` is the printer's device context, `area` its place in device pixels.
    #[cfg(windows)]
    pub fn print_page(
        &self,
        id: DocId,
        page: u32,
        dc: isize,
        area: [i32; 4],
        turn: u8,
        gray: bool,
    ) -> Result<()> {
        self.call(prio::INTERACTIVE, move |c| {
            c.with_page(id, page, |c, p| {
                const ANNOT: i32 = 1;
                const GRAY: i32 = 8;
                const PRINTING: i32 = 0x800;
                let flags = ANNOT | PRINTING | if gray { GRAY } else { 0 };
                let [x, y, w, h] = area;
                unsafe { (c.api.FPDF_RenderPage)(dc as Ptr, p, x, y, w, h, turn as i32, flags) };
                Ok(())
            })
        })
    }
    /// The bytes of an open document, read through its own handle, so they are what the viewer shows even if the
    /// file was moved. The second value is the file's size and change time in milliseconds.
    #[allow(clippy::type_complexity)]
    pub fn bytes(&self, id: DocId) -> Result<(Vec<u8>, Option<(u64, i64)>)> {
        self.call(prio::INTERACTIVE, move |c| {
            let s = c.doc(id)?.source;
            if s.is_null() {
                return Err(PdfError::Engine("this document has no file".into()));
            }
            let s = unsafe { &mut *s };
            let io = |e: std::io::Error| PdfError::Io(e.to_string());
            let m = s.file.metadata().map_err(io)?;
            let time = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            let mut v = vec![0; m.len() as usize];
            let mut at = 0;
            while at < v.len() {
                match read_at(&s.file, &mut v[at..], at as u64).map_err(io)? {
                    0 => return Err(PdfError::Io("the file became shorter".into())),
                    n => at += n,
                }
            }
            Ok((v, Some((m.len(), time.map_or(0, |d| d.as_millis() as i64)))))
        })
    }
    /// Returns immediately; the file handle is released once queued work is done.
    pub fn close(&self, id: DocId) {
        drop(self.submit(prio::CLOSE, move |c| c.close(id)));
    }
    pub fn close_wait(&self, id: DocId) {
        let _ = self.submit(prio::CLOSE, move |c| c.close(id)).recv();
    }
    pub fn geometry(&self, id: DocId, page: u32, prio: u8) -> Result<PageGeom> {
        self.call(prio, move |c| c.geometry(id, page))
    }
    /// Displayed sizes (after page rotation) without parsing page contents.
    pub fn sizes(&self, id: DocId, from: u32, to: u32, prio: u8) -> Result<Vec<[f32; 2]>> {
        self.call(prio, move |c| {
            let d = c.doc(id)?;
            Ok((from..to.min(d.pages))
                .map(|i| {
                    let mut s = SizeF::default();
                    unsafe { (c.api.FPDF_GetPageSizeByIndexF)(d.ptr, i as i32, &mut s) };
                    if s.width > 0.0 && s.height > 0.0 {
                        [s.width, s.height]
                    } else {
                        [612.0, 792.0]
                    }
                })
                .collect())
        })
    }
    pub fn render(
        &self,
        id: DocId,
        spec: RenderSpec,
        prio: u8,
        cancel: Arc<AtomicBool>,
    ) -> Result<Bitmap> {
        self.call(prio, move |c| c.render(id, &spec, &cancel))
    }
    pub fn text(&self, id: DocId, page: u32, prio: u8) -> Result<PageText> {
        self.call(prio, move |c| c.text(id, page))
    }
    pub fn outline(&self, id: DocId) -> Result<Vec<OutlineItem>> {
        self.call(prio::INTERACTIVE, move |c| c.outline(id))
    }
    pub fn links(&self, id: DocId, page: u32) -> Result<Vec<Link>> {
        self.call(prio::NEARBY, move |c| c.links(id, page))
    }
    pub fn annots(&self, id: DocId, page: u32) -> Result<Vec<AnnotInfo>> {
        self.call(prio::NEARBY, move |c| {
            let form = c.form(id);
            c.with_page(id, page, |c, p| {
                // Without a page view, PDFium reports every checkbox as empty and unnamed.
                if !form.is_null() {
                    unsafe { (c.api.FORM_OnAfterLoadPage)(p, form) };
                }
                let v = c.raw_annots(p, form).into_iter().map(|a| a.1).collect();
                if !form.is_null() {
                    unsafe { (c.api.FORM_OnBeforeClosePage)(p, form) };
                }
                Ok(v)
            })
        })
    }
    /// 0 no form, 1 ordinary form, 2 XFA only, 3 XFA with an ordinary form beside it
    pub fn form_type(&self, id: DocId) -> Result<i32> {
        self.call(prio::BACKGROUND, move |c| {
            Ok(unsafe { (c.api.FPDF_GetFormType)(c.doc(id)?.ptr) })
        })
    }
    pub fn info(&self, id: DocId) -> Result<DocInfo> {
        self.call(prio::INTERACTIVE, move |c| c.info(id))
    }
    pub fn normalized(&self, id: DocId, remove_security: bool) -> Result<Vec<u8>> {
        self.call(prio::INTERACTIVE, move |c| {
            c.normalized(id, remove_security)
        })
    }
}
