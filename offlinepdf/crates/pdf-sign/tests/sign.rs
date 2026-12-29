//! Signs synthetic documents with throw-away certificates; checked by the app's own reader and by OpenSSL and qpdf.
#![cfg(windows)]
use document_editor::sign::{empty_fields, prepare, Place, Request};
use lopdf::{dictionary, Document, Object, Stream};
use pdf_inspect::{load, signatures, Signature};
use pdf_sign::{create_self_signed, Error, Store};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

struct Pictures;
impl document_editor::Host for Pictures {
    fn repaired(&self, _: usize) -> Result<Vec<u8>, String> {
        Err("no".into())
    }
    fn image(&self, _: &str) -> Result<Vec<u8>, String> {
        // 1 x 1, red
        Ok(vec![
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 218, 99, 248, 207,
            192, 0, 0, 3, 1, 1, 0, 247, 3, 65, 67, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ])
    }
}
fn root() -> PathBuf {
    std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).unwrap()
}
fn fixture(n: &str) -> Vec<u8> {
    std::fs::read(root().join("benchmark/fixtures").join(n)).unwrap()
}
fn pfx() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| {
        create_self_signed(
            "Synthetic \"Test\" Signer, தமிழ்",
            "signer@example.test",
            "pässword",
        )
        .unwrap()
    })
}
fn request<'a>(place: Option<Place>, field: Option<&str>, room: usize) -> Request<'a> {
    Request {
        place,
        field: field.map(String::from),
        name: "Synthetic Signer".into(),
        reason: "Agreed (test) தமிழ்".into(),
        location: "Here".into(),
        now: "D:20260101120000Z".into(),
        date: "1 Jan 2026".into(),
        image: None,
        host: &Pictures,
        room,
    }
}
fn sign_with(
    store: &Store,
    b: Vec<u8>,
    pw: Option<&str>,
    place: Option<Place>,
    field: Option<&str>,
) -> Vec<u8> {
    let c = store.find(&store.list()[0].id).unwrap();
    let p = prepare(b, pw, &request(place, field, c.room())).unwrap();
    let s = c.sign(p.parts(), 0).unwrap();
    p.finish(&s).unwrap()
}
fn sign(b: Vec<u8>, pw: Option<&str>, place: Option<Place>, field: Option<&str>) -> Vec<u8> {
    sign_with(
        &Store::from_file(pfx(), "pässword").unwrap(),
        b,
        pw,
        place,
        field,
    )
}
fn check(b: &[u8], pw: Option<&str>) -> Vec<Signature> {
    signatures(b, &load(b, pw).unwrap())
}
fn box_at(page: usize, turn: u8) -> Option<Place> {
    Some(Place {
        page,
        rect: [60.0, 60.0, 260.0, 120.0],
        turn,
    })
}
fn openssl() -> &'static str {
    [
        "C:/Program Files/Git/mingw64/bin/openssl.exe",
        "C:/Program Files/Git/usr/bin/openssl.exe",
    ]
    .into_iter()
    .find(|p| Path::new(p).exists())
    .unwrap_or("openssl")
}
fn dir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pdf-sign-{n}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn tool(exe: &str, d: &Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(exe)
        .current_dir(d)
        .args(args)
        .output()
        .unwrap();
    (
        o.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}
/// The last signature, taken out by hand and checked by OpenSSL; and the whole file by qpdf.
fn independent(n: &str, b: &[u8], pw: Option<&str>) {
    let d = dir(n);
    let at = b.windows(10).rposition(|w| w == b"/ByteRange").unwrap();
    let r: Vec<usize> = String::from_utf8_lossy(&b[at + 11..at + 70])
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|x| x.parse().ok())
        .take(4)
        .collect();
    let (a, e) = (r[1], r[2]);
    assert_eq!(e + r[3], b.len(), "everything is signed");
    std::fs::write(d.join("data"), [&b[..a], &b[e..]].concat()).unwrap();
    let hex = &b[a + 1..e - 1];
    let sig: Vec<u8> = hex
        .chunks(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
        .collect();
    std::fs::write(d.join("s.der"), &sig).unwrap();
    // Its own certificates serve as trusted ones, since they are made up.
    let (ok, t) = tool(
        openssl(),
        &d,
        &[
            "pkcs7",
            "-inform",
            "DER",
            "-in",
            "s.der",
            "-print_certs",
            "-out",
            "certs.pem",
        ],
    );
    assert!(ok, "{n}: {t}");
    let args = [
        "cms",
        "-verify",
        "-binary",
        "-inform",
        "DER",
        "-in",
        "s.der",
        "-content",
        "data",
        "-CAfile",
        "certs.pem",
        "-purpose",
        "any",
        "-cades",
        "-out",
        "out",
    ];
    let (ok, t) = tool(openssl(), &d, &args);
    assert!(ok, "{n}: {t}");
    // One changed byte must be noticed there as well.
    let mut x = std::fs::read(d.join("data")).unwrap();
    x[a / 2] ^= 1;
    std::fs::write(d.join("data"), x).unwrap();
    assert!(!tool(openssl(), &d, &args).0);
    std::fs::write(d.join("f.pdf"), b).unwrap();
    let pw = format!("--password={}", pw.unwrap_or(""));
    let (ok, t) = tool(
        root()
            .join("offlinepdf/src-tauri/native/qpdf/qpdf.exe")
            .to_str()
            .unwrap(),
        &d,
        &["--check", &pw, "f.pdf"],
    );
    assert!(ok, "{n}: {t}");
    std::fs::remove_dir_all(d).unwrap();
}
fn good(s: &Signature) {
    assert_eq!((s.intact, s.whole_file), (Some(true), true), "{s:?}");
}
fn picture(b: &[u8], pw: Option<&str>, page: u32) -> Vec<u8> {
    use pdf_engine::{prio, Engine, RenderSpec};
    static E: OnceLock<Engine> = OnceLock::new();
    let e = E.get_or_init(|| {
        Engine::start(&root().join("offlinepdf/src-tauri/native/pdfium.dll")).unwrap()
    });
    let (id, _) = e.open_bytes(b.to_vec(), pw).unwrap();
    let p = e
        .render(
            id,
            RenderSpec::new(page, 595, 842),
            prio::VISIBLE,
            Default::default(),
        )
        .unwrap()
        .to_rgb();
    e.close(id);
    p
}

#[test]
fn the_certificate_file_is_new_protected_and_only_for_signing() {
    assert_eq!(
        Store::from_file(pfx(), "wrong").err(),
        Some(Error::Password)
    );
    assert!(Store::from_file(b"nothing", "x").is_err());
    let l = Store::from_file(pfx(), "pässword").unwrap().list();
    assert_eq!(
        (l.len(), l[0].name.as_str(), l[0].self_signed, l[0].expired),
        (1, "Synthetic \"Test\" Signer, தமிழ்", true, false)
    );
    let d = dir("pfx");
    std::fs::write(d.join("c.pfx"), pfx()).unwrap();
    std::fs::write(d.join("pw"), "pässword\n").unwrap();
    let (ok, t) = tool(
        openssl(),
        &d,
        &[
            "pkcs12", "-in", "c.pfx", "-passin", "file:pw", "-nokeys", "-info", "-out", "c.pem",
        ],
    );
    assert!(ok && t.contains("AES-256-CBC"), "{t}");
    let (_, t) = tool(openssl(), &d, &["x509", "-in", "c.pem", "-noout", "-text"]);
    for w in [
        "Digital Signature, Non Repudiation",
        "3072 bit",
        "sha256WithRSAEncryption",
    ] {
        assert!(t.contains(w), "{w}: {t}");
    }
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn no_key_stays_behind_in_windows() {
    let keys = || {
        ["Microsoft/Crypto/Keys", "Microsoft/Crypto/RSA"]
            .iter()
            .map(|p| {
                let d = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join(p);
                let sub = std::fs::read_dir(&d).into_iter().flatten().flatten();
                sub.map(|f| 1 + std::fs::read_dir(f.path()).map_or(0, Iterator::count))
                    .sum::<usize>()
            })
            .collect::<Vec<_>>()
    };
    let before = keys();
    let p = create_self_signed("Another", "", "x").unwrap();
    sign_with(
        &Store::from_file(&p, "x").unwrap(),
        fixture("11_text_100p.pdf"),
        None,
        None,
        None,
    );
    assert_eq!(keys(), before);
}
#[test]
fn invisible_then_visible_and_both_stay_valid() {
    let was = fixture("11_text_100p.pdf");
    let one = sign(was.clone(), None, None, None);
    assert!(
        one.starts_with(&was),
        "not one byte of the original changes"
    );
    let s = check(&one, None);
    good(&s[0]);
    assert_eq!(
        (s[0].signer.as_deref(), s[0].trusted),
        (Some("Synthetic \"Test\" Signer, தமிழ்"), Some(false))
    );
    assert_eq!(s[0].reason.as_deref(), Some("Agreed (test) தமிழ்"));
    independent("one", &one, None);
    assert_eq!(
        picture(&one, None, 0),
        picture(&was, None, 0),
        "nothing to see"
    );

    let two = sign(one.clone(), None, box_at(2, 0), None);
    assert!(two.starts_with(&one));
    let s = check(&two, None);
    assert_eq!(
        s.iter()
            .map(|s| (s.field.as_str(), s.intact, s.whole_file))
            .collect::<Vec<_>>(),
        [
            ("Signature1", Some(true), false),
            ("Signature2", Some(true), true)
        ]
    );
    independent("two", &two, None);
    assert_ne!(picture(&two, None, 2), picture(&was, None, 2), "visible");
    assert_eq!(picture(&two, None, 3), picture(&was, None, 3));

    // A change inside the signed part is noticed.
    let mut bad = two.clone();
    let at = was.len() / 2;
    bad[at] ^= 1;
    if let Ok(d) = load(&bad, None) {
        assert!(signatures(&bad, &d).iter().all(|s| s.intact == Some(false)));
    }
    // So is something added afterwards: the last signature no longer covers the whole file.
    let mut more = Document::load_mem(&two).unwrap();
    let id = more.add_object(dictionary! { "X" => 1 });
    let mut b = two.clone();
    let at = b.len();
    b.extend(format!("{} 0 obj\n<</X 1>>\nendobj\nxref\n{} 1\n{at:010} 00000 n \ntrailer\n<</Size {}/Root {} 0 R/Prev {}>>\nstartxref\n{}\n%%EOF\n", id.0, id.0, id.0 + 1, more.trailer.get(b"Root").unwrap().as_reference().unwrap().0, more.xref_start, at + format!("{} 0 obj\n<</X 1>>\nendobj\n", id.0).len()).bytes());
    let s = check(&b, None);
    assert!(
        s.iter().all(|s| s.intact == Some(true) && !s.whole_file),
        "{s:?}"
    );
}
#[test]
fn files_with_compressed_tables_and_linearized_files() {
    let mut d = Document::load_mem(&fixture("11_text_100p.pdf")).unwrap();
    let mut modern = vec![];
    d.save_modern(&mut modern).unwrap();
    for (n, b) in [("modern", modern), ("linear", fixture("05_linearized.pdf"))] {
        let s = sign(b.clone(), None, box_at(0, 0), None);
        assert!(s.starts_with(&b));
        good(&check(&s, None)[0]);
        independent(n, &s, None);
        let again = sign(s, None, None, None);
        let c = check(&again, None);
        assert_eq!(
            (c.len(), c[0].intact, c[1].whole_file),
            (2, Some(true), true),
            "{n}"
        );
        assert_ne!(picture(&again, None, 0), picture(&b, None, 0));
    }
}
#[test]
fn protected_files_stay_protected() {
    let b = fixture("07_password_protected.pdf");
    let pw = Some("offline123");
    let s = sign(b.clone(), pw, box_at(0, 0), None);
    let c = check(&s, pw);
    good(&c[0]);
    assert_eq!(
        c[0].reason.as_deref(),
        Some("Agreed (test) தமிழ்"),
        "texts are encrypted and read back"
    );
    assert!(
        !s.windows(16).any(|w| w == b"Synthetic Signer"),
        "the name is not readable without the password"
    );
    assert_ne!(picture(&s, pw, 0), picture(&b, pw, 0));
    independent("locked", &s, pw);
}
/// One page with a form: an empty signature field on a page that is turned by 90 degrees.
fn with_field(p: Option<i64>) -> Vec<u8> {
    let mut d = Document::with_version("1.7");
    let pages = d.new_object_id();
    let c = d.add_object(Stream::new(
        dictionary! {},
        b"0 0 1 rg 0 0 20 20 re f".to_vec(),
    ));
    let page = d.new_object_id();
    let w = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig", "T" => Object::string_literal("here"), "Rect" => vec![50.into(), 50.into(), 250.into(), 110.into()], "P" => page });
    d.objects.insert(page, dictionary! { "Type" => "Page", "Parent" => pages, "Contents" => c, "Resources" => dictionary! {}, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Annots" => vec![w.into()] }.into());
    d.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }.into(),
    );
    let mut cat = dictionary! { "Type" => "Catalog", "Pages" => pages, "AcroForm" => dictionary! { "Fields" => vec![w.into()] } };
    if let Some(p) = p {
        let s = d.add_object(dictionary! { "Type" => "Sig", "Reference" => vec![dictionary! { "TransformMethod" => "DocMDP", "TransformParams" => dictionary! { "P" => p } }.into()] });
        cat.set("Perms", dictionary! { "DocMDP" => s });
    }
    let root = d.add_object(cat);
    d.trailer.set("Root", root);
    let mut b = vec![];
    d.save_to(&mut b).unwrap();
    b
}
#[test]
fn an_empty_field_of_the_document_is_filled_once() {
    let b = with_field(Some(2));
    assert_eq!(empty_fields(&b, None).unwrap(), ["here"]);
    let s = sign(b.clone(), None, None, Some("here"));
    let c = check(&s, None);
    good(&c[0]);
    assert_eq!((c.len(), c[0].field.as_str()), (1, "here"));
    assert!(empty_fields(&s, None).unwrap().is_empty());
    assert_ne!(picture(&s, None, 0), picture(&b, None, 0));
    independent("field", &s, None);
    assert!(
        prepare(s, None, &request(None, Some("here"), 9000)).is_err(),
        "never signed over"
    );
}
#[test]
fn what_cannot_be_signed_is_refused() {
    let e = prepare(with_field(Some(1)), None, &request(None, None, 9000))
        .err()
        .unwrap();
    assert!(e.to_string().contains("certified"), "{e}");
    let damaged = fixture("08_damaged_xref.pdf");
    assert!(matches!(
        prepare(damaged, None, &request(None, None, 9000)),
        Err(document_editor::Error::Unsuited)
    ));
    let p = prepare(with_field(None), None, &request(None, None, 100)).unwrap();
    assert!(p.finish(&[1; 101]).is_err());
}
#[test]
fn a_picture_and_turned_pages() {
    for turn in 0..4 {
        let store = Store::from_file(pfx(), "pässword").unwrap();
        let c = store.find(&store.list()[0].id).unwrap();
        let mut r = request(box_at(0, turn), None, c.room());
        r.image = Some("x".into());
        let p = prepare(with_field(None), None, &r).unwrap();
        let s = c.sign(p.parts(), 0).unwrap();
        let b = p.finish(&s).unwrap();
        good(&check(&b, None)[0]);
        let px = picture(&b, None, 0);
        assert!(
            px.chunks(3)
                .filter(|c| c[0] > 200 && c[1] < 60 && c[2] < 60)
                .count()
                > 300,
            "red picture, turn {turn}"
        );
        if let Some(d) = std::env::var_os("SHOTS") {
            std::fs::write(Path::new(&d).join(format!("turn{turn}.pdf")), &b).unwrap();
        }
    }
}
#[test]
fn elliptic_keys_and_issued_certificates() {
    let d = dir("ec");
    let run = |a: &[&str]| {
        let (ok, t) = tool(openssl(), &d, a);
        assert!(ok, "{a:?}: {t}");
    };
    std::fs::write(
        d.join("x"),
        "keyUsage=critical,nonRepudiation\nbasicConstraints=CA:false\n",
    )
    .unwrap();
    run(&[
        "req",
        "-x509",
        "-newkey",
        "rsa:2048",
        "-nodes",
        "-keyout",
        "ca.key",
        "-out",
        "ca.pem",
        "-days",
        "30",
        "-subj",
        "/CN=Synthetic Authority",
    ]);
    run(&[
        "ecparam",
        "-name",
        "prime256v1",
        "-genkey",
        "-noout",
        "-out",
        "e.key",
    ]);
    run(&[
        "req",
        "-new",
        "-key",
        "e.key",
        "-subj",
        "/CN=Synthetic Curve",
        "-out",
        "e.csr",
    ]);
    run(&[
        "x509",
        "-req",
        "-in",
        "e.csr",
        "-CA",
        "ca.pem",
        "-CAkey",
        "ca.key",
        "-CAcreateserial",
        "-days",
        "30",
        "-extfile",
        "x",
        "-out",
        "e.pem",
    ]);
    run(&[
        "pkcs12",
        "-export",
        "-in",
        "e.pem",
        "-inkey",
        "e.key",
        "-certfile",
        "ca.pem",
        "-passout",
        "pass:test",
        "-out",
        "e.pfx",
    ]);
    let store = Store::from_file(&std::fs::read(d.join("e.pfx")).unwrap(), "test").unwrap();
    let l = store.list();
    assert_eq!(
        (
            l.len(),
            l[0].name.as_str(),
            l[0].issuer.as_str(),
            l[0].self_signed
        ),
        (1, "Synthetic Curve", "Synthetic Authority", false)
    );
    let b = sign_with(&store, fixture("11_text_100p.pdf"), None, None, None);
    let s = check(&b, None);
    good(&s[0]);
    assert_eq!(s[0].issuer.as_deref(), Some("Synthetic Authority"));
    independent("curve", &b, None);
    // A certificate that is only for something else is not offered.
    std::fs::write(d.join("y"), "keyUsage=critical,keyEncipherment\n").unwrap();
    run(&[
        "x509",
        "-req",
        "-in",
        "e.csr",
        "-CA",
        "ca.pem",
        "-CAkey",
        "ca.key",
        "-CAcreateserial",
        "-days",
        "30",
        "-extfile",
        "y",
        "-out",
        "n.pem",
    ]);
    run(&[
        "pkcs12",
        "-export",
        "-in",
        "n.pem",
        "-inkey",
        "e.key",
        "-passout",
        "pass:test",
        "-out",
        "n.pfx",
    ]);
    assert!(
        Store::from_file(&std::fs::read(d.join("n.pfx")).unwrap(), "test")
            .unwrap()
            .list()
            .is_empty()
    );
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn expired_certificates_do_not_sign() {
    let d = dir("old");
    let run = |a: &[&str]| {
        let (ok, t) = tool(openssl(), &d, a);
        assert!(ok, "{a:?}: {t}");
    };
    run(&[
        "req",
        "-x509",
        "-newkey",
        "rsa:2048",
        "-nodes",
        "-keyout",
        "k",
        "-out",
        "c",
        "-not_before",
        "20200101000000Z",
        "-not_after",
        "20210101000000Z",
        "-subj",
        "/CN=Old",
    ]);
    run(&[
        "pkcs12",
        "-export",
        "-in",
        "c",
        "-inkey",
        "k",
        "-passout",
        "pass:test",
        "-out",
        "o.pfx",
    ]);
    let store = Store::from_file(&std::fs::read(d.join("o.pfx")).unwrap(), "test").unwrap();
    let l = store.list();
    assert!(l[0].expired && l[0].until == "2021-01-01", "{l:?}");
    assert!(store.find(&l[0].id).unwrap().sign([b"a", b"b"], 0).is_err());
    std::fs::remove_dir_all(d).unwrap();
}
