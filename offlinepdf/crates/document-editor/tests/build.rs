//! Writes files and reads them back with the real engine.
use document_core::edit::*;
use document_editor::*;
use pdf_engine::{prio, Bitmap, Engine, RenderSpec};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn fixture(n: &str) -> Vec<u8> {
    std::fs::read(root().join("../benchmark/fixtures").join(n)).unwrap()
}
fn engine() -> &'static Engine {
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(|| {
        let dll = std::env::var_os("PDFIUM_DLL")
            .map_or_else(|| root().join("src-tauri/native/pdfium.dll"), PathBuf::from);
        Engine::start(&dll).unwrap()
    })
}
struct TestHost(Vec<(Vec<u8>, Option<String>)>);
impl Host for TestHost {
    fn repaired(&self, i: usize) -> Result<Vec<u8>, String> {
        let (b, p) = &self.0[i];
        let e = engine();
        let (id, _) = e
            .open_bytes(b.clone(), p.as_deref())
            .map_err(|e| e.to_string())?;
        e.normalized(id, true).map_err(|e| e.to_string())
    }
    fn image(&self, _: &str) -> Result<Vec<u8>, String> {
        let img = image::RgbaImage::from_fn(40, 20, |x, _| {
            if x < 20 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 0])
            }
        });
        let mut v = vec![];
        img.write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png)
            .unwrap();
        Ok(v)
    }
}
struct Doc {
    id: u64,
    n: u32,
}
fn open(b: &[u8], pw: Option<&str>) -> Doc {
    let (id, n) = engine().open_bytes(b.to_vec(), pw).unwrap();
    Doc { id, n }
}
impl Doc {
    fn text(&self, p: u32) -> String {
        engine().text(self.id, p, prio::VISIBLE).unwrap().string()
    }
    fn pic(&self, p: u32) -> Bitmap {
        let g = engine().geometry(self.id, p, prio::VISIBLE).unwrap();
        let (w, h) = (g.bbox[2] - g.bbox[0], g.bbox[3] - g.bbox[1]);
        let (w, h) = if g.rot % 2 == 1 { (h, w) } else { (w, h) };
        engine()
            .render(
                self.id,
                RenderSpec::new(p, w as u32, h as u32),
                prio::VISIBLE,
                Arc::default(),
            )
            .unwrap()
    }
}
/// RGB at a point of the page as displayed, y down.
fn px(b: &Bitmap, x: u32, y: u32) -> [u8; 3] {
    let i = y as usize * b.width as usize * 3 + x as usize * 3;
    b.to_rgb()[i..i + 3].try_into().unwrap()
}
fn opts() -> Options {
    Options {
        title: "Report".into(),
        date: "29/12/2026".into(),
        now: "D:20261229120000Z".into(),
        ..Default::default()
    }
}
fn save(sources: &[(Vec<u8>, Option<&str>)], s: &EditState, o: &Options) -> Result<Vec<u8>, Error> {
    let host = TestHost(
        sources
            .iter()
            .map(|x| (x.0.clone(), x.1.map(String::from)))
            .collect(),
    );
    let v = sources
        .iter()
        .map(|(b, p)| SourceFile {
            bytes: b.clone(),
            password: p.map(String::from),
            count: open(b, *p).n,
        })
        .collect();
    build(v, s, o, &host)
}
fn annot(kind: AnnotKind, page: Uid, rect: [f32; 4]) -> Annot {
    Annot {
        id: format!("ofpdf-{kind:?}-{page}"),
        page,
        kind,
        color: "#ff0000".into(),
        fill: None,
        width: 4.0,
        opacity: 1.0,
        rect,
        quads: vec![],
        strokes: vec![],
        text: String::new(),
        size: 20.0,
        turn: 0,
        image: None,
    }
}

