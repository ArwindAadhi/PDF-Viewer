//! Compares the engines on a page: cargo run -p ocr-core --example try -- file.pdf page dpi turns skew language...
use image::{imageops, GrayImage};
use std::path::Path;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = pdf_engine::Engine::start(Path::new("src-tauri/native/pdfium.dll")).unwrap();
    let (id, _) = e.open_file(Path::new(&a[1]), None).unwrap();
    let p: u32 = a[2].parse().unwrap();
    let z = e.sizes(id, p, p + 1, 6).unwrap()[0];
    let k = a[3].parse::<f32>().unwrap() / 72.0;
    let b = e
        .render(
            id,
            pdf_engine::RenderSpec::new(p, (z[0] * k) as u32, (z[1] * k) as u32),
            6,
            Default::default(),
        )
        .unwrap();
    let im =
        imageops::grayscale(&image::RgbImage::from_raw(b.width, b.height, b.to_rgb()).unwrap());
    let turned = |n: &str| match n {
        "1" => imageops::rotate90(&im),
        "2" => imageops::rotate180(&im),
        "3" => imageops::rotate270(&im),
        _ => im.clone(),
    };
    for t in a[4].chars() {
        let mut im = turned(&t.to_string());
        let deg: f32 = a[5].parse().unwrap();
        if deg != 0.0 {
            let (s, c) = (-deg.to_radians()).sin_cos();
            let (w, h) = (im.width() as f32 / 2.0, im.height() as f32 / 2.0);
            im = GrayImage::from_fn(im.width(), im.height(), |x, y| {
                let (dx, dy) = (x as f32 - w, y as f32 - h);
                let (u, v) = (w + dx * c - dy * s, h + dx * s + dy * c);
                if u < 0.0 || v < 0.0 || u as u32 >= im.width() || v as u32 >= im.height() {
                    image::Luma([255])
                } else {
                    *im.get_pixel(u as u32, v as u32)
                }
            });
        }
        for l in &a[6..] {
            let tess = std::path::absolute("../.dev/engines/tesseract/tesseract.exe").unwrap();
            let tmp = std::env::temp_dir().join("ocr try");
            std::fs::create_dir_all(&tmp).unwrap();
            for turn in [false, true] {
                let now = std::time::Instant::now();
                let r = ocr_core::Request {
                    language: l,
                    tesseract: Some(&tess),
                    temp: &tmp,
                    turn,
                    stop: &Default::default(),
                };
                let v = ocr_core::recognize(&im, &r).unwrap();
                let total: usize = v.iter().map(|w| w.text.chars().count()).sum();
                println!("turned {t}, {l}, search {turn}: {} words, {total} letters, score {:?}, angle {:?}, {} ms", v.len(), ocr_core::score(&v), v.first().map(|w| w.angle), now.elapsed().as_millis());
                println!(
                    "   {:?} {:?}",
                    v.first().map(|w| (w.at, w.w, w.h)),
                    v.iter()
                        .take(14)
                        .map(|w| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                );
            }
        }
    }
}
