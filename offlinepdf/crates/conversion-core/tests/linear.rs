//! Fast web view copies, made with the qpdf that ships with the app.
mod common;
use common::*;
use document_core::edit::Session;
use document_editor::{build, Options, Protection, SourceFile};

struct NoHost;
impl document_editor::Host for NoHost {
    fn repaired(&self, _: usize) -> std::result::Result<Vec<u8>, String> {
        Err("no".into())
    }
    fn image(&self, _: &str) -> std::result::Result<Vec<u8>, String> {
        Err("no".into())
    }
}
fn exe() -> PathBuf {
    std::path::absolute(root().join("offlinepdf/src-tauri/native/qpdf/qpdf.exe")).unwrap()
}
fn fixture(n: &str) -> Vec<u8> {
    std::fs::read(root().join("benchmark/fixtures").join(n)).unwrap()
}
fn go(b: &[u8], pw: Option<&str>) -> Result<Vec<u8>> {
    let h = host(false);
    let r = linear::linearize(&exe(), b, pw, &h.dir, &AtomicBool::new(false));
    std::fs::remove_dir_all(&h.dir).unwrap();
    r
}
fn protected(b: Vec<u8>, count: u32, user: &str, owner: &str) -> Vec<u8> {
    let o = Options {
        protection: Protection::Set {
            user: user.into(),
            owner: owner.into(),
            permissions: 0xffff_f2c0,
            key: [7; 32],
        },
        now: "D:20260101120000Z".into(),
        ..Default::default()
    };
    let src = vec![SourceFile {
        bytes: b,
        password: None,
        count,
    }];
    build(src, Session::new(count).state(), &o, &NoHost).unwrap()
}
fn text(b: Vec<u8>, pw: Option<&str>, page: u32) -> (u32, String) {
    let e = engine();
    let (id, n) = e.open_bytes(b, pw).unwrap();
    let t = e.text(id, page, prio::VISIBLE).unwrap().string();
    e.close(id);
    (n, t)
}

#[test]
fn pages_and_text_stay_and_the_file_starts_with_its_length() {
    for (n, count) in [("11_text_100p.pdf", 100), ("16_scanned_300dpi.pdf", 8)] {
        let b = fixture(n);
        assert!(!pdf_inspect::fast_view(&b), "{n}");
        let mut out = go(&b, None).unwrap();
        assert!(pdf_inspect::fast_view(&out), "{n}");
        assert_eq!(text(out.clone(), None, count - 1), text(b, None, count - 1));
        out.extend(b"\n% added later");
        assert!(
            !pdf_inspect::fast_view(&out),
            "a file that grew is no longer fast"
        );
    }
}
#[test]
fn passwords_and_limits_stay() {
    let b = protected(fixture("11_text_100p.pdf"), 100, "geheim äöü தமிழ்", "owner");
    let out = go(&b, Some("geheim äöü தமிழ்")).unwrap();
    assert!(pdf_inspect::fast_view(&out));
    assert!(!out.windows(9).any(|w| w == b"Chapter 1"));
    let e = engine();
    assert!(e.open_bytes(out.clone(), None).is_err());
    assert_eq!(text(out.clone(), Some("geheim äöü தமிழ்"), 5).0, 100);
    let ask = |b: Vec<u8>| {
        let (id, _) = e.open_bytes(b, Some("geheim äöü தமிழ்")).unwrap();
        let i = e.info(id).unwrap();
        e.close(id);
        (i.encrypted, i.permissions)
    };
    assert_eq!(ask(out), ask(b.clone()));
    // Without the password nothing is written.
    assert!(go(&b, Some("wrong")).is_err());
    assert!(go(&b, None).is_err());
}
#[test]
fn limits_without_an_opening_password_stay() {
    let b = protected(fixture("11_text_100p.pdf"), 100, "", "owner");
    let out = go(&b, None).unwrap();
    assert_eq!(text(out, None, 0).0, 100);
}
#[test]
fn nonsense_and_stops_end_cleanly() {
    assert!(go(b"%PDF-1.7 nothing", None).is_err());
    let h = host(false);
    let r = linear::linearize(
        &exe(),
        &fixture("03_huge_110mb.pdf"),
        None,
        &h.dir,
        &AtomicBool::new(true),
    );
    assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
    std::fs::remove_dir_all(&h.dir).unwrap();
}