#[test]
fn every_fixture_survives_an_unchanged_save() {
    let mut names: Vec<_> = std::fs::read_dir(root().join("../benchmark/fixtures"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".pdf"))
        .collect();
    names.sort();
    assert!(names.len() >= 10);
    for n in names {
        let pw = n.starts_with("07").then_some("offline123");
        let b = fixture(&n);
        let old = open(&b, pw);
        let new = save(&[(b.clone(), pw)], Session::new(old.n).state(), &opts())
            .unwrap_or_else(|e| panic!("{n}: {e}"));
        let new_doc = open(&new, pw);
        assert_eq!(new_doc.n, old.n, "{n}");
        for p in [0, old.n / 2, old.n - 1] {
            assert_eq!(new_doc.text(p), old.text(p), "{n} page {p}");
        }
        assert!(
            new_doc.pic(0).to_rgb() == old.pic(0).to_rgb(),
            "{n} looks different"
        );
        assert!(
            new.len() < b.len() * 5 / 4 + 20_000,
            "{n} grew from {} to {}",
            b.len(),
            new.len()
        );
        engine().close(old.id);
        engine().close(new_doc.id);
    }
}

#[test]
fn saving_twice_keeps_the_right_pages() {
    // Old bug 1: the second save applied the first save's page order again.
    let b = fixture("11_text_100p.pdf");
    let mut s = Session::new(100);
    s.apply(Op::Move {
        pages: vec![5],
        to: 0,
    })
    .unwrap();
    s.apply(Op::Delete { pages: vec![1, 2] }).unwrap();
    s.apply(Op::Rotate {
        pages: vec![3],
        by: 1,
    })
    .unwrap();
    s.apply(Op::Duplicate { pages: vec![4] }).unwrap();
    let one = save(&[(b.clone(), None)], s.state(), &opts()).unwrap();
    let d = open(&one, None);
    assert_eq!(d.n, 99);
    // Turned pages list their lines in another order, so look for the chapter anywhere.
    let head = |d: &Doc, p| {
        d.text(p)
            .lines()
            .find(|l| l.starts_with("Chapter"))
            .unwrap()
            .trim()
            .to_string()
    };
    assert_eq!(
        (0..5).map(|p| head(&d, p)).collect::<Vec<_>>(),
        [
            "Chapter 5",
            "Chapter 3",
            "Chapter 4",
            "Chapter 4",
            "Chapter 6"
        ]
    );
    assert_eq!(engine().geometry(d.id, 1, prio::VISIBLE).unwrap().rot, 1);
    let mut s = Session::new(99);
    s.apply(Op::Move {
        pages: vec![1],
        to: 5,
    })
    .unwrap();
    let two = save(&[(one, None)], s.state(), &opts()).unwrap();
    let d = open(&two, None);
    assert_eq!(
        (0..5).map(|p| head(&d, p)).collect::<Vec<_>>(),
        [
            "Chapter 3",
            "Chapter 4",
            "Chapter 4",
            "Chapter 6",
            "Chapter 5"
        ]
    );
}

#[test]
fn contents_follow_the_pages() {
    // Old bug 5: page edits dropped the table of contents.
    let b = fixture("12_text_500p.pdf");
    let before = engine().outline(open(&b, None).id).unwrap();
    let mut s = Session::new(500);
    s.apply(Op::Delete { pages: vec![1] }).unwrap();
    s.apply(Op::Move {
        pages: vec![500],
        to: 0,
    })
    .unwrap();
    let d = open(
        &save(&[(b.clone(), None)], s.state(), &opts()).unwrap(),
        None,
    );
    let after = engine().outline(d.id).unwrap();
    assert!(
        before.len() > 2 && after.len() == before.len() - 1,
        "{} then {}",
        before.len(),
        after.len()
    );
    for o in after.iter().take(20) {
        assert_eq!(
            d.text(o.page.unwrap()).lines().next().unwrap().trim(),
            o.title
        );
    }
    let mut s = Session::new(500);
    s.apply(Op::SetOutline {
        outline: vec![OutlineNode {
            title: "தமிழ் part".into(),
            page: Some(7),
            uri: None,
            children: vec![OutlineNode {
                title: "Site".into(),
                page: None,
                uri: Some("https://example.com/".into()),
                children: vec![],
            }],
        }],
    })
    .unwrap();
    let d = open(&save(&[(b, None)], s.state(), &opts()).unwrap(), None);
    let o = engine().outline(d.id).unwrap();
    assert_eq!(
        (
            o[0].title.as_str(),
            o[0].page,
            o[0].children[0].uri.as_deref()
        ),
        ("தமிழ் part", Some(6), Some("https://example.com/"))
    );
}

