//! Changes text inside PDFs of many kinds and compares the result with the original, using the real engine.
//! Files: python tests/tools/text_fixtures.py ../.dev/tmp/text
use document_core::edit::*;
use document_editor::retext::{self, Draft};
use document_editor::*;
use lopdf::{dictionary, Object, Stream};
use pdf_engine::{prio, Bitmap, Engine, PageGeom, RenderSpec};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn fixture(n: &str) -> Vec<u8> {
    let p = root().join("../.dev/tmp/text").join(n);
    std::fs::read(&p).unwrap_or_else(|_| panic!("run tests/tools/text_fixtures.py for {n}"))
}
fn engine() -> &'static Engine {
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(|| {
        let dll = std::env::var_os("PDFIUM_DLL")
            .map_or_else(|| root().join("src-tauri/native/pdfium.dll"), PathBuf::from);
        Engine::start(&dll).unwrap()
    })
}
struct NoHost;
impl Host for NoHost {
    fn repaired(&self, _: usize) -> Result<Vec<u8>, String> {
        Err("not needed".into())
    }
    fn image(&self, _: &str) -> Result<Vec<u8>, String> {
        Err("not needed".into())
    }
}
const ZOOM: f32 = 2.0;
struct Seen {
    text: Vec<String>,
    geom: Vec<PageGeom>,
    pic: Vec<Bitmap>,
}
fn see(b: &[u8], pw: Option<&str>) -> Seen {
    let e = engine();
    let (id, n) = e.open_bytes(b.to_vec(), pw).unwrap();
    let mut s = Seen {
        text: vec![],
        geom: vec![],
        pic: vec![],
    };
    for p in 0..n {
        let g = e.geometry(id, p, prio::VISIBLE).unwrap();
        let (w, h) = (g.bbox[2] - g.bbox[0], g.bbox[3] - g.bbox[1]);
        let (w, h) = if g.rot % 2 == 1 { (h, w) } else { (w, h) };
        let spec = RenderSpec::new(p, (w * ZOOM) as u32, (h * ZOOM) as u32);
        s.pic
            .push(e.render(id, spec, prio::VISIBLE, Arc::default()).unwrap());
        let t = e.text(id, p, prio::VISIBLE).unwrap().string();
        s.text
            .push(t.split_whitespace().collect::<Vec<_>>().join(" "));
        s.geom.push(g);
    }
    e.close(id);
    s
}
/// Point of the page as shown, in pixels.
fn view(g: &PageGeom, [x, y]: [f32; 2]) -> [f32; 2] {
    let [l, b, r, t] = g.bbox;
    match g.rot & 3 {
        1 => [y - b, x - l],
        2 => [r - x, y - b],
        3 => [t - y, r - x],
        _ => [x - l, t - y],
    }
    .map(|v| v * ZOOM)
}
/// Pixels that differ although they are outside of all these areas.
fn strays(a: &Bitmap, b: &Bitmap, g: &PageGeom, quads: &[[[f32; 2]; 4]]) -> usize {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let areas: Vec<[f32; 4]> = quads
        .iter()
        .map(|q| {
            let p = q.map(|p| view(g, p));
            let m = 3.0 * ZOOM;
            [
                p.iter().map(|p| p[0]).fold(f32::MAX, f32::min) - m,
                p.iter().map(|p| p[1]).fold(f32::MAX, f32::min) - m,
                p.iter().map(|p| p[0]).fold(f32::MIN, f32::max) + m,
                p.iter().map(|p| p[1]).fold(f32::MIN, f32::max) + m,
            ]
        })
        .collect();
    let (x, y) = (a.to_rgb(), b.to_rgb());
    x.as_chunks::<3>()
        .0
        .iter()
        .zip(y.as_chunks::<3>().0)
        .enumerate()
        .filter(|(i, (p, q))| {
            let (x, y) = ((i % a.width as usize) as f32, (i / a.width as usize) as f32);
            p != q
                && !areas
                    .iter()
                    .any(|r| x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3])
        })
        .count()
}
fn qpdf(b: &[u8], pw: Option<&str>, name: &str) {
    let exe = root().join("src-tauri/native/qpdf/qpdf.exe");
    if !exe.exists() {
        return;
    }
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let f = std::env::temp_dir().join(format!("retext-{}-{n}.pdf", std::process::id()));
    std::fs::write(&f, b).unwrap();
    let mut c = std::process::Command::new(exe);
    if let Some(p) = pw {
        c.arg(format!("--password={p}"));
    }
    let o = c.arg("--check").arg(&f).output().unwrap();
    let _ = std::fs::remove_file(&f);
    assert!(
        o.status.success(),
        "{name}: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}
struct Done {
    bytes: Vec<u8>,
    before: Seen,
    after: Seen,
    closest: Vec<String>,
    crowded: bool,
}
/// Replaces words on a page, saves, and checks everything that must hold for any file.
fn change(
    name: &str,
    bytes: &[u8],
    pw: Option<&str>,
    page: u32,
    old: &str,
    new: &str,
) -> Result<Done, String> {
    let before = see(bytes, pw);
    let count = before.text.len() as u32;
    let file = |b: &[u8]| SourceFile {
        bytes: b.to_vec(),
        password: pw.map(String::from),
        count,
    };
    let doc = load(0, &file(bytes), &NoHost).unwrap();
    let draft = Draft::new(&doc, page).unwrap();
    let found = draft.blocks().unwrap();
    let b = found
        .blocks
        .iter()
        .find(|b| b.text.contains(old))
        .unwrap_or_else(|| panic!("{name}: no {old} in {:?}", found.blocks));
    let mut s = Session::new(count);
    let edit = TextEdit {
        page: s.state().pages[page as usize].uid,
        block: b.id,
        was: b.text.clone(),
        text: b.text.replacen(old, new, 1),
    };
    let (_, c) = draft.with(&[&edit]).map_err(|e| e.to_string())?;
    assert_eq!(
        c[0].carets.len(),
        edit.text.chars().count() + 1,
        "{name}: cursor places"
    );
    s.apply(Op::SetText { edit }).unwrap();
    let o = Options {
        now: "D:20261230120000Z".into(),
        ..Default::default()
    };
    let out = build(vec![file(bytes)], s.state(), &o, &NoHost).map_err(|e| e.to_string())?;
    qpdf(&out, pw, name);
    let after = see(&out, pw);
    assert_eq!(after.text.len(), before.text.len());
    for p in 0..count as usize {
        let quads = if p == page as usize {
            vec![b.quad, c[0].quad]
        } else {
            vec![]
        };
        let n = strays(&before.pic[p], &after.pic[p], &before.geom[p], &quads);
        assert_eq!(n, 0, "{name}: page {p} changed elsewhere");
        if p != page as usize {
            assert_eq!(before.text[p], after.text[p], "{name}: text of page {p}");
        }
    }
    let want = new.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = &after.text[page as usize];
    assert!(t.contains(&want), "{name}: {want} is not in {t}");
    if !want.contains(old) && before.text[page as usize].matches(old).count() == 1 {
        assert!(!t.contains(old), "{name}: {old} is still there");
    }
    Ok(Done {
        bytes: out,
        before,
        after,
        closest: c[0].closest.clone(),
        crowded: c[0].crowded,
    })
}

#[test]
fn text_of_every_kind_of_font_is_replaced_and_nothing_else_moves() {
    // file, page, old, new, whether a font that only looks alike is needed
    let cases = [
        ("standard", 0, "1234", "98765", false),
        ("standard", 0, "Warm greetings", "Kind regards", false),
        ("standard", 0, "99.50", "1,200.75", false),
        (
            "standard",
            0,
            "quick brown",
            "quick and very careful brown",
            false,
        ),
        (
            "standard",
            0,
            "fox jumps over the lazy dog while ",
            "",
            false,
        ),
        ("standard", 0, "Invoice", "Rechnung für Žižka", false),
        ("rotated", 0, "Slanted words", "Tilted text", false),
        ("rotated", 0, "Upward", "Rising", false),
        ("rotated", 0, "Plain", "Ordinary", false),
        ("table", 0, "145.75", "9.5", false),
        ("shared", 0, "Shared stamp", "Only here", false),
        ("truetype", 0, "Budget for March", "Budget for JXkqz", false),
        ("truetype", 0, "quick brown", "quick JX brown", false),
        (
            "truetype_full",
            0,
            "quick brown",
            "quick JX & Ω brown",
            false,
        ),
        ("cff", 0, "Tuesday", "Tasty Tea", false),
        ("cff", 0, "small boats", "large JQ ships", true),
        ("simple", 0, "encoded", "changed", false),
        ("indic", 0, "English after", "English தமிழ் after", true),
        ("browser", 0, "bold words", "boldest words", false),
        ("browser", 0, "old mill", "old factory by the hill", false),
        ("office", 0, "old mill", "old factory by the hill", false),
        ("office", 0, "evening tide", "evening\ntide", false),
    ];
    for (f, page, old, new, other) in cases {
        if matches!(f, "browser" | "office")
            && !root().join(format!("../.dev/tmp/text/{f}.pdf")).exists()
        {
            continue; // made by hand with a browser and an office program
        }
        let d = change(f, &fixture(&format!("{f}.pdf")), None, page, old, new).unwrap();
        assert_eq!(!d.closest.is_empty(), other, "{f} {new}: {:?}", d.closest);
        assert!(!d.crowded, "{f} {new}");
    }
}

#[test]
fn protection_stays_and_scans_and_unknown_letters_are_told_apart() {
    let d = change(
        "locked",
        &fixture("locked_editable.pdf"),
        Some("open"),
        0,
        "Budget",
        "Bud",
    )
    .unwrap();
    assert!(
        engine().open_bytes(d.bytes, None).is_err(),
        "password is gone"
    );

    let doc = lopdf::Document::load_mem(&fixture("scan.pdf")).unwrap();
    let f = Draft::new(&doc, 0).unwrap().blocks().unwrap();
    assert!(f.scan && f.blocks.is_empty());

    let e = change(
        "standard",
        &fixture("standard.pdf"),
        None,
        0,
        "Invoice",
        "\u{10FFFD}",
    );
    assert!(e.is_err_and(|e| e.contains("No font")));
    let e = change(
        "standard",
        &fixture("standard.pdf"),
        None,
        0,
        "Invoice",
        "שלום",
    );
    assert!(e.is_err_and(|e| e.contains("right to left")));
}

#[test]
fn a_changed_page_can_be_changed_again() {
    let a = change(
        "first",
        &fixture("truetype.pdf"),
        None,
        0,
        "Budget",
        "JXkqz",
    )
    .unwrap();
    let b = change("second", &a.bytes, None, 0, "JXkqz", "Budget Quiz").unwrap();
    let c = change("third", &b.bytes, None, 0, "quick", "Quickest JX").unwrap();
    assert!(c.after.text[0].contains("Budget Quiz") && !c.after.text[0].contains("JXkqz"));
    assert_eq!(a.before.text.len(), 1);
}

/// One page with these operators, a standard font and a form inside a form.
fn page(ops: &str) -> Vec<u8> {
    let mut d = lopdf::Document::with_version("1.7");
    let font = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let fonts = dictionary! { "Font" => dictionary! { "F 1" => font } };
    let form = |res: lopdf::Dictionary, c: &str| {
        Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 300.into(), 60.into()], "Resources" => res },
            c.into(),
        )
    };
    let inner = d.add_object(form(
        fonts.clone(),
        "BT /F#201 11 Tf 5 5 Td (Deep inside) Tj ET",
    ));
    let outer = d.add_object(form(
        dictionary! { "XObject" => dictionary! { "In" => inner } },
        "q 1 0 0 1 10 10 cm /In Do Q",
    ));
    let c = d.add_object(Stream::new(dictionary! {}, ops.into()));
    let pages = d.new_object_id();
    let mut res = fonts;
    res.set("XObject", dictionary! { "Out" => outer });
    let p = d.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 400.into(), 300.into()], "Contents" => c, "Resources" => res });
    d.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![Object::Reference(p)] }
            .into(),
    );
    let cat = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    d.trailer.set("Root", cat);
    let mut b = vec![];
    d.save_to(&mut b).unwrap();
    b
}

