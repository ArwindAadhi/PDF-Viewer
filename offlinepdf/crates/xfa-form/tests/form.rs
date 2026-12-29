//! Real forms of the PDFium project (BSD licence), filled in, saved and opened again in the locked-in helper.
#![cfg(windows)]
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use xfa_form::Form;

fn samples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/xfa")
}
fn engine() -> PathBuf {
    std::fs::canonicalize(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/native/forms/pdfium.dll"),
    )
    .map(|p| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\")))
    .expect("run scripts/get-xfa-engine.sh")
}
fn open(b: &[u8]) -> (Form, Value) {
    let b = document_editor::xfa::divided(b.to_vec(), None).unwrap();
    Form::open(
        Path::new(env!("CARGO_BIN_EXE_xfa-form-host")),
        "",
        &engine(),
        b,
        None,
    )
    .unwrap()
}
fn sample(n: &str) -> Vec<u8> {
    std::fs::read(samples().join(n)).unwrap()
}
fn event(f: &mut Form, v: Value) -> Value {
    let mut v = v;
    v["op"] = "event".into();
    let mut r = f.request(v, vec![]).unwrap().0;
    while r.get("ask").is_some() {
        r = f
            .request(json!({ "op": "answer", "value": 1 }), vec![])
            .unwrap()
            .0;
    }
    r
}
fn fill(f: &mut Form, x: f32, y: f32, text: &str) {
    let r = event(f, json!({ "kind": "down", "page": 0, "x": x, "y": y }));
    assert!(r["field"].as_i64().unwrap() >= 0, "a field: {r}");
    event(f, json!({ "kind": "up", "page": 0, "x": x, "y": y }));
    event(f, json!({ "kind": "type", "text": text }));
}
fn data(f: &mut Form) -> (bool, Vec<u8>) {
    let (v, d) = f.request(json!({ "op": "data" }), vec![]).unwrap();
    (v["changed"] == true, d)
}
fn picture(f: &mut Form) -> Vec<u8> {
    // The cursor may have left a highlight.
    event(f, json!({ "kind": "leave" }));
    event(f, json!({ "kind": "move", "page": 0, "x": 1, "y": 1 }));
    f.request(json!({ "op": "render", "page": 0, "width": 900 }), vec![])
        .unwrap()
        .1
}
fn different(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len());
    a.chunks(4)
        .zip(b.chunks(4))
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 40))
        .count()
}