#[test]
fn password_is_kept_changed_or_removed() {
    // Old bug 4: an edited save silently removed the password.
    let b = fixture("07_password_protected.pdf");
    let n = open(&b, Some("offline123")).n;
    let mut s = Session::new(n);
    s.apply(Op::Rotate {
        pages: vec![n],
        by: 1,
    })
    .unwrap();
    let src = [(b.clone(), Some("offline123"))];
    let kept = save(&src, s.state(), &opts()).unwrap();
    assert!(matches!(
        engine().open_bytes(kept.clone(), None),
        Err(pdf_engine::PdfError::PasswordRequired)
    ));
    let (a, c) = (
        open(&b, Some("offline123")),
        open(&kept, Some("offline123")),
    );
    assert_eq!(a.text(0), c.text(0));
    assert_eq!(
        engine().info(a.id).unwrap().permissions,
        engine().info(c.id).unwrap().permissions
    );
    let plain = save(
        &src,
        s.state(),
        &Options {
            protection: Protection::Remove,
            ..opts()
        },
    )
    .unwrap();
    assert_eq!(open(&plain, None).text(0), a.text(0));
    let set = Protection::Set {
        user: "nåw".into(),
        owner: "boss".into(),
        permissions: 4,
        key: [7; 32],
    };
    let new = save(
        &[(plain, None)],
        Session::new(n).state(),
        &Options {
            protection: set,
            ..opts()
        },
    )
    .unwrap();
    assert!(engine()
        .open_bytes(new.clone(), Some("offline123"))
        .is_err());
    let d = open(&new, Some("nåw"));
    assert_eq!(d.text(0), a.text(0));
    assert_eq!(
        engine().info(d.id).unwrap().permissions & 0b11100,
        0b100,
        "only printing"
    );
    open(&new, Some("boss"));
}

