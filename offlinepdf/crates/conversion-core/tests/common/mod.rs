//! Shared by the test files.
#![allow(dead_code, unused_imports)]
pub use conversion_core::*;
pub use document_core::kind::{detect, Kind};
pub use pdf_engine::{prio, Engine, RenderSpec};
pub use std::path::{Path, PathBuf};
pub use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
pub use std::sync::{Mutex, OnceLock};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}
pub fn engine() -> Engine {
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(|| Engine::start(&root().join("offlinepdf/src-tauri/native/pdfium.dll")).unwrap())
        .clone()
}
pub struct Test {
    pub out: Mutex<Vec<(String, String, Vec<u8>)>>,
    pub printed: Mutex<String>,
    pub office: bool,
    pub dir: PathBuf,
}
impl Host for Test {
    fn engine(&self) -> Result<Engine> {
        Ok(engine())
    }
    /// The app prints with the browser engine; here only the page handed to it is looked at.
    fn print(&self, html: &str, _: Paper, _: &AtomicBool) -> Result<Vec<u8>> {
        *self.printed.lock().unwrap() = html.into();
        Err("printed".into())
    }
    fn office(&self) -> Option<PathBuf> {
        self.office.then(|| {
            office::find(Some(&root().join(".dev/engines/libreoffice")))
                .expect("run scripts/get-libreoffice.ps1")
        })
    }
    fn office_profile(&self) -> PathBuf {
        // One per test thread, kept for the next run.
        thread_local!(static ME: String = std::thread::current().name().unwrap_or("x").replace(':', "-"));
        root()
            .join(".dev/tmp/office-profiles")
            .join(ME.with(|m| m.clone()))
    }
    fn tesseract(&self) -> Option<PathBuf> {
        ocr_core::find_tesseract(Some(
            &std::path::absolute(root().join(".dev/engines/tesseract")).unwrap(),
        ))
    }
    fn now(&self) -> String {
        "D:20260101120000Z".into()
    }
    fn temp(&self) -> PathBuf {
        self.dir.clone()
    }
    fn emit(&self, part: &str, ext: &str, b: &[u8]) -> Result<()> {
        self.out
            .lock()
            .unwrap()
            .push((part.into(), ext.into(), b.into()));
        Ok(())
    }
    fn progress(&self, _: usize, _: usize) {}
}
pub fn host(office: bool) -> Test {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ofpdf conv {} {}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Test {
        out: Default::default(),
        printed: Default::default(),
        office,
        dir,
    }
}
impl Drop for Test {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
pub fn sample(n: &str) -> PathBuf {
    let p = root().join("benchmark/fixtures");
    if n.starts_with(|c: char| c.is_ascii_digit()) {
        p.join(n)
    } else {
        p.join("convert").join(n)
    }
}
pub type Out = Vec<(String, String, Vec<u8>)>;
pub fn run(n: &str, to: &str, office: bool, s: Settings) -> std::result::Result<Out, String> {
    let (h, path) = (host(office), sample(n));
    let b = std::fs::read(&path)
        .unwrap_or_else(|_| panic!("{n} is missing: node scripts/make-samples.mjs"));
    let kind = detect(&b[..b.len().min(8192)], n.rsplit('.').next().unwrap());
    let r = convert(
        &Job {
            path: &path,
            kind,
            to,
            password: None,
            settings: &s,
            stop: &AtomicBool::new(false),
        },
        &h,
    );
    let page = h.printed.lock().unwrap().clone();
    match r {
        Err(e) if e.to_string() == "printed" => {
            Ok(vec![("printed".into(), "html".into(), page.into_bytes())])
        }
        Err(e) => Err(e.to_string()),
        Ok(()) => Ok(std::mem::take(&mut h.out.lock().unwrap())),
    }
}
pub fn one(n: &str, to: &str, office: bool) -> Vec<u8> {
    let mut v =
        run(n, to, office, Settings::default()).unwrap_or_else(|e| panic!("{n} to {to}: {e}"));
    assert_eq!(v.len(), 1, "{n} to {to}");
    v.remove(0).2
}
pub fn text(n: &str, to: &str, office: bool) -> String {
    String::from_utf8(one(n, to, office)).unwrap()
}
pub fn has(t: &str, words: &[&str], what: &str) {
    for w in words {
        assert!(
            t.contains(w),
            "{what}: {w:?} is missing in {}",
            t.chars().take(9000).collect::<String>()
        );
    }
}
/// Page count and the text of all pages.
pub fn pdf(b: Vec<u8>) -> (u32, String) {
    let e = engine();
    let (id, n) = e.open_bytes(b, None).unwrap();
    let t = (0..n)
        .map(|p| e.text(id, p, prio::BACKGROUND).unwrap().string())
        .collect();
    e.close(id);
    (n, t)
}
pub fn pixel(b: &[u8], x: f32, y: f32) -> [u8; 3] {
    let e = engine();
    let (id, _) = e.open_bytes(b.to_vec(), None).unwrap();
    let r = e
        .render(
            id,
            RenderSpec::new(0, 400, 400),
            prio::BACKGROUND,
            Default::default(),
        )
        .unwrap()
        .to_rgb();
    e.close(id);
    let i = ((y * 400.0) as usize * 400 + (x * 400.0) as usize) * 3;
    [r[i], r[i + 1], r[i + 2]]
}
