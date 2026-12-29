//! Synthetic PDFs. Signatures are made with OpenSSL (part of Git for Windows) and a throw-away certificate.
use lopdf::{dictionary, Document, Object, Stream};
use pdf_inspect::{attachment, load, report, signatures};
use std::path::{Path, PathBuf};
use std::process::Command;

fn base() -> Document {
    let mut d = Document::with_version("1.7");
    let font = d.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let c = d.add_object(Stream::new(
        dictionary! {},
        b"BT /F 12 Tf 40 300 Td (Hello) Tj ET".to_vec(),
    ));
    let pages = d.new_object_id();
    let page = d.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "Contents" => c });
    // Resources are inherited from the parent on purpose.
    d.objects.insert(pages, dictionary! {
        "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1, "MediaBox" => vec![0.into(), 0.into(), 400.into(), 400.into()],
        "Resources" => dictionary! { "Font" => dictionary! { "F" => font } },
    }.into());
    let root = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    d.trailer.set("Root", root);
    d
}
fn bytes(d: &mut Document) -> Vec<u8> {
    let mut b = vec![];
    d.save_to(&mut b).unwrap();
    b
}

#[test]
fn fonts_files_scripts_and_structure_are_reported() {
    let mut d = base();
    let f = d.add_object(Stream::new(
        dictionary! { "Type" => "EmbeddedFile" },
        b"secret plan".to_vec(),
    ));
    let spec = d.add_object(dictionary! { "Type" => "Filespec", "UF" => Object::string_literal("..\\..\\evil?.txt"), "EF" => dictionary! { "F" => f } });
    let names =
        d.add_object(dictionary! { "Names" => vec![Object::string_literal("a"), spec.into()] });
    let js = d.add_object(
        dictionary! { "S" => "JavaScript", "JS" => Object::string_literal("app.alert(1)") },
    );
    let tree = d.new_object_id();
    let fig = d.add_object(dictionary! { "Type" => "StructElem", "S" => "Figure", "P" => tree });
    let h = d.add_object(dictionary! { "Type" => "StructElem", "S" => "Title1", "P" => tree });
    d.objects.insert(tree, dictionary! { "Type" => "StructTreeRoot", "K" => vec![fig.into(), h.into()], "RoleMap" => dictionary! { "Title1" => "H1" } }.into());
    let c = d.catalog_mut().unwrap();
    c.set("Names", dictionary! { "EmbeddedFiles" => names });
    c.set("OpenAction", js);
    c.set("StructTreeRoot", tree);
    c.set("MarkInfo", dictionary! { "Marked" => true });
    c.set("Lang", Object::string_literal("en-US"));
    c.set("Extra", Object::Reference((999, 0)));
    let b = bytes(&mut d);
    let d = load(&b, None).unwrap();
    let r = report(&d, false);
    assert_eq!(
        (
            r.fonts.len(),
            r.fonts[0].name.as_str(),
            r.fonts[0].embedded,
            r.fonts[0].pages.clone()
        ),
        (1, "Helvetica", false, vec![1])
    );
    assert_eq!(
        (r.files.len(), r.files[0].name.as_str(), r.files[0].size),
        (1, "evil_.txt", Some(11))
    );
    assert_eq!(
        attachment(&d, 0).unwrap(),
        ("evil_.txt".into(), b"secret plan".to_vec())
    );
    assert!(attachment(&d, 1).is_err());
    assert_eq!((r.scripts, r.missing_objects, r.broken_streams), (1, 1, 0));
    let a = r.access;
    assert_eq!(
        (
            a.tagged,
            a.language.as_deref(),
            a.headings,
            a.figures,
            a.figures_without_text
        ),
        (true, Some("en-US"), 1, 1, 1)
    );
    assert_eq!(r.pdfa.claims, None);
    assert!(r.pdfa.problems.iter().any(|p| p.contains("fonts")));
}

#[test]
fn a_loop_in_the_file_does_not_hang() {
    let mut d = base();
    let n = d.new_object_id();
    d.objects
        .insert(n, dictionary! { "Kids" => vec![n.into(), n.into()] }.into());
    d.catalog_mut()
        .unwrap()
        .set("Names", dictionary! { "EmbeddedFiles" => n });
    let b = bytes(&mut d);
    let t = std::time::Instant::now();
    assert_eq!(report(&load(&b, None).unwrap(), false).files.len(), 0);
    assert!(t.elapsed().as_secs() < 2, "{:?}", t.elapsed());
}