#[test]
fn annotations_look_right_and_stay_editable() {
    use AnnotKind::*;
    let b = fixture("17_mixed_sizes.pdf");
    let mut s = Session::new(8);
    let p = 1; // 595 x 842, not rotated
    let mut v = vec![Annot {
        quads: vec![[300.0, 700.0, 400.0, 720.0]],
        ..annot(Highlight, p, [300.0, 700.0, 400.0, 720.0])
    }];
    v.push(Annot {
        fill: Some("#00ff00".into()),
        ..annot(Rect, p, [100.0, 500.0, 200.0, 600.0])
    });
    v.push(Annot {
        fill: Some("#0000ff".into()),
        ..annot(Ellipse, p, [300.0, 500.0, 400.0, 600.0])
    });
    v.push(Annot {
        strokes: vec![vec![100.0, 400.0, 200.0, 400.0]],
        ..annot(Arrow, p, [90.0, 390.0, 210.0, 410.0])
    });
    v.push(Annot {
        strokes: vec![vec![300.0, 400.0, 350.0, 400.0, 400.0, 400.0]],
        opacity: 0.5,
        ..annot(Ink, p, [298.0, 398.0, 402.0, 402.0])
    });
    v.push(Annot {
        image: Some("x".into()),
        ..annot(Image, p, [100.0, 200.0, 200.0, 250.0])
    });
    v.push(Annot {
        text: "Hello வணக்கம்\n漢字 שלום".into(),
        ..annot(Text, p, [300.0, 200.0, 500.0, 250.0])
    });
    v.push(Annot {
        text: "remember".into(),
        color: "#ffe066".into(),
        width: 1.0,
        ..annot(Note, p, [500.0, 700.0, 520.0, 720.0])
    });
    s.apply(Op::PutAnnots { annots: v.clone() }).unwrap();
    // Upright text on a page that is turned by a quarter.
    let turned = Annot {
        text: "Sideways".into(),
        turn: 1,
        ..annot(Text, 6, [100.0, 100.0, 130.0, 300.0])
    };
    s.apply(Op::PutAnnot { annot: turned }).unwrap();
    let out = save(&[(b.clone(), None)], s.state(), &opts()).unwrap();
    let d = open(&out, None);
    let pic = d.pic(0);
    let at = |x: u32, y: u32| px(&pic, x, 842 - y);
    assert_eq!(at(350, 710), [255, 0, 0], "highlight");
    assert_eq!(
        (at(150, 550), at(101, 550)),
        ([0, 255, 0], [255, 0, 0]),
        "rectangle"
    );
    assert_eq!(
        (at(350, 550), at(303, 503)),
        ([0, 0, 255], [255, 255, 255]),
        "ellipse"
    );
    assert_eq!(at(150, 400), [255, 0, 0], "arrow");
    let half = at(350, 400);
    assert!(
        half[0] == 255 && (120..136).contains(&half[1]),
        "opacity {half:?}"
    );
    assert_eq!(
        (at(120, 225), at(180, 225)),
        ([255, 0, 0], [255, 255, 255]),
        "picture with transparency"
    );
    let a = engine().annots(d.id, 0).unwrap();
    assert_eq!(a.len(), 8);
    for (x, y) in a.iter().zip(&v) {
        assert_eq!(x.name, y.id);
        assert_eq!(&serde_json::from_str::<Annot>(&x.data).unwrap(), y);
    }
    assert_eq!(a[6].contents, "Hello வணக்கம்\n漢字 שלום");
    // The turned text reads upright: ink is wide and flat as displayed.
    let t = d.pic(5);
    let (mut l, mut r, mut u, mut o) = (9999, 0, 9999, 0);
    let rgb = t.to_rgb();
    for y in 0..t.height {
        for x in 0..t.width {
            let i = ((y * t.width + x) * 3) as usize;
            if rgb[i] > 200 && rgb[i + 1] < 90 {
                (l, r, u, o) = (l.min(x), r.max(x), u.min(y), o.max(y));
            }
        }
    }
    assert!(
        r > l && r - l > 60 && o - u < 25,
        "turned text spans {l}..{r}, {u}..{o}"
    );
    // Changing and removing stored annotations.
    let mut s = Session::new(8);
    s.apply(Op::PutAnnot {
        annot: Annot {
            fill: Some("#000000".into()),
            ..v[1].clone()
        },
    })
    .unwrap();
    s.apply(Op::RemoveExisting {
        page: 1,
        key: v[0].id.clone(),
    })
    .unwrap();
    let d = open(
        &save(&[(out.clone(), None)], s.state(), &opts()).unwrap(),
        None,
    );
    let pic = d.pic(0);
    assert_eq!(
        (px(&pic, 150, 292), px(&pic, 350, 132)),
        ([0, 0, 0], [255, 255, 255])
    );
    assert_eq!(engine().annots(d.id, 0).unwrap().len(), 7);
    // Flattening keeps the look and removes the objects.
    let flat = open(
        &save(
            &[(out, None)],
            Session::new(8).state(),
            &Options {
                flatten: true,
                ..opts()
            },
        )
        .unwrap(),
        None,
    );
    assert!(engine().annots(flat.id, 0).unwrap().is_empty());
    let pic = flat.pic(0);
    assert_eq!(
        (px(&pic, 350, 132), px(&pic, 150, 292), px(&pic, 120, 617)),
        ([255, 0, 0], [0, 255, 0], [255, 0, 0])
    );
    assert!(flat.text(0).contains("Hello"), "{:?}", flat.text(0));
    assert!(flat.text(0).contains("வணக்கம்"), "{:?}", flat.text(0));
}

