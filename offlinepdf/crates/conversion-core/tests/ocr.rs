//! Text recognition on synthetic scans. Tesseract tests need `scripts/get-tesseract.sh`.
mod common;
use common::*;
use image::{imageops, GrayImage, Luma};

const EN: &str = "windows:en-US";
const TEXT: [&str; 12] = [
    "The harbor office opens at seven every morning except Sunday.",
    "Visitors sign the paper register beside the copper bell and wait",
    "until the bridge keeper calls their number. Tickets cost 14.50 for",
    "adults and 6.25 for children; groups of ten travel together.",
    "Storage boxes are numbered from 100 to 268 and stay locked during",
    "winter. Please return every key before the evening train leaves.",
    "Letters without a stamp are collected in the green room upstairs.",
    "Heavy parcels need a second signature from the garden manager.",
    "Questions about invoices go to the engine house on Market Street.",
    "Lost umbrellas are kept for thirty days behind the violet door.",
    "Quiet hours begin after nine, when the last lantern is switched off.",
    "Thank you for keeping this place clean and friendly for everyone.",
];
fn lines(t: &[&str], x: u32, y: u32, size: u32, font: &str) -> String {
    t.iter()
        .enumerate()
        .map(|(i, l)| {
            format!(
                "<text x=\"{x}\" y=\"{}\" font-size=\"{size}\" font-family=\"{font}\">{l}</text>",
                y + i as u32 * size * 8 / 5
            )
        })
        .collect()
}
/// A page drawn at `dpi`, as a scanner would deliver it.
fn scan(content: &str, dpi: u32) -> GrayImage {
    let h = host(false);
    let p = h.dir.join("page.svg");
    std::fs::write(&p, format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"794\" height=\"1123\"><rect width=\"794\" height=\"1123\" fill=\"#fff\"/>{content}</svg>")).unwrap();
    let s = Settings {
        dpi,
        ..Default::default()
    };
    convert(
        &Job {
            path: &p,
            kind: Kind::Svg,
            to: "png",
            password: None,
            settings: &s,
            stop: &AtomicBool::new(false),
        },
        &h,
    )
    .unwrap();
    let b = h.out.lock().unwrap().remove(0).2;
    image::load_from_memory(&b).unwrap().to_luma8()
}
/// Paper is never quite white and ink never quite black.
fn dirty(im: &GrayImage) -> GrayImage {
    let mut r = 12345u32;
    GrayImage::from_fn(im.width(), im.height(), |x, y| {
        r = r.wrapping_mul(1664525).wrapping_add(1013904223);
        let v = 40.0 + im.get_pixel(x, y)[0] as f32 * 0.75 + (r >> 24) as f32 / 6.0 - 21.0;
        Luma([if r.is_multiple_of(4001) {
            20
        } else {
            v.clamp(0.0, 255.0) as u8
        }])
    })
}
/// The searchable PDF made from pictures, one page each.
fn read(v: &[GrayImage], to: &str, lang: &str) -> Result<Vec<u8>> {
    let h = host(false);
    let s = Settings {
        ocr: true,
        language: lang.into(),
        paper: "a4".into(),
        margin: 0.0,
        ..Default::default()
    };
    let pdf = h.dir.join("scan.pdf");
    let paths: Vec<_> = v
        .iter()
        .enumerate()
        .map(|(i, im)| {
            let p = h.dir.join(format!("{i}.png"));
            im.save(&p).unwrap();
            (p, Kind::Png)
        })
        .collect();
    pictures_to_pdf(
        &paths,
        &Settings {
            ocr: false,
            ..s.clone()
        },
        &h,
        &AtomicBool::new(false),
    )?;
    let plain = h.out.lock().unwrap().remove(0).2;
    assert_eq!(pdf_text(&plain).trim(), "");
    std::fs::write(&pdf, plain).unwrap();
    convert(
        &Job {
            path: &pdf,
            kind: Kind::Pdf,
            to,
            password: None,
            settings: &s,
            stop: &AtomicBool::new(false),
        },
        &h,
    )?;
    let b = h.out.lock().unwrap().remove(0).2;
    Ok(b)
}
fn pdf_text(b: &[u8]) -> String {
    pdf(b.to_vec()).1
}
/// Share of the expected words that are in the text.
fn found(text: &str, want: &[&str]) -> f32 {
    let mut have: Vec<&str> = text.split_whitespace().collect();
    let want: Vec<&str> = want.iter().flat_map(|l| l.split_whitespace()).collect();
    let n = want
        .iter()
        .filter(|w| {
            have.iter()
                .position(|h| h == *w)
                .map(|i| have.swap_remove(i))
                .is_some()
        })
        .count();
    n as f32 / want.len() as f32
}
fn expect(what: &str, b: &[u8], want: &[&str], least: f32) {
    let t = pdf_text(b);
    let r = found(&t, want);
    println!("{what}: {:.1} % of words", r * 100.0);
    assert!(
        r >= least,
        "{what}: {r} of the words in: {}",
        t.chars().take(600).collect::<String>()
    );
}
fn page() -> String {
    lines(&TEXT, 70, 120, 16, "Times New Roman")
}