#[test]
fn filled_forms_look_the_same_after_saving() {
    // place of an empty or half filled field on the first page, from the top left corner
    for (name, x, y) in [
        ("email_recommended.pdf", 150.0, 240.0),
        ("calc.pdf", 60.0, 125.0),
        ("xfa_multiline_textfield.pdf", 200.0, 60.0),
    ] {
        let bytes = sample(name);
        let (mut f, v) = open(&bytes);
        assert_eq!(v["pages"].as_array().unwrap().len(), 1, "{name}");
        println!("{name} {}", v["pages"]);
        let empty = picture(&mut f);
        assert!(!data(&mut f).0, "{name}: nothing was filled in yet");
        fill(&mut f, x, y, "Hello 12 தமிழ்");
        let full = picture(&mut f);
        if let Ok(d) = std::env::var("SHOTS") {
            let head = format!(
                "P7\nWIDTH 900\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
                full.len() / 3600
            );
            std::fs::write(
                Path::new(&d).join(name.replace(".pdf", ".pam")),
                [head.as_bytes(), &full].concat(),
            )
            .unwrap();
        }
        assert!(different(&empty, &full) > 50, "{name}: the text is visible");
        let (changed, d) = data(&mut f);
        let xml = String::from_utf8(d.clone()).unwrap();
        assert!(changed && xml.contains("Hello 12 தமிழ்</"), "{name}: {xml}");
        // Saving twice must not move anything either.
        let saved = document_editor::xfa::with_data(&bytes, None, &d).unwrap();
        let (mut g, _) = open(&saved);
        assert_eq!(different(&full, &picture(&mut g)), 0, "{name}");
        let (changed, e) = data(&mut g);
        assert!(!changed && e == d, "{name}");
        let again = document_editor::xfa::with_data(&saved, None, &e).unwrap();
        let (mut h, _) = open(&again);
        assert_eq!(different(&full, &picture(&mut h)), 0, "{name}");
    }
}
#[test]
fn calculations_questions_and_new_rows() {
    let bytes = sample("calc.pdf");
    let (mut f, _) = open(&bytes);
    fill(&mut f, 60.0, 40.0, "12");
    fill(&mut f, 160.0, 40.0, "30");
    fill(&mut f, 60.0, 125.0, "first");
    let xml = |f: &mut Form| String::from_utf8(data(f).1).unwrap();
    let x = xml(&mut f);
    assert!(x.contains("<Sum>42</Sum>"), "{x}");
    // Eight more rows need a second page.
    for _ in 0..8 {
        for kind in ["down", "up"] {
            event(
                &mut f,
                json!({ "kind": kind, "page": 0, "x": 180, "y": 80 }),
            );
        }
    }
    let (d, before) = (data(&mut f).1, picture(&mut f));
    let saved = document_editor::xfa::with_data(&bytes, None, &d).unwrap();
    let (mut g, v) = open(&saved);
    println!("{}", v["pages"]);
    assert_eq!(v["pages"].as_array().unwrap().len(), 2);
    assert_eq!(different(&before, &picture(&mut g)), 0);
    // The form asks; "No" keeps the numbers, "Yes" clears them.
    for (answer, kept) in [(3, true), (4, false)] {
        event(
            &mut g,
            json!({ "kind": "down", "page": 0, "x": 60, "y": 80 }),
        );
        let r = g
            .request(
                json!({ "op": "event", "kind": "up", "page": 0, "x": 60, "y": 80 }),
                vec![],
            )
            .unwrap()
            .0;
        assert_eq!(r["ask"]["text"], "Clear the numbers?", "{r}");
        assert!(g.request(json!({ "op": "data" }), vec![]).is_err());
        g.request(json!({ "op": "answer", "value": answer }), vec![])
            .unwrap();
        assert_eq!(xml(&mut g).contains("<Sum>42</Sum>"), kept);
    }
}
#[test]
fn undo_copy_and_paste() {
    let (mut f, _) = open(&sample("email_recommended.pdf"));
    fill(&mut f, 150.0, 240.0, "one");
    event(&mut f, json!({ "kind": "paste", "text": " two" }));
    event(&mut f, json!({ "kind": "all" }));
    assert_eq!(event(&mut f, json!({ "kind": "copy" }))["text"], "one two");
    event(&mut f, json!({ "kind": "paste", "text": "" }));
    assert!(!String::from_utf8(data(&mut f).1).unwrap().contains("one"));
}
#[test]
fn the_helper_can_reach_nothing() {
    let (mut f, _) = open(&sample("email_recommended.pdf"));
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let own = dir.join("private.txt");
    std::fs::write(&own, "private").unwrap();
    let q = json!({ "op": "probe", "file": own, "target": dir.join("made.txt"), "address": server.local_addr().unwrap().to_string() });
    let (v, _) = f.request(q, vec![]).unwrap();
    assert_eq!(
        v,
        json!({ "read": false, "write": false, "net": false, "run": false })
    );
}
#[test]
fn a_form_that_hangs_or_is_damaged_does_no_harm() {
    let (mut f, _) = open(&sample("email_recommended.pdf"));
    f.set_patience(Duration::from_millis(300));
    let t = Instant::now();
    assert!(f
        .request(json!({ "op": "hang" }), vec![])
        .unwrap_err()
        .contains("too long"));
    assert!(
        f.request(json!({ "op": "data" }), vec![]).is_err() && t.elapsed() < Duration::from_secs(3)
    );

    let b = sample("email_recommended.pdf");
    let mut seed = 7u64;
    let (mut opened, mut refused) = (0, 0);
    for _ in 0..25 {
        let mut x = b.clone();
        for _ in 0..40 {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let i = (seed >> 33) as usize % x.len();
            x[i] = (seed >> 20) as u8;
        }
        match Form::open(
            Path::new(env!("CARGO_BIN_EXE_xfa-form-host")),
            "",
            &engine(),
            x,
            None,
        ) {
            Ok((mut f, _)) => {
                opened += 1;
                let _ = f.request(json!({ "op": "render", "page": 0, "width": 300 }), vec![]);
            }
            Err(_) => refused += 1,
        }
    }
    println!("{opened} opened, {refused} refused");
}
