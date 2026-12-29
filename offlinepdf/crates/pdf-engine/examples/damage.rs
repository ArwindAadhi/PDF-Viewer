//! Opens randomly damaged copies of files and draws, reads and lists their first pages. A crash of the engine ends the program.
//! Usage: damage <pdfium.dll> <seconds> <seed> <file>...
use pdf_engine::*;
use std::time::{Duration, Instant};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::start(a[0].as_ref()).unwrap();
    let (time, mut r) = (
        Duration::from_secs(a[1].parse().unwrap()),
        a[2].parse::<u64>().unwrap() | 1,
    );
    let mut next = |n: usize| {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        (r % n as u64) as usize
    };
    let files: Vec<Vec<u8>> = a[3..].iter().map(|f| std::fs::read(f).unwrap()).collect();
    let at = std::env::temp_dir().join(format!("damage-{}.pdf", std::process::id()));
    let (start, mut runs, mut opened, mut slow) = (Instant::now(), 0, 0, Duration::ZERO);
    while start.elapsed() < time {
        let mut b = files[next(files.len())].clone();
        for _ in 0..1 + next(40) {
            let i = next(b.len());
            match next(4) {
                0 => b[i] = next(256) as u8,
                1 => b[i] = b"0123456789<>[]()/ "[next(18)],
                2 => {
                    let n = next(200).min(b.len() - i);
                    b.drain(i..i + n);
                }
                _ => {
                    let n = next(200).min(b.len() - i);
                    let part = b[i..i + n].to_vec();
                    let to = next(b.len());
                    b.splice(to..to, part);
                }
            }
        }
        std::fs::write(&at, &b).unwrap();
        let t = Instant::now();
        if let Ok((id, pages)) = e.open_file(&at, None) {
            opened += 1;
            for p in 0..pages.min(2) {
                let _ = e.render(
                    id,
                    RenderSpec::new(p, 300, 400),
                    prio::VISIBLE,
                    Default::default(),
                );
                let _ = e.links(id, p);
                let _ = e.annots(id, p);
            }
            let _ = e.outline(id);
            e.close_wait(id);
        }
        slow = slow.max(t.elapsed());
        runs += 1;
    }
    let _ = std::fs::remove_file(&at);
    println!("{runs} damaged files, {opened} still opened, slowest {slow:?}, no crash");
}
