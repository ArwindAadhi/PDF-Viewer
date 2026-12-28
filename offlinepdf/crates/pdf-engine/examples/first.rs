//! Prints the first and second render time of a file: first <pdfium.dll> <file.pdf>
use pdf_engine::*;
use std::time::Instant;
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let t = Instant::now();
    let e = Engine::start(a[1].as_ref()).unwrap();
    println!("start {:?}", t.elapsed());
    for _ in 0..2 {
        let t = Instant::now();
        let (d, _) = e.open_file(a[2].as_ref(), None).unwrap();
        let o = t.elapsed();
        e.render(d, RenderSpec::new(0, 1005, 1422), 0, Default::default())
            .unwrap();
        println!("open {o:?}, with render {:?}", t.elapsed());
        e.close_wait(d);
    }
}