#[test]
fn what_follows_a_change_stays_where_it_was() {
    // Every way of placing text that depends on what was written before it.
    let b = page(
        "BT /F#201 12 Tf 14 TL 50 250 Td (First line)Tj T* [(Sec) -20 (ond) -300 (line)]TJ 3 1 (Third line)' \
         2 0.5 (Fourth line)\" 80 Tz (Fifth)' 100 Tz 4 Ts (up) Tj 0 Ts ( and on) Tj 0 -30 Td (Sixth) Tj ET q 1 0 0 1 50 40 cm /Out Do Q BT /F#201 12 Tf 50 20 Td (End) Tj ET",
    );
    for (old, new) in [
        ("First", "Changed first"),
        ("Second", "2nd"),
        ("Third", "A third"),
        ("Fourth", "4th"),
        ("Fifth", "Number five"),
        ("on", "off"),
        ("Deep", "Far"),
        ("Sixth", ""),
    ] {
        change(old, &b, None, 0, old, new).unwrap();
    }
}

#[test]
fn a_second_wording_does_not_keep_the_old_text() {
    let b = page("/Span <</ActualText (Secret)>> BDC BT /F#201 12 Tf 50 200 Td (Secret) Tj ET EMC BT /F#201 12 Tf 50 100 Td (Other) Tj ET");
    let d = change("actual", &b, None, 0, "Secret", "Open").unwrap();
    let doc = lopdf::Document::load_mem(&d.bytes).unwrap();
    for o in doc.objects.values() {
        if let Object::Stream(s) = o {
            let c = s.decompressed_content().unwrap_or(s.content.clone());
            assert!(!String::from_utf8_lossy(&c).contains("Secret"));
        }
    }
}

#[test]
fn hyphens_from_line_breaks_go_when_a_word_is_whole_again() {
    let b = page("BT /F#201 10 Tf 12 TL 50 250 Td (The committee has discussed the proposal and the docu-) Tj T* (ments that belong to it at great length and thoroughly in every) Tj T* (detail that seemed to matter to anyone who was there.) Tj ET");
    let doc = lopdf::Document::load_mem(&b).unwrap();
    let f = Draft::new(&doc, 0).unwrap().blocks().unwrap();
    assert_eq!(
        (f.blocks.len(), f.blocks[0].lines),
        (1, 3),
        "{:?}",
        f.blocks
    );
    assert!(f.blocks[0].text.contains("docu\u{ad}ments"));
    let d = change("hyphen", &b, None, 0, "The committee has", "It").unwrap();
    assert!(d.after.text[0].contains("documents"), "{}", d.after.text[0]);
    let _ = retext::warm_up;
}