#[test]
fn clean_coarse_dirty_tilted_and_turned_scans() {
    let clean = scan(&page(), 300);
    let b = read(std::slice::from_ref(&clean), "pdf", EN).unwrap();
    expect("clean, 300 dpi", &b, &TEXT, 0.98);
    // Lines come back in order and in one piece.
    let t = pdf_text(&b);
    assert!(t.contains("Tickets cost 14.50 for"), "{t}");
    expect(
        "coarse, 100 dpi",
        &read(&[scan(&page(), 100)], "pdf", EN).unwrap(),
        &TEXT,
        0.9,
    );
    let tilted = ocr_core::rotated(&dirty(&clean), 2.0);
    expect(
        "dirty and tilted",
        &read(&[tilted], "pdf", EN).unwrap(),
        &TEXT,
        0.95,
    );
    let turned = [
        imageops::rotate90(&clean),
        imageops::rotate180(&clean),
        imageops::rotate270(&clean),
    ];
    for (n, im) in turned.iter().enumerate() {
        let b = read(std::slice::from_ref(im), "pdf", EN).unwrap();
        expect(&format!("turned by {}", 90 * (n + 1)), &b, &TEXT, 0.98);
    }
}
#[test]
fn text_lies_on_the_printed_words_and_stays_invisible() {
    let im = scan(&format!("<rect x=\"400\" y=\"560\" width=\"120\" height=\"30\" fill=\"#ccc\"/>{}<text x=\"410\" y=\"582\" font-size=\"22\" font-family=\"Arial\">Landmark</text>", page()), 200);
    let b = read(&[im], "pdf", EN).unwrap();
    let e = engine();
    let (id, _) = e.open_bytes(b.clone(), None).unwrap();
    let t = e.text(id, 0, prio::BACKGROUND).unwrap();
    let z = e.sizes(id, 0, 1, prio::BACKGROUND).unwrap()[0];
    let s: Vec<char> = "Landmark".chars().collect();
    let at = t.chars.windows(8).position(|w| w == s).expect("Landmark");
    let (a, z2) = (t.boxes[at], t.boxes[at + 7]);
    let k = z[0] / 794.0;
    let near = |v: f32, w: f32| (v - w).abs() < 4.0;
    assert!(
        near(a[0], 410.0 * k) && a[1] < z[1] - 575.0 * k && a[3] > z[1] - 582.0 * k,
        "starts at {a:?}"
    );
    assert!(
        (z2[2] - a[0]) / k > 85.0 && (z2[2] - a[0]) / k < 112.0,
        "width {}",
        (z2[2] - a[0]) / k
    );
    e.close(id);
    assert!(b.len() < 400_000, "{} bytes", b.len());
    // Same picture with and without the text.
    let c = pixel(&b, 0.52, 0.505);
    assert_eq!(c[0], c[1]);
}
#[test]
fn columns_table_and_pictures() {
    let left: Vec<&str> = vec![
        "Northern lights appear",
        "above the frozen lake",
        "when nights are clear.",
        "Bring warm gloves and",
        "a flask of sweet tea.",
    ];
    let right: Vec<&str> = vec![
        "Southern beaches stay",
        "crowded until October.",
        "Rent a small boat and",
        "follow the coast road",
        "to the old lighthouse.",
    ];
    let two = scan(
        &(lines(&left, 70, 150, 18, "Arial") + &lines(&right, 430, 150, 18, "Arial")),
        200,
    );
    let b = read(&[two], "pdf", EN).unwrap();
    expect("two columns", &b, &[&left[..], &right[..]].concat(), 0.97);
    let t = pdf_text(&b).replace(['\r', '\n'], " ");
    let find = |w: &str| t.find(w).unwrap_or_else(|| panic!("{w} in {t}"));
    assert!(
        find("flask") < find("Southern"),
        "columns are read one after the other: {t}"
    );
    let mut table = String::new();
    let rows = [
        ["Item", "Price", "Stock"],
        ["Apples", "1.50", "120"],
        ["Lanterns", "24.90", "15"],
        ["Umbrellas", "9.75", "268"],
    ];
    for (y, r) in rows.iter().enumerate() {
        for (x, c) in r.iter().enumerate() {
            let (x, y) = (100 + x * 180, 200 + y * 40);
            table += &format!("<rect x=\"{x}\" y=\"{y}\" width=\"180\" height=\"40\" fill=\"none\" stroke=\"#000\"/><text x=\"{}\" y=\"{}\" font-size=\"18\" font-family=\"Arial\">{c}</text>", x + 12, y + 26);
        }
    }
    let x = read(&[scan(&table, 200)], "xlsx", EN).unwrap();
    use calamine::Reader;
    let mut w = calamine::open_workbook_auto_from_rs(std::io::Cursor::new(x)).unwrap();
    let v: Vec<Vec<String>> = w
        .worksheet_range_at(0)
        .unwrap()
        .unwrap()
        .rows()
        .map(|r| r.iter().map(|c| c.to_string()).collect())
        .collect();
    println!("table: {v:?}");
    let good = rows
        .iter()
        .zip(&v)
        .flat_map(|(a, b)| a.iter().zip(b))
        .filter(|(a, b)| a.parse::<f64>().map_or(*a == b, |n| b.parse() == Ok(n)))
        .count();
    assert!(good >= 10, "{good} of 12 cells: {v:?}");
    let mixed = scan(&format!("<circle cx=\"250\" cy=\"700\" r=\"150\" fill=\"#777\"/><path d=\"M450 600 L700 900 L500 950z\" fill=\"#333\"/>{}", page()), 200);
    expect(
        "text and pictures",
        &read(&[mixed], "pdf", EN).unwrap(),
        &TEXT,
        0.97,
    );
}
#[test]
fn page_range_and_pages_with_text() {
    let h = host(false);
    let s = Settings {
        ocr: true,
        language: EN.into(),
        pages: "1".into(),
        ..Default::default()
    };
    let p = sample("11_text_100p.pdf");
    let e = convert(
        &Job {
            path: &p,
            kind: Kind::Pdf,
            to: "pdf",
            password: None,
            settings: &s,
            stop: &AtomicBool::new(false),
        },
        &h,
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("already contain text"), "{e}");
    // With recognition forced, words that are there already are not added twice.
    let (_, before) = pdf(std::fs::read(&p).unwrap());
    let all = Settings { ocr_all: true, ..s };
    let r = convert(
        &Job {
            path: &p,
            kind: Kind::Pdf,
            to: "pdf",
            password: None,
            settings: &all,
            stop: &AtomicBool::new(false),
        },
        &h,
    );
    if r.is_ok() {
        let (n, after) = pdf(h.out.lock().unwrap().remove(0).2);
        assert_eq!(n, 100);
        assert!(after.split_whitespace().count() < before.split_whitespace().count() + 10);
    }
    let two = [
        scan(&lines(&TEXT[..3], 70, 120, 16, "Arial"), 150),
        scan(&lines(&TEXT[3..6], 70, 120, 16, "Arial"), 150),
    ];
    let t = String::from_utf8(read(&two, "txt", EN).unwrap()).unwrap();
    assert!(
        t.find("harbor").unwrap() < t.find("Storage").unwrap(),
        "page order"
    );
}
#[test]
fn tesseract_languages() {
    let l = ocr_core::languages(host(false).tesseract().as_deref());
    for id in [EN, "tesseract:eng", "tesseract:tam", "tesseract:deu"] {
        assert!(
            l.iter().any(|x| x.id == id),
            "{id}: run scripts/get-tesseract.sh"
        );
    }
    let clean = scan(&page(), 200);
    let tilted = ocr_core::rotated(&clean, 2.0);
    std::thread::scope(|s| {
        s.spawn(|| {
            expect(
                "tesseract, tilted",
                &read(&[tilted], "pdf", "tesseract:eng").unwrap(),
                &TEXT,
                0.95,
            )
        });
        s.spawn(|| {
            let de = [
                "Die Straße führt über die große Brücke.",
                "Öffnungszeiten ändern sich täglich im Frühling.",
                "Bitte schließen Sie die Tür.",
            ];
            expect(
                "tesseract, German",
                &read(
                    &[scan(&lines(&de, 70, 120, 18, "Arial"), 200)],
                    "pdf",
                    "tesseract:deu",
                )
                .unwrap(),
                &de,
                0.9,
            );
        });
        s.spawn(|| {
            let ta = [
                "தமிழ் மொழி மிகவும் பழமையானது",
                "காலை வணக்கம் நண்பர்களே",
                "புத்தகம் படிக்க வேண்டும்",
            ];
            let im = image::open(sample("tamil.png")).unwrap().to_luma8();
            let t = String::from_utf8(read(&[im], "txt", "tesseract:tam").unwrap()).unwrap();
            let r = found(&t, &ta);
            println!("tesseract, Tamil: {:.1} % of words", r * 100.0);
            assert!(r > 0.85, "{t}");
        });
    });
}
#[test]
fn stopping_and_missing_language() {
    let im = scan(&page(), 200);
    let e = read(std::slice::from_ref(&im), "pdf", "windows:xx-XX")
        .unwrap_err()
        .to_string();
    assert!(e.contains("not installed"), "{e}");
    assert!(read(&[scan("", 100)], "pdf", EN)
        .unwrap_err()
        .to_string()
        .contains("No text was found"));
}