fn openssl(dir: &Path, args: &[&str]) {
    let exe = [
        "C:/Program Files/Git/mingw64/bin/openssl.exe",
        "C:/Program Files/Git/usr/bin/openssl.exe",
    ]
    .into_iter()
    .find(|p| Path::new(p).exists())
    .unwrap_or("openssl");
    let o = Command::new(exe)
        .current_dir(dir)
        .args(args)
        .output()
        .expect("OpenSSL is needed for this test");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}
/// One page with a signature over everything except the signature itself.
fn signed(dir: &Path) -> Vec<u8> {
    let mut d = base();
    let sig = d.add_object(dictionary! {
        "Type" => "Sig", "Filter" => "Adobe.PPKLite", "SubFilter" => "adbe.pkcs7.detached", "Reason" => Object::string_literal("Test"),
        "ByteRange" => vec![0.into(), 1111111111.into(), 1222222222.into(), 1333333333.into()],
        "Contents" => Object::String(vec![0; 4000], lopdf::StringFormat::Hexadecimal),
    });
    let field = d.add_object(
        dictionary! { "FT" => "Sig", "T" => Object::string_literal("sig1"), "V" => sig },
    );
    d.catalog_mut().unwrap().set(
        "AcroForm",
        dictionary! { "Fields" => vec![field.into()], "SigFlags" => 3 },
    );
    let mut b = bytes(&mut d);
    let find = |b: &[u8], n: &[u8]| b.windows(n.len()).position(|w| w == n).unwrap();
    let a = find(&b, &[b'0'; 8000]) - 1;
    let e = a + 8002;
    for (from, to) in [
        ("1111111111", a),
        ("1222222222", e),
        ("1333333333", b.len() - e),
    ] {
        let at = find(&b, from.as_bytes());
        b[at..at + 10].copy_from_slice(format!("{to:<10}").as_bytes());
    }
    std::fs::write(dir.join("data"), [&b[..a], &b[e..]].concat()).unwrap();
    openssl(
        dir,
        &[
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-keyout",
            "k.pem",
            "-out",
            "c.pem",
            "-days",
            "30",
            "-subj",
            "/CN=Synthetic Signer",
        ],
    );
    openssl(
        dir,
        &[
            "cms", "-sign", "-binary", "-in", "data", "-signer", "c.pem", "-inkey", "k.pem",
            "-outform", "DER", "-out", "s.der", "-md", "sha256",
        ],
    );
    let hex: String = std::fs::read(dir.join("s.der"))
        .unwrap()
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect();
    b[a + 1..a + 1 + hex.len()].copy_from_slice(hex.as_bytes());
    b
}
fn dir() -> PathBuf {
    let p = std::env::temp_dir().join(format!("pdf-inspect-{}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn signatures_intact_changed_extended_and_faked() {
    let dir = dir();
    let good = signed(&dir);
    let check = |b: &[u8]| signatures(b, &load(b, None).unwrap()).remove(0);
    let s = check(&good);
    assert_eq!(
        (s.intact, s.whole_file, s.trusted),
        (Some(true), true, Some(false)),
        "{s:?}"
    );
    assert_eq!(
        (s.signer.as_deref(), s.field.as_str()),
        (Some("Synthetic Signer"), "sig1")
    );

    let at = good.windows(5).position(|w| w == b"Hello").unwrap();
    let mut changed = good.clone();
    changed[at] = b'J';
    assert_eq!(check(&changed).intact, Some(false));

    // Something appended after signing: the signed part is intact, but it is not the whole file.
    let mut longer = good.clone();
    longer.extend(b"\n% added later\n");
    let tail = good.windows(9).rposition(|w| w == b"startxref").unwrap();
    longer.extend(&good[tail..]);
    let s = check(&longer);
    assert_eq!((s.intact, s.whole_file), (Some(true), false), "{s:?}");

    // A wider gap would hide changed content from the signature.
    let mut fake = good.clone();
    let r = good.windows(10).position(|w| w == b"/ByteRange").unwrap();
    let digit = r + good[r..].iter().position(|c| *c == b'[').unwrap() + 1;
    let first = digit + good[digit..].iter().position(|c| *c == b' ').unwrap() + 1;
    fake[first..first + 2].copy_from_slice(b"10");
    assert_ne!(check(&fake).intact, Some(true));
    let _ = std::fs::remove_dir_all(dir);
}
