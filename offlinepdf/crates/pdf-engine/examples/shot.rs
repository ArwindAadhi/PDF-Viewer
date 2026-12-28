//! Renders one page to a BMP file: shot file.pdf page out.bmp
use pdf_engine::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::start(std::path::Path::new(&std::env::var("PDFIUM_DLL").unwrap())).unwrap();
    let (id, n) = e.open_bytes(std::fs::read(&a[1]).unwrap(), None).unwrap();
    let p: u32 = a[2].parse().unwrap();
    let s = e.sizes(id, p, p + 1, prio::INTERACTIVE).unwrap()[0];
    let spec = RenderSpec::new(p, 700, (700.0 * s[1] / s[0]) as u32);
    let b = e
        .render(id, spec, prio::INTERACTIVE, Default::default())
        .unwrap();
    std::fs::write(&a[3], b.to_bmp()).unwrap();
    println!("{n} pages, {s:?}");
}
