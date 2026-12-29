use pdf_engine::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

fn engine() -> Engine {
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(|| {
        Engine::start(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/native/pdfium.dll"),
        )
        .unwrap()
    })
    .clone()
}
fn fx(n: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../benchmark/fixtures")
        .join(n)
}
fn no() -> Arc<AtomicBool> {
    Arc::default()
}
fn ink(b: &Bitmap) -> usize {
    b.data.iter().filter(|v| **v < 128).count()
}

#[test]
fn opens_and_renders_every_fixture() {
    let e = engine();
    for (f, pages, pw) in [
        ("01_ordinary.pdf", 12, None),
        ("02_large_1200p.pdf", 1200, None),
        ("03_huge_110mb.pdf", 60, None),
        ("04_scanned_image_only.pdf", 20, None),
        ("05_linearized.pdf", 40, None),
        ("07_password_protected.pdf", 5, Some("offline123")),
        ("08_damaged_xref.pdf", 8, None),
        ("12_text_500p.pdf", 500, None),
        ("13_embedded_fonts.pdf", 12, None),
        ("17_mixed_sizes.pdf", 8, None),
    ] {
        let (id, n) = e
            .open_file(&fx(f), pw)
            .unwrap_or_else(|x| panic!("{f}: {x}"));
        assert_eq!(n, pages, "{f}");
        for p in [0, n - 1] {
            let b = e
                .render(id, RenderSpec::new(p, 300, 400), prio::VISIBLE, no())
                .unwrap();
            assert!(b.complete && ink(&b) > 20, "{f} page {p} is blank");
        }
        e.close_wait(id);
        assert_eq!(e.info(id).unwrap_err(), PdfError::Closed);
    }
}

#[test]
fn password_and_bad_files_give_typed_errors() {
    let e = engine();
    let p = fx("07_password_protected.pdf");
    assert_eq!(
        e.open_file(&p, None).unwrap_err(),
        PdfError::PasswordRequired
    );
    assert_eq!(
        e.open_file(&p, Some("wrong")).unwrap_err(),
        PdfError::PasswordRequired
    );
    assert!(matches!(
        e.open_file(&fx("missing.pdf"), None),
        Err(PdfError::Io(_))
    ));
    assert_eq!(
        e.open_bytes(b"not a pdf at all".to_vec(), None)
            .unwrap_err(),
        PdfError::Damaged
    );
    let mut cut = std::fs::read(fx("11_text_100p.pdf")).unwrap();
    cut.truncate(cut.len() / 3);
    let _ = e.open_bytes(cut, None).map(|(id, _)| e.close(id));
}

#[test]
fn text_outline_info() {
    let e = engine();
    let (id, _) = e.open_file(&fx("11_text_100p.pdf"), None).unwrap();
    let t = e.text(id, 41, prio::INTERACTIVE).unwrap();
    assert!(t.string().contains("uniqueword42"));
    assert_eq!(t.chars.len(), t.boxes.len());
    let o = e.outline(id).unwrap();
    assert_eq!(
        (o.len(), o[1].page, o[1].title.as_str()),
        (10, Some(10), "Chapter 11")
    );
    let i = e.info(id).unwrap();
    assert_eq!(
        (i.meta["Title"].as_str(), i.encrypted),
        ("Synthetic 100 pages", false)
    );
}

#[test]
fn geometry_and_sizes_respect_rotation() {
    let e = engine();
    let (id, _) = e.open_file(&fx("17_mixed_sizes.pdf"), None).unwrap();
    let s = e.sizes(id, 0, 8, prio::VISIBLE).unwrap();
    assert_eq!(s[1], [842.0, 595.0]);
    assert_eq!(s[5], [900.0, 300.0]);
    let g = e.geometry(id, 5, prio::VISIBLE).unwrap();
    assert_eq!((g.bbox, g.rot), ([0.0, 0.0, 300.0, 900.0], 1));
}

