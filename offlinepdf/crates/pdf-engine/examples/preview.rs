//! Where the time to a first picture goes. Usage: preview <pdfium.dll> <file>...
use pdf_engine::*;
use std::time::{Duration, Instant};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::start(a[0].as_ref()).unwrap();
    for f in &a[1..] {
        for (budget, k) in [(Some(70), 1), (None, 1), (None, 2), (None, 4), (None, 8)] {
            let t = Instant::now();
            let (id, _) = e.open_file(f.as_ref(), None).unwrap();
            let open = t.elapsed();
            let s = RenderSpec {
                budget: budget.map(Duration::from_millis),
                ..RenderSpec::new(0, 969 / k, 1371 / k)
            };
            let b = e.render(id, s, prio::PREVIEW, Default::default()).unwrap();
            let ink = b.data.iter().filter(|v| **v < 200).count() * 100 / b.data.len();
            println!(
                "{f} budget {budget:?}, 1/{k} size: open {open:?}, picture {:?}, complete {}, dark {ink} %",
                t.elapsed(),
                b.complete
            );
            e.close_wait(id);
        }
    }
}