#[test]
fn decor_inserted_and_blank_pages_and_extracts() {
    let (a, b) = (fixture("11_text_100p.pdf"), fixture("17_mixed_sizes.pdf"));
    let mut s = Session::new(100);
    s.apply(Op::InsertFrom {
        at: 1,
        src: 1,
        indices: vec![5, 5],
    })
    .unwrap();
    s.apply(Op::InsertBlank {
        at: 0,
        size: [300.0, 400.0],
    })
    .unwrap();
    let decor = Decor {
        header: Band {
            left: "{title}".into(),
            ..Default::default()
        },
        footer: Band {
            center: "Page {page} of {pages}".into(),
            right: "{date}".into(),
            ..Default::default()
        },
        size: 10.0,
        color: "#0000ff".into(),
        background: Some("#ffff00".into()),
        skip_first: true,
        watermark: Some(Watermark {
            text: "DRAFT".into(),
            color: "#ff0000".into(),
            opacity: 0.3,
            size: 60.0,
            angle: 45.0,
        }),
    };
    s.apply(Op::SetDecor { decor: Some(decor) }).unwrap();
    s.apply(Op::SetMeta {
        meta: [
            ("Title".to_string(), "Überblick".to_string()),
            ("Author".into(), String::new()),
        ]
        .into(),
    })
    .unwrap();
    let src = [(a.clone(), None), (b, None)];
    let out = save(&src, s.state(), &opts()).unwrap();
    let d = open(&out, None);
    assert_eq!(d.n, 103);
    assert!(
        d.text(0).contains("DRAFT") && !d.text(0).contains("Page 1"),
        "{:?}",
        d.text(0)
    );
    let t = d.text(2);
    assert!(
        t.contains("Page 6: 300 x 900")
            && t.contains("Page 3 of 103")
            && t.contains("Report")
            && t.contains("29/12/2026"),
        "{t:?}"
    );
    let g = engine().geometry(d.id, 2, prio::VISIBLE).unwrap();
    assert_eq!(g.rot, 1);
    assert_eq!(px(&d.pic(1), 5, 5), [255, 255, 0]);
    let info = engine().info(d.id).unwrap();
    assert_eq!(
        info.meta.get("Title").map(String::as_str),
        Some("Überblick")
    );
    // Old bug 2: extracting ignored unsaved edits.
    let pick: Vec<Uid> = s.state().pages[1..4].iter().map(|p| p.uid).collect();
    let part = save(
        &src,
        s.state(),
        &Options {
            only: Some(pick),
            ..opts()
        },
    )
    .unwrap();
    let e = open(&part, None);
    assert_eq!(e.n, 3);
    assert!(
        e.text(0).contains("Chapter 1")
            && e.text(1).contains("300 x 900")
            && e.text(1).contains("Page 2 of 3"),
        "{:?}",
        e.text(1)
    );
    assert!(
        part.len() < a.len(),
        "an extract must not carry the whole file: {} of {}",
        part.len(),
        a.len()
    );
    assert!(engine().outline(e.id).unwrap().is_empty());
}