#[test]
fn crop_matches_the_same_region_of_a_full_render() {
    let e = engine();
    for (file, page, w, h) in [
        ("11_text_100p.pdf", 0, 595u32, 842u32),
        ("17_mixed_sizes.pdf", 5, 900, 300),
    ] {
        let (id, _) = e.open_file(&fx(file), None).unwrap();
        let g = e.geometry(id, page, prio::VISIBLE).unwrap();
        for rotate in 0..4u8 {
            let (fw, fh) = if rotate % 2 == 0 { (w, h) } else { (h, w) };
            let full = e
                .render(
                    id,
                    RenderSpec {
                        rotate,
                        ..RenderSpec::new(page, fw, fh)
                    },
                    prio::VISIBLE,
                    no(),
                )
                .unwrap();
            // keep the corner that shows top-left in this orientation
            let b = g.bbox;
            let (cw, ch) = (200.0, 200.0);
            let crop = match (g.rot + rotate) % 4 {
                0 => [b[0], b[3] - ch, b[0] + cw, b[3]],
                1 => [b[0], b[1], b[0] + cw, b[1] + ch],
                2 => [b[2] - cw, b[1], b[2], b[1] + ch],
                _ => [b[2] - cw, b[3] - ch, b[2], b[3]],
            };
            let part = e
                .render(
                    id,
                    RenderSpec {
                        rotate,
                        crop: Some(crop),
                        ..RenderSpec::new(page, 200, 200)
                    },
                    prio::VISIBLE,
                    no(),
                )
                .unwrap();
            for y in 0..200usize {
                assert!(
                    full.data[y * full.stride..][..600] == part.data[y * part.stride..][..600],
                    "{file} rotate {rotate} row {y}"
                );
            }
        }
    }
}

#[test]
fn budget_returns_partial_and_cancel_stops() {
    let e = engine();
    let (id, _) = e.open_file(&fx("14_complex_vector.pdf"), None).unwrap();
    let mut s = RenderSpec::new(0, 1263, 893);
    s.budget = Some(Duration::from_millis(40));
    let b = e.render(id, s, prio::PREVIEW, no()).unwrap();
    assert!(
        !b.complete && ink(&b) > 100,
        "partial preview should show something"
    );
    let c = no();
    let (e2, c2) = (e.clone(), c.clone());
    let h = std::thread::spawn(move || {
        e2.render(id, RenderSpec::new(1, 1263, 893), prio::BACKGROUND, c2)
    });
    std::thread::sleep(Duration::from_millis(100));
    c.store(true, Ordering::Relaxed);
    assert!(matches!(h.join().unwrap(), Err(PdfError::Cancelled)));
}

#[test]
fn urgent_work_interrupts_a_background_render() {
    let e = engine();
    let (slow, _) = e.open_file(&fx("14_complex_vector.pdf"), None).unwrap();
    let (fast, _) = e.open_file(&fx("01_ordinary.pdf"), None).unwrap();
    let e2 = e.clone();
    let h = std::thread::spawn(move || {
        (
            e2.render(
                slow,
                RenderSpec::new(2, 3000, 2100),
                prio::BACKGROUND,
                Arc::default(),
            )
            .map(|b| b.complete),
            Instant::now(),
        )
    });
    std::thread::sleep(Duration::from_millis(80));
    e.render(fast, RenderSpec::new(0, 600, 800), prio::VISIBLE, no())
        .unwrap();
    let urgent_done = Instant::now();
    let (r, bg_done) = h.join().unwrap();
    assert_eq!(r, Ok(true));
    assert!(
        urgent_done < bg_done,
        "visible page had to wait for the background job"
    );
}

#[test]
fn rewritten_copy_can_drop_or_keep_the_password() {
    let e = engine();
    let (id, _) = e
        .open_file(&fx("07_password_protected.pdf"), Some("offline123"))
        .unwrap();
    assert!(e.open_bytes(e.normalized(id, true).unwrap(), None).is_ok());
    let kept = e.normalized(id, false).unwrap();
    assert_eq!(
        e.open_bytes(kept.clone(), None).unwrap_err(),
        PdfError::PasswordRequired
    );
    assert!(e.open_bytes(kept, Some("offline123")).is_ok());
}

#[test]
fn a_preview_is_never_an_empty_sheet() {
    let e = engine();
    for f in ["16_scanned_300dpi.pdf", "14_complex_vector.pdf"] {
        let (id, _) = e.open_file(&fx(f), None).unwrap();
        let s = RenderSpec {
            budget: Some(Duration::from_millis(1)),
            ..RenderSpec::new(0, 969, 1371)
        };
        let t = Instant::now();
        let b = e.render(id, s, prio::PREVIEW, no()).unwrap();
        assert!(b.data.iter().any(|v| *v != 0xFF), "{f}");
        // Looking for content must not cost more than drawing.
        assert!(
            t.elapsed() < Duration::from_secs(3),
            "{f}: {:?}",
            t.elapsed()
        );
        e.close_wait(id);
    }
}
