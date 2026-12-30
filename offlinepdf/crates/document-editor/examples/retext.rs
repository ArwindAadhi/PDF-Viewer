//! Lists the text of a page as it can be changed, or changes it: `retext file.pdf page [out.pdf old new]`
use document_core::edit::TextEdit;
use document_editor::{retext, text::Fonts};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut doc = lopdf::Document::load(&a[1]).unwrap();
    if a[2] == "all" {
        return all(&a[1], a.get(3));
    }
    let page = doc.get_pages()[&a[2].parse().unwrap()];
    let t = std::time::Instant::now();
    let b = retext::blocks(&doc, page).unwrap();
    eprintln!(
        "{} blocks, scan {}, {:?}",
        b.blocks.len(),
        b.scan,
        t.elapsed()
    );
    if a.len() < 6 {
        for b in &b.blocks {
            println!(
                "{:5} {}L {:.1} {} {:?} {:?}",
                b.id, b.lines, b.size, b.font, b.text, b.refuse
            );
        }
        return;
    }
    let hit = b
        .blocks
        .iter()
        .find(|b| b.text.contains(&a[4]))
        .expect("not found");
    let e = TextEdit {
        page: 0,
        block: hit.id,
        was: hit.text.clone(),
        text: hit.text.replacen(&a[4], &a[5].replace("\\n", "\n"), 1),
    };
    let mut fonts = Fonts::default();
    let t = std::time::Instant::now();
    match retext::apply(&mut doc, page, &[&e], &mut fonts) {
        Ok(r) => eprintln!(
            "closest {:?} crowded {} rows {:?} {:?}",
            r[0].closest,
            r[0].crowded,
            r[0].rows.last(),
            t.elapsed()
        ),
        Err(e) => {
            eprintln!("REFUSED {e}");
            return;
        }
    }
    fonts.finish(&mut doc).unwrap();
    doc.save(&a[3]).unwrap();
}

/// Changes a word in every block of every page, and reports what went wrong. With an output name the result is saved.
fn all(file: &str, out: Option<&String>) {
    let mut doc = lopdf::Document::load(file).unwrap();
    let mut fonts = Fonts::default();
    let (mut n, mut refused, mut pages) = (0, 0, 0);
    let mut worst = std::time::Duration::ZERO;
    for (no, page) in doc.get_pages() {
        let t = std::time::Instant::now();
        let b = retext::blocks(&doc, page).unwrap().blocks;
        worst = worst.max(t.elapsed());
        pages += 1;
        let mut edits = vec![];
        for (i, b) in b.iter().enumerate() {
            if let Some(r) = &b.refuse {
                refused += 1;
                if refused < 6 {
                    println!(
                        "  p{no} {:?}: {r}",
                        b.text.chars().take(40).collect::<String>()
                    );
                }
                continue;
            }
            let w: Vec<&str> = b.text.split(' ').collect();
            let k = i % w.len();
            let mut v: Vec<String> = w.iter().map(|s| s.to_string()).collect();
            v[k] = ["Zebra", "x", "Quartz & Ko", "7,5", ""][i % 5].into();
            edits.push(TextEdit {
                page: 0,
                block: b.id,
                was: b.text.clone(),
                text: v.join(" "),
            });
        }
        let (one, page1) = retext::single_page(&doc, page).unwrap();
        for e in &edits {
            let mut d = one.clone();
            let mut f = Fonts::default();
            if edits.len() < 40 || e.block % 7 == 0 {
                match retext::apply(&mut d, page1, &[e], &mut f) {
                    Err(x) => println!("  p{no} {:?} -> {:?}: {x}", e.was, e.text),
                    Ok(r) => {
                        if r[0].carets.len() != e.text.chars().count() + 1 {
                            println!("  p{no} carets {} for {:?}", r[0].carets.len(), e.text)
                        }
                    }
                }
                n += 1;
            }
        }
        let e: Vec<&TextEdit> = edits.iter().collect();
        if let Err(x) = retext::apply(&mut doc, page, &e, &mut fonts) {
            println!("  p{no} together: {x}");
        }
    }
    println!("{file}: {pages} pages, {n} edits, {refused} refused, slowest page {worst:?}");
    if let Some(o) = out {
        fonts.finish(&mut doc).unwrap();
        doc.save(o).unwrap();
    }
}