/// Two pages: a form on the first, links between them and to a site.
fn form_file() -> Vec<u8> {
    use lopdf::{dictionary, Document, Object, Stream};
    let mut d = Document::with_version("1.5");
    let (p1, p2, root) = (d.new_object_id(), d.new_object_id(), d.new_object_id());
    let helv = d.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let state = |d: &mut Document, c: &str| {
        d.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 20.into(), 20.into()] }, c.as_bytes().to_vec()))
    };
    let (on, off) = (state(&mut d, "0 0 1 rg 4 4 12 12 re f"), state(&mut d, ""));
    let rect = |r: [i64; 4]| r.map(Object::Integer).to_vec();
    let group = d.new_object_id();
    let name = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "T" => Object::string_literal("name"), "Parent" => group, "Rect" => rect([50, 700, 250, 720]), "P" => p1, "F" => 4 });
    d.objects.insert(group, dictionary! { "T" => Object::string_literal("person"), "FT" => "Tx", "DA" => Object::string_literal("1 0 0 rg /Helv 0 Tf"), "Kids" => vec![name.into()] }.into());
    let memo = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "Ff" => 1 << 12, "T" => Object::string_literal("memo"), "Rect" => rect([50, 600, 150, 660]), "P" => p1, "F" => 4 });
    let check = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Btn", "T" => Object::string_literal("ok"), "Rect" => rect([50, 550, 70, 570]), "P" => p1, "F" => 4, "AS" => "Off", "AP" => dictionary! { "N" => dictionary! { "Ja" => on, "Off" => off } } });
    let pick = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Ch", "Ff" => 1 << 17, "T" => Object::string_literal("size"), "Rect" => rect([50, 500, 150, 520]), "P" => p1, "F" => 4, "Opt" => vec![Object::Array(vec![Object::string_literal("s"), Object::string_literal("Small")]), Object::Array(vec![Object::string_literal("l"), Object::string_literal("Large")])] });
    let last = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "T" => Object::string_literal("second"), "Rect" => rect([50, 500, 150, 520]), "P" => p2, "F" => 4 });
    let to = |d: &mut Document, p: lopdf::ObjectId, y: i64| {
        d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => rect([300, y, 400, y + 20]), "Dest" => vec![p.into(), "Fit".into()] })
    };
    let (l1, l2) = (to(&mut d, p2, 100), to(&mut d, p1, 100));
    let site = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => rect([300, 200, 400, 220]), "A" => dictionary! { "S" => "URI", "URI" => Object::string_literal("https://example.com/") } });
    for (p, list) in [
        (p1, vec![name, memo, check, pick, l1, site]),
        (p2, vec![last, l2]),
    ] {
        d.objects.insert(p, dictionary! { "Type" => "Page", "Parent" => root, "Annots" => list.into_iter().map(Object::Reference).collect::<Vec<_>>() }.into());
    }
    // The size is inherited from the page tree.
    d.objects.insert(root, dictionary! { "Type" => "Pages", "Count" => 2, "Kids" => vec![p1.into(), p2.into()], "MediaBox" => rect([0, 0, 500, 800]) }.into());
    let cat = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => root, "AcroForm" => dictionary! {
        "Fields" => vec![group.into(), memo.into(), check.into(), pick.into(), last.into()], "DA" => Object::string_literal("0 g /Helv 10 Tf"), "DR" => dictionary! { "Font" => dictionary! { "Helv" => helv } } } });
    d.trailer.set("Root", cat);
    let mut v = vec![];
    d.save_to(&mut v).unwrap();
    v
}
fn field(d: &Doc, p: u32, name: &str) -> pdf_engine::FieldInfo {
    engine()
        .annots(d.id, p)
        .unwrap()
        .into_iter()
        .filter_map(|a| a.field)
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no field {name}"))
}

