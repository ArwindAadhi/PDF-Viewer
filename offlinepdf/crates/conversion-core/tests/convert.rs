//! Converts real sample files and opens every result again. Samples: `node scripts/make-samples.mjs`.
use conversion_core::*;
use document_core::kind::{detect, Kind};
use pdf_engine::{prio, Engine, RenderSpec};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}
fn engine() -> Engine {
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(|| Engine::start(&root().join("offlinepdf/src-tauri/native/pdfium.dll")).unwrap())
        .clone()
}
struct Test {
    out: Mutex<Vec<(String, String, Vec<u8>)>>,
    printed: Mutex<String>,
    office: bool,
    dir: PathBuf,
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
fn host(office: bool) -> Test {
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
fn sample(n: &str) -> PathBuf {
    let p = root().join("benchmark/fixtures");
    if n.starts_with(|c: char| c.is_ascii_digit()) {
        p.join(n)
    } else {
        p.join("convert").join(n)
    }
}
type Out = Vec<(String, String, Vec<u8>)>;
fn run(n: &str, to: &str, office: bool, s: Settings) -> std::result::Result<Out, String> {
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
fn one(n: &str, to: &str, office: bool) -> Vec<u8> {
    let mut v =
        run(n, to, office, Settings::default()).unwrap_or_else(|e| panic!("{n} to {to}: {e}"));
    assert_eq!(v.len(), 1, "{n} to {to}");
    v.remove(0).2
}
fn text(n: &str, to: &str, office: bool) -> String {
    String::from_utf8(one(n, to, office)).unwrap()
}
fn has(t: &str, words: &[&str], what: &str) {
    for w in words {
        assert!(
            t.contains(w),
            "{what}: {w:?} is missing in {}",
            t.chars().take(9000).collect::<String>()
        );
    }
}
/// Page count and the text of all pages.
fn pdf(b: Vec<u8>) -> (u32, String) {
    let e = engine();
    let (id, n) = e.open_bytes(b, None).unwrap();
    let t = (0..n)
        .map(|p| e.text(id, p, prio::BACKGROUND).unwrap().string())
        .collect();
    e.close(id);
    (n, t)
}
fn pixel(b: &[u8], x: f32, y: f32) -> [u8; 3] {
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
const WORDS: [&str; 7] = [
    "Sample report",
    "bold",
    "Grüße",
    "தமிழ்",
    "你好",
    "Inner point",
    "Apples",
];

#[test]
fn pdf_to_pictures() {
    let s = Settings {
        pages: "2, 5-6".into(),
        dpi: 72,
        ..Default::default()
    };
    for (to, f) in [
        ("jpg", image::ImageFormat::Jpeg),
        ("png", image::ImageFormat::Png),
        ("webp", image::ImageFormat::WebP),
    ] {
        let v = run("11_text_100p.pdf", to, false, s.clone()).unwrap();
        assert_eq!(
            v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
            ["page 2", "page 5", "page 6"]
        );
        for x in &v {
            let im = image::load_from_memory_with_format(&x.2, f).unwrap();
            assert_eq!((im.width(), im.height()), (595, 842), "{to}");
            let dark = im.to_luma8().pixels().filter(|p| p[0] < 128).count();
            assert!(dark > 2000, "{to} is blank: {dark}");
        }
        assert_ne!(v[0].2, v[1].2);
    }
    let v = run("11_text_100p.pdf", "tiff", false, s).unwrap();
    let mut d = tiff::decoder::Decoder::new(std::io::Cursor::new(&v[0].2)).unwrap();
    let mut n = 1;
    while d.more_images() {
        d.next_image().unwrap();
        n += 1;
    }
    assert_eq!((n, d.dimensions().unwrap()), (3, (595, 842)));
    assert_eq!(images::load(&v[0].2, Kind::Tiff).unwrap().len(), 3);
    assert!(run(
        "11_text_100p.pdf",
        "png",
        false,
        Settings {
            pages: "101".into(),
            ..Default::default()
        }
    )
    .unwrap_err()
    .contains("101"));
}
#[test]
fn pdf_to_text_formats() {
    let s = |look| Settings {
        pages: "3-4".into(),
        look,
        dpi: 72,
        ..Default::default()
    };
    let t = String::from_utf8(
        run("11_text_100p.pdf", "txt", false, s(true))
            .unwrap()
            .remove(0)
            .2,
    )
    .unwrap();
    has(&t, &["Chapter 3", "Chapter 4", "uniqueword4"], "txt");
    assert!(!t.contains("Chapter 5"));
    let look = String::from_utf8(
        run("11_text_100p.pdf", "html", false, s(true))
            .unwrap()
            .remove(0)
            .2,
    )
    .unwrap();
    has(
        &look,
        &["data:image/", "Chapter 3</text>", "id=\"page-4\""],
        "html, look",
    );
    let flow = String::from_utf8(
        run("11_text_100p.pdf", "html", false, s(false))
            .unwrap()
            .remove(0)
            .2,
    )
    .unwrap();
    has(&flow, &["<h1>Chapter 3</h1>", "uniqueword4"], "html, flow");
    // Seven paragraphs and the last line, not one per line of text
    assert!(
        flow.matches("<p>").count() <= 22,
        "{}",
        flow.matches("<p>").count()
    );
    let e = run(
        "04_scanned_image_only.pdf",
        "txt",
        false,
        Settings::default(),
    )
    .unwrap_err();
    assert!(e.contains("OCR"), "{e}");
}
#[test]
fn pdf_to_word_and_back() {
    let v = run(
        "11_text_100p.pdf",
        "docx",
        false,
        Settings {
            pages: "1-3".into(),
            ..Default::default()
        },
    )
    .unwrap()
    .remove(0)
    .2;
    let p = std::env::temp_dir().join(format!("ofpdf-rt-{}.docx", std::process::id()));
    std::fs::write(&p, v).unwrap();
    let h = host(true);
    let s = Settings::default();
    let r = convert(
        &Job {
            path: &p,
            kind: Kind::Docx,
            to: "pdf",
            password: None,
            settings: &s,
            stop: &AtomicBool::new(false),
        },
        &h,
    );
    std::fs::remove_file(&p).unwrap();
    r.unwrap();
    let (n, t) = pdf(h.out.lock().unwrap().remove(0).2);
    has(
        &t,
        &["Chapter 1", "Chapter 3", "uniqueword2"],
        "docx round trip",
    );
    assert!((3..=6).contains(&n), "{n} pages");
}
#[test]
fn table_in_a_pdf_to_excel() {
    let b = one("book.xlsx", "pdf", true);
    let p = std::env::temp_dir().join(format!("ofpdf-tab-{}.pdf", std::process::id()));
    std::fs::write(&p, b).unwrap();
    let h = host(false);
    let r = convert(
        &Job {
            path: &p,
            kind: Kind::Pdf,
            to: "xlsx",
            password: None,
            settings: &Settings::default(),
            stop: &AtomicBool::new(false),
        },
        &h,
    );
    std::fs::remove_file(&p).unwrap();
    r.unwrap();
    use calamine::Reader;
    let mut w = calamine::open_workbook_auto_from_rs(std::io::Cursor::new(
        h.out.lock().unwrap().remove(0).2,
    ))
    .unwrap();
    let r = w.worksheet_range_at(0).unwrap().unwrap();
    let v: Vec<Vec<String>> = r
        .rows()
        .map(|r| r.iter().map(|c| c.to_string()).collect())
        .collect();
    assert_eq!(
        v[1..4],
        [
            ["Region", "Amount", "Day"],
            ["Nord, Süd", "1250.5", "2026-03-09"],
            ["Total", "2501", ""]
        ]
    );
}
#[test]
fn pictures() {
    for to in ["png", "jpg", "webp", "tiff", "bmp"] {
        let v = one("picture.png", to, false);
        let k = Kind::from_ext(to);
        let im = images::load(&v, k).unwrap().remove(0).to_rgba8();
        assert_eq!(im.dimensions(), (120, 80), "{to}");
        let near =
            |p: &image::Rgba<u8>, q: [i32; 3]| (0..3).all(|i| (p[i] as i32 - q[i]).abs() < 14);
        assert!(
            near(im.get_pixel(20, 40), [220, 30, 30]) && near(im.get_pixel(60, 40), [30, 160, 60]),
            "{to}: colors {:?}",
            im.get_pixel(20, 40)
        );
        match to {
            "png" | "webp" => assert_eq!(im.get_pixel(100, 40)[3], 0, "{to} keeps transparency"),
            _ => assert!(
                near(im.get_pixel(100, 40), [255, 255, 255]),
                "{to} has white instead of transparency"
            ),
        }
    }
    let small = run(
        "picture.png",
        "jpg",
        false,
        Settings {
            max_side: 60,
            gray: true,
            ..Default::default()
        },
    )
    .unwrap()
    .remove(0)
    .2;
    let im = image::load_from_memory(&small).unwrap();
    assert_eq!(
        (im.width(), im.height(), im.color()),
        (60, 40, image::ColorType::L8)
    );
    let gray = Settings {
        gray: true,
        quality: 60,
        ..Default::default()
    };
    let b = run("picture.png", "pdf", false, gray).unwrap().remove(0).2;
    let p = pixel(&b, 0.15, 0.5);
    assert!(
        p[0] == p[1] && (60..110).contains(&p[0]),
        "gray page: {p:?}"
    );
    let b = one("picture.png", "pdf", false);
    assert_eq!(
        [
            pixel(&b, 0.15, 0.5)[0] > 200,
            pixel(&b, 0.85, 0.5) == [255; 3]
        ],
        [true, true]
    );
}
#[test]
fn several_pictures_become_one_pdf() {
    let h = host(false);
    let v = vec![
        (sample("picture.png"), Kind::Png),
        (sample("drawing.svg"), Kind::Svg),
        (sample("picture.png"), Kind::Png),
    ];
    pictures_to_pdf(
        &v,
        &Settings {
            paper: "a4".into(),
            ..Default::default()
        },
        &h,
        &AtomicBool::new(false),
    )
    .unwrap();
    let b = h.out.lock().unwrap().remove(0).2;
    let e = engine();
    let (id, n) = e.open_bytes(b, None).unwrap();
    let z = e.sizes(id, 0, 1, prio::BACKGROUND).unwrap()[0];
    assert_eq!((n, z[0].round(), z[1].round()), (3, 842.0, 595.0));
    assert_eq!(
        e.outline(id)
            .unwrap()
            .iter()
            .map(|o| o.title.as_str())
            .collect::<Vec<_>>(),
        ["picture", "drawing", "picture"]
    );
    e.close(id);
}
#[test]
fn drawings() {
    let im = images::load(
        &run(
            "drawing.svg",
            "png",
            false,
            Settings {
                dpi: 192,
                ..Default::default()
            },
        )
        .unwrap()
        .remove(0)
        .2,
        Kind::Png,
    )
    .unwrap()
    .remove(0)
    .to_rgba8();
    assert_eq!(
        (
            im.dimensions(),
            im.get_pixel(50, 50).0,
            im.get_pixel(380, 180).0[3]
        ),
        ((384, 192), [10, 80, 200, 255], 0)
    );
    let b = one("drawing.svg", "pdf", false);
    assert!(pdf(b).1.contains("Vector"), "text stays text");
}
#[test]
fn word_without_libreoffice() {
    let h = text("report.docx", "html", false);
    has(&h, &WORDS, "docx html");
    has(
        &h,
        &[
            "<h1",
            "<h2",
            "<ul>",
            "<ol>",
            "<strong>bold</strong>",
            "<em>italic</em>",
            "colspan=\"2\"",
            "href=\"https://example.com/\"",
            "data:image/png;base64,",
        ],
        "docx html",
    );
    assert_eq!(
        [
            h.matches("<ul>").count(),
            h.matches("</ul>").count(),
            h.matches("<li").count(),
            h.matches("</li>").count()
        ],
        [2, 2, 5, 5],
        "{h}"
    );
    let t = text("report.docx", "txt", false);
    has(&t, &WORDS, "docx txt");
    has(
        &t,
        &[
            "- First point",
            "  - Inner point",
            "1. Step one",
            "2. Step two",
            "Item\tPrice",
        ],
        "docx txt",
    );
    has(
        &text("report.docx", "pdf", false),
        &WORDS,
        "docx page for printing",
    );
}
#[test]
fn spreadsheets_without_libreoffice() {
    for f in ["book.xlsx", "book.xls", "book.ods"] {
        let v = run(f, "csv", false, Settings::default()).unwrap();
        assert_eq!(
            v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
            ["Sales", "Second"],
            "{f}: the hidden sheet stays out"
        );
        assert_eq!(
            String::from_utf8(v[0].2.clone()).unwrap(),
            "\u{feff}Region,Amount,Day\r\n\"Nord, Süd\",1250.5,2026-03-09\r\nTotal,2501,\r\n",
            "{f}"
        );
        has(
            &text(f, "pdf", false),
            &["<td>Nord, Süd</td>", "1250.5</td>", "Other sheet"],
            f,
        );
    }
    has(
        &text("book.xlsx", "html", false),
        &["<td>Region</td>"],
        "xlsx html",
    );
    for f in ["book.xls", "book.ods", "table.csv"] {
        use calamine::Reader;
        let mut w =
            calamine::open_workbook_auto_from_rs(std::io::Cursor::new(one(f, "xlsx", false)))
                .unwrap();
        let r = w.worksheet_range_at(0).unwrap().unwrap();
        assert!(
            matches!(r.get_value((1, 1)), Some(calamine::Data::Float(v)) if *v == 1250.5),
            "{f}"
        );
    }
}
#[test]
fn text_formats() {
    has(
        &text("plain.txt", "html", false),
        &["Grüße aus Köln", "\tindented", "Second page"],
        "txt html",
    );
    assert!(text("plain.txt", "txt", false).starts_with("First line: Grüße"));
    has(
        &text("notes.md", "html", false),
        &[
            "<h1>Notes</h1>",
            "<strong>bold</strong>",
            "<del>gone</del>",
            "<table>",
            "checkbox",
        ],
        "md html",
    );
    has(
        &text("notes.md", "txt", false),
        &["Some bold and soft words", "A\tB", "code  line"],
        "md txt",
    );
    has(
        &text("notes.md", "pdf", false),
        &["data:image/png;base64,"],
        "md for printing",
    );
    let t = text("page.html", "txt", false);
    has(&t, &WORDS, "html txt");
    assert!(!t.contains("SCRIPT"));
    has(&text("report.epub", "txt", false), &WORDS, "epub txt");
    has(
        &text("report.epub", "pdf", false),
        &WORDS,
        "epub for printing",
    );
}
fn office_pdf(f: &str, pages: std::ops::RangeInclusive<u32>, words: &[&str]) {
    let (n, t) = pdf(one(f, "pdf", true));
    assert!(pages.contains(&n), "{f}: {n} pages");
    // PDF text can hold shaped letters in another order, so only simple words are compared.
    has(&t, words, f);
}
#[test]
fn office_documents_to_pdf() {
    office_pdf(
        "report.docx",
        2..=3,
        &["Sample report", "bold", "Apples", "Last page"],
    );
    office_pdf("book.xlsx", 2..=2, &["Nord, Süd", "Other sheet"]);
    office_pdf("slides.pptx", 2..=2, &["First slide", "Second slide"]);
}
#[test]
fn old_office_documents_to_pdf() {
    office_pdf(
        "report.doc",
        2..=3,
        &["Sample report", "Apples", "Last page"],
    );
    office_pdf("book.xls", 2..=2, &["Nord, Süd"]);
    office_pdf("slides.ppt", 2..=2, &["First slide", "Second slide"]);
}
#[test]
fn open_document_formats_to_pdf() {
    office_pdf(
        "report.odt",
        2..=3,
        &["Sample report", "Apples", "Last page"],
    );
    office_pdf("book.ods", 2..=2, &["Nord, Süd"]);
    office_pdf("slides.odp", 2..=2, &["First slide", "Second slide"]);
    office_pdf(
        "report.rtf",
        2..=3,
        &["Sample report", "Apples", "Last page"],
    );
}
#[test]
fn office_to_office() {
    for f in ["report.doc", "report.odt", "report.rtf"] {
        assert_eq!(&one(f, "docx", true)[..2], b"PK");
        has(
            &text(f, "txt", true),
            &["Sample report", "Grüße", "Apples"],
            f,
        );
    }
    for f in ["book.xls", "book.ods"] {
        assert_eq!(&one(f, "xlsx", true)[..2], b"PK");
    }
}
#[test]
fn slides_to_pictures() {
    for f in ["slides.pptx", "slides.odp"] {
        let v = run(
            f,
            "png",
            true,
            Settings {
                dpi: 50,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
            ["page 1", "page 2"],
            "{f}"
        );
    }
    assert!(
        run("slides.pptx", "png", false, Settings::default()).is_err(),
        "needs LibreOffice"
    );
}
#[test]
fn stopping_and_broken_files() {
    let h = host(true);
    let stop = AtomicBool::new(false);
    let t = std::time::Instant::now();
    let (s, p) = (Settings::default(), sample("report.docx"));
    let r = std::thread::scope(|x| {
        let r = x.spawn(|| {
            convert(
                &Job {
                    path: &p,
                    kind: Kind::Docx,
                    to: "pdf",
                    password: None,
                    settings: &s,
                    stop: &stop,
                },
                &h,
            )
        });
        std::thread::sleep(std::time::Duration::from_millis(400));
        stop.store(true, Ordering::Relaxed);
        r.join().unwrap()
    });
    assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
    assert!(t.elapsed().as_secs() < 4);
    let bad = h.dir.join("bad.bin");
    std::fs::write(&bad, b"PK\x03\x04 this is not a document").unwrap();
    let stop = AtomicBool::new(false);
    for (k, to) in [
        (Kind::Docx, "html"),
        (Kind::Xlsx, "csv"),
        (Kind::Epub, "txt"),
        (Kind::Png, "jpg"),
        (Kind::Tiff, "png"),
        (Kind::Svg, "png"),
        (Kind::Pdf, "txt"),
    ] {
        let e = convert(
            &Job {
                path: &bad,
                kind: k,
                to,
                password: None,
                settings: &s,
                stop: &stop,
            },
            &host(false),
        )
        .unwrap_err()
        .to_string();
        assert!(e.len() > 15, "{k:?}: {e}");
    }
    let r = run(
        "07_password_protected.pdf",
        "txt",
        false,
        Settings::default(),
    )
    .unwrap_err();
    assert!(r.contains("password"), "{r}");
}
#[test]
fn every_offered_target_is_known() {
    for o in [true, false] {
        for k in [
            "pdf", "docx", "doc", "xlsx", "xls", "pptx", "ppt", "txt", "rtf", "odt", "ods", "odp",
            "jpg", "png", "webp", "tiff", "bmp", "gif", "svg", "epub", "html", "md", "csv",
        ] {
            let v = targets(Kind::from_ext(k), o);
            assert!(v.iter().all(|t| t.how != How::Office || o));
            assert!(!o || !v.is_empty(), "{k}");
        }
    }
}
/// Every picture format as a source, each made from the PNG sample first.
#[test]
fn every_picture_format_to_every_other() {
    let dir = host(false);
    let mut gif = vec![];
    image::open(sample("picture.png"))
        .unwrap()
        .to_rgba8()
        .write_to(&mut std::io::Cursor::new(&mut gif), image::ImageFormat::Gif)
        .unwrap();
    for from in ["jpg", "webp", "tiff", "bmp", "gif"] {
        let src = if from == "gif" {
            gif.clone()
        } else {
            one("picture.png", from, false)
        };
        assert_eq!(detect(&src, from), Kind::from_ext(from));
        let p = dir.dir.join(format!("x.{from}"));
        std::fs::write(&p, src).unwrap();
        for to in ["png", "jpg", "webp", "tiff", "bmp", "pdf"] {
            let h = host(false);
            convert(
                &Job {
                    path: &p,
                    kind: Kind::from_ext(from),
                    to,
                    password: None,
                    settings: &Settings::default(),
                    stop: &AtomicBool::new(false),
                },
                &h,
            )
            .unwrap_or_else(|e| panic!("{from} to {to}: {e}"));
            let b = h.out.lock().unwrap().remove(0).2;
            let c = if to == "pdf" {
                pixel(&b, 0.15, 0.5)
            } else {
                let im = images::load(&b, Kind::from_ext(to)).unwrap().remove(0);
                assert_eq!((im.width(), im.height()), (120, 80), "{from} to {to}");
                let q = im.to_rgb8().get_pixel(20, 40).0;
                q
            };
            assert!(
                c[0] > 195 && c[1] < 60 && c[2] < 60,
                "{from} to {to}: {c:?} is not red"
            );
        }
    }
}
#[test]
fn remaining_pairs() {
    has(
        &text("table.csv", "html", false),
        &["Müller; Söhne", "0012", "தமிழ்"],
        "csv html",
    );
    has(
        &text("table.csv", "pdf", false),
        &["Müller; Söhne"],
        "csv for printing",
    );
    for to in ["jpg", "webp"] {
        let im = images::load(&one("drawing.svg", to, false), Kind::from_ext(to))
            .unwrap()
            .remove(0)
            .to_rgb8();
        let c = im.get_pixel(im.width() / 8, im.height() / 2).0;
        assert!(c[2] > 170 && c[0] < 50, "svg to {to}: {c:?}");
    }
    let v = run(
        "slides.pptx",
        "jpg",
        true,
        Settings {
            dpi: 50,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(v.len(), 2);
    assert!(
        image::load_from_memory(&v[0].2)
            .unwrap()
            .to_luma8()
            .pixels()
            .any(|p| p[0] < 200),
        "slide is blank"
    );
    for f in ["report.doc", "report.odt", "report.rtf"] {
        let p = host(false);
        let at = p.dir.join("again.docx");
        std::fs::write(&at, one(f, "docx", true)).unwrap();
        let h = host(false);
        convert(
            &Job {
                path: &at,
                kind: Kind::Docx,
                to: "txt",
                password: None,
                settings: &Settings::default(),
                stop: &AtomicBool::new(false),
            },
            &h,
        )
        .unwrap();
        has(
            &String::from_utf8(h.out.lock().unwrap().remove(0).2).unwrap(),
            &WORDS,
            f,
        );
    }
}