#[test]
fn form_values_are_stored_and_drawn() {
    let b = form_file();
    let mut s = Session::new(2);
    for (k, v) in [
        ("person.name", "அர்விந்த் & Co"),
        ("memo", "one two three four five six seven eight"),
        ("ok", "Ja"),
        ("size", "Large"),
    ] {
        s.apply(Op::SetForm {
            name: k.into(),
            value: v.into(),
        })
        .unwrap();
    }
    s.apply(Op::Duplicate { pages: vec![1] }).unwrap();
    let out = save(&[(b.clone(), None)], s.state(), &opts()).unwrap();
    let d = open(&out, None);
    assert_eq!(field(&d, 0, "person.name").value, "அர்விந்த் & Co");
    assert_eq!(
        (
            field(&d, 0, "ok").checked,
            field(&d, 0, "ok").export.as_str()
        ),
        (true, "Ja")
    );
    assert_eq!(field(&d, 0, "size").value, "Large");
    let red = |b: &Bitmap, y: std::ops::Range<u32>| {
        y.flat_map(|y| (50..250).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let p = px(b, *x, *y);
                p[0] > 180 && p[1] < 100
            })
            .count()
    };
    let (first, copy) = (d.pic(0), d.pic(1));
    assert!(
        red(&first, 80..100) > 60,
        "typed name is drawn in the field's color"
    );
    assert_eq!(px(&first, 60, 240), [0, 0, 255], "tick is drawn");
    assert!(
        red(&copy, 80..100) > 60 && px(&copy, 60, 240) == [0, 0, 255],
        "a copy keeps the filled look"
    );
    assert!(
        engine()
            .annots(d.id, 1)
            .unwrap()
            .iter()
            .all(|a| a.field.is_none()),
        "a copy has no second set of fields"
    );
    let bad = {
        let mut s = Session::new(2);
        s.apply(Op::SetForm {
            name: "ok".into(),
            value: "nope".into(),
        })
        .unwrap();
        save(&[(b, None)], s.state(), &opts())
    };
    assert!(bad.unwrap_err().to_string().contains("no option"));
}

#[test]
fn removed_pages_take_their_fields_and_links_along() {
    let b = form_file();
    let mut s = Session::new(2);
    s.apply(Op::Delete { pages: vec![2] }).unwrap();
    let d = open(
        &save(&[(b.clone(), None)], s.state(), &opts()).unwrap(),
        None,
    );
    let l = engine().links(d.id, 0).unwrap();
    assert_eq!(
        (l.len(), l[0].uri.as_deref()),
        (1, Some("https://example.com/"))
    );
    let g = engine().geometry(d.id, 0, prio::VISIBLE).unwrap();
    assert_eq!(g.bbox, [0.0, 0.0, 500.0, 800.0], "inherited size is kept");
    // Links still work after reordering, and in pages inserted into another file.
    let mut s = Session::new(100);
    s.apply(Op::InsertFrom {
        at: 3,
        src: 1,
        indices: vec![1, 0],
    })
    .unwrap();
    let d = open(
        &save(
            &[(fixture("11_text_100p.pdf"), None), (b, None)],
            s.state(),
            &opts(),
        )
        .unwrap(),
        None,
    );
    assert_eq!(engine().links(d.id, 3).unwrap()[0].page, Some(4));
    assert_eq!(engine().links(d.id, 4).unwrap()[0].page, Some(3));
    assert_eq!(field(&d, 3, "Inserted1.second").kind, 6);
}

#[test]
fn smaller_files_look_the_same() {
    for (n, dpi) in [
        ("16_scanned_300dpi.pdf", Some(150.0)),
        ("15_image_heavy.pdf", Some(110.0)),
        ("13_embedded_fonts.pdf", None),
        ("12_text_500p.pdf", Some(150.0)),
    ] {
        let b = fixture(n);
        let old = open(&b, None);
        let o = Options {
            shrink: Some(Shrink { dpi, quality: 75 }),
            ..opts()
        };
        let t = std::time::Instant::now();
        let new = save(&[(b.clone(), None)], Session::new(old.n).state(), &o).unwrap();
        println!(
            "{n}: {} to {} KB in {} ms",
            b.len() / 1024,
            new.len() / 1024,
            t.elapsed().as_millis()
        );
        assert!(new.len() <= b.len() + b.len() / 50, "{n} grew");
        if n.starts_with("16") {
            assert!(new.len() * 2 < b.len(), "scans should shrink a lot");
        }
        let d = open(&new, None);
        assert_eq!(d.n, old.n);
        for p in [0, old.n - 1] {
            assert_eq!(d.text(p), old.text(p), "{n}");
            let (x, y) = (old.pic(p).to_rgb(), d.pic(p).to_rgb());
            let far: u64 = x.iter().zip(&y).map(|(a, b)| a.abs_diff(*b) as u64).sum();
            let mean = far as f64 / x.len() as f64;
            assert!(mean < 6.0, "{n} page {p}: mean difference {mean}");
        }
    }
}
