//! Text of PDF pages as plain text, web page, Word file or spreadsheet.
use crate::xml::esc;
use crate::{bad, images, markup, Result, Settings};
use pdf_engine::{PageGeom, PageText};
use std::fmt::Write as _;
use std::io::Write as _;

pub struct Page {
    pub number: u32,
    pub size: [f32; 2],
    pub geom: PageGeom,
    pub text: PageText,
}
/// Text on one line without wide gaps. Coordinates start at the top left of the page as it is displayed.
#[derive(Clone, Debug, Default)]
struct Seg {
    text: String,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    size: f32,
    bold: bool,
}
/// `wide` is the gap, in letter heights, that separates two cells rather than two words.
/// From PDF coordinates to the page as displayed, measured from its top left corner.
pub fn on_page(g: &PageGeom, q: [f32; 4]) -> [f32; 4] {
    let [l, b, r, t] = g.bbox;
    {
        let f = |x: f32, y: f32| match g.rot & 3 {
            1 => (y - b, x - l),
            2 => (r - x, y - b),
            3 => (t - y, r - x),
            _ => (x - l, t - y),
        };
        let ((a, c), (d, e)) = (f(q[0], q[1]), f(q[2], q[3]));
        [a.min(d), c.min(e), a.max(d), c.max(e)]
    }
}
fn segments(p: &Page, wide: f32) -> Vec<Seg> {
    let view = |q: [f32; 4]| on_page(&p.geom, q);
    let (mut out, mut cur, mut bold, mut space) =
        (Vec::<Seg>::new(), Seg::default(), 0usize, false);
    let flush = |cur: &mut Seg, bold: &mut usize, out: &mut Vec<Seg>| {
        cur.bold = *bold * 2 > cur.text.chars().count();
        *bold = 0;
        let s = std::mem::take(cur);
        if !s.text.trim().is_empty() {
            out.push(s);
        }
    };
    for (i, &c) in p.text.chars.iter().enumerate() {
        if matches!(c, '\r' | '\n') {
            flush(&mut cur, &mut bold, &mut out);
            space = false;
            continue;
        }
        if c.is_whitespace() || c == '\0' {
            space = true;
            continue;
        }
        let Some(q) = p.text.boxes.get(i).map(|q| view(*q)) else {
            continue;
        };
        let size = p.text.sizes.get(i).copied().unwrap_or(10.0).max(1.0);
        if !cur.text.is_empty() {
            let (mid, gap) = ((q[1] + q[3]) / 2.0, q[0] - cur.x1);
            let other_line =
                mid < cur.y0 - size * 0.3 || mid > cur.y1 + size * 0.3 || gap < -size * 2.0;
            if other_line || gap > size * wide {
                flush(&mut cur, &mut bold, &mut out);
            } else if space || gap > size * 0.28 {
                cur.text.push(' ');
            }
        }
        space = false;
        if cur.text.is_empty() {
            cur = Seg {
                x0: q[0],
                x1: q[2],
                y0: q[1],
                y1: q[3],
                size,
                ..Default::default()
            };
        }
        // PDFium marks a word broken over two lines this way.
        cur.text.push(if c == '\u{2}' { '\u{ad}' } else { c });
        bold += p.text.bold.get(i).copied().unwrap_or(false) as usize;
        (cur.x0, cur.x1, cur.y0, cur.y1) = (
            cur.x0.min(q[0]),
            cur.x1.max(q[2]),
            cur.y0.min(q[1]),
            cur.y1.max(q[3]),
        );
        cur.size = cur.size.max(size);
    }
    flush(&mut cur, &mut bold, &mut out);
    out
}

pub fn txt(v: &[Page]) -> String {
    let mut o = String::new();
    for (i, p) in v.iter().enumerate() {
        if i > 0 {
            o.push_str("\n\n");
        }
        o.push_str(
            p.text
                .string()
                .replace("\r\n", "\n")
                .replace(['\r', '\u{2}', '\0'], "")
                .trim_end(),
        );
    }
    o.push('\n');
    o
}

struct Para {
    text: String,
    /// 0 for normal text, else heading level
    level: u8,
    bold: bool,
}
fn paragraphs(v: &[Page]) -> Vec<Vec<Para>> {
    let segs: Vec<Vec<Seg>> = v.iter().map(|p| segments(p, 1.4)).collect();
    // The size most letters have is the size of normal text.
    let mut sizes = std::collections::BTreeMap::<i32, usize>::new();
    segs.iter()
        .flatten()
        .for_each(|s| *sizes.entry((s.size * 2.0).round() as i32).or_default() += s.text.len());
    let body = sizes
        .iter()
        .max_by_key(|x| x.1)
        .map_or(11.0, |x| *x.0 as f32 / 2.0);
    segs.into_iter()
        .map(|page| {
            let right = page.iter().map(|s| s.x1).fold(0.0, f32::max);
            let mut out: Vec<Para> = vec![];
            let mut last: Option<Seg> = None;
            for s in page {
                let level = match s.size / body {
                    k if k > 1.6 => 1,
                    k if k > 1.3 => 2,
                    k if k > 1.12 => 3,
                    _ => 0,
                };
                let bullet = s.text.starts_with(['•', '◦', '▪', '–', '●', '-'])
                    || s.text.split_once(['.', ')']).is_some_and(|x| {
                        x.0.len() < 4 && !x.0.is_empty() && x.0.chars().all(|c| c.is_ascii_digit())
                    });
                let joins = last.as_ref().is_some_and(|l| {
                    (l.size - s.size).abs() < 0.6
                        && l.bold == s.bold
                        && !bullet
                        && s.y0 - l.y1 < s.size * 0.75
                        && s.y0 > l.y0
                        && s.x0 < l.x1
                        && (l.x1 > right - s.size * 8.0 || level > 0)
                });
                match out.last_mut() {
                    Some(p) if joins => {
                        if p.text.ends_with('\u{ad}') {
                            p.text.pop();
                        } else {
                            p.text.push(' ');
                        }
                        p.text.push_str(&s.text);
                    }
                    // Further along on the same line: a table cell or a second column.
                    Some(p)
                        if last
                            .as_ref()
                            .is_some_and(|l| (l.y0 - s.y0).abs() < s.size * 0.5 && s.x0 > l.x1) =>
                    {
                        p.text.push('\t');
                        p.text.push_str(&s.text);
                    }
                    _ => out.push(Para {
                        text: s.text.clone(),
                        level,
                        bold: s.bold,
                    }),
                }
                last = Some(s);
            }
            out.iter_mut()
                .for_each(|p| p.text = p.text.replace('\u{ad}', "-"));
            out
        })
        .collect()
}
pub fn html_flow(v: &[Page], title: &str) -> String {
    let mut b = String::new();
    for (i, p) in paragraphs(v).iter().enumerate() {
        let _ = writeln!(b, "<section id=\"page-{}\">", v[i].number + 1);
        for x in p {
            let t = esc(&x.text).replace('\t', "&emsp;");
            let _ = match (x.level, x.bold) {
                (0, true) => writeln!(b, "<p><strong>{t}</strong></p>"),
                (0, _) => writeln!(b, "<p>{t}</p>"),
                (n, _) => writeln!(b, "<h{n}>{t}</h{n}>"),
            };
        }
        b.push_str("</section>\n");
    }
    markup::document(title, "", &b)
}
/// A picture of each page with its text laid over it, invisible but selectable and searchable.
pub fn html_look(
    v: &[(Page, Option<image::DynamicImage>)],
    title: &str,
    s: &Settings,
) -> Result<String> {
    let mut b = String::new();
    for (p, im) in v {
        let [w, h] = p.size;
        let Some(im) = im else { continue };
        let (jpg, png) = (images::encode(im, "jpg", s)?, images::encode(im, "png", s)?);
        let src = if png.len() < jpg.len() {
            markup::data_uri("png", &png)
        } else {
            markup::data_uri("jpeg", &jpg)
        };
        let _ = write!(b, "<svg class=\"page\" id=\"page-{}\" viewBox=\"0 0 {w} {h}\" style=\"width:{w}pt\"><image width=\"{w}\" height=\"{h}\" href=\"{src}\"/>", p.number + 1);
        for g in segments(p, 1.4) {
            let _ = write!(
                b,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{:.1}\" textLength=\"{:.1}\">{}</text>",
                g.x0,
                g.y1 - (g.y1 - g.y0) * 0.2,
                g.size,
                (g.x1 - g.x0).max(1.0),
                esc(&g.text)
            );
        }
        b.push_str("</svg>\n");
    }
    let css = "body{max-width:none;background:#e4e4e4}svg.page{display:block;margin:16px auto;max-width:96vw;height:auto;background:#fff;box-shadow:0 1px 5px #0004}svg.page text{fill:transparent;font-family:Arial,sans-serif;white-space:pre}@media print{body{background:none}svg.page{margin:0;box-shadow:none;break-after:page}}";
    Ok(markup::document(title, css, &b))
}

pub fn docx(v: &[Page]) -> Result<Vec<u8>> {
    let mut b = String::new();
    let pages = paragraphs(v);
    let last = pages.len() - 1;
    for (i, p) in pages.iter().enumerate() {
        for x in p {
            let style = if x.level > 0 {
                format!("<w:pPr><w:pStyle w:val=\"Heading{}\"/></w:pPr>", x.level)
            } else {
                String::new()
            };
            let bold = if x.bold && x.level == 0 {
                "<w:rPr><w:b/></w:rPr>"
            } else {
                ""
            };
            let runs: Vec<String> = x
                .text
                .split('\t')
                .map(|t| {
                    format!(
                        "<w:r>{bold}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
                        esc(t)
                    )
                })
                .collect();
            let _ = write!(b, "<w:p>{style}{}</w:p>", runs.join("<w:r><w:tab/></w:r>"));
        }
        if i < last {
            b.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
        }
    }
    // Paper as in the PDF, in twentieths of a point.
    let (w, h) = ((v[0].size[0] * 20.0) as u32, (v[0].size[1] * 20.0) as u32);
    const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let heading = |n: u32, size: u32| {
        format!("<w:style w:type=\"paragraph\" w:styleId=\"Heading{n}\"><w:name w:val=\"heading {n}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"80\"/><w:outlineLvl w:val=\"{}\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"{size}\"/></w:rPr></w:style>", n - 1)
    };
    let parts = [
        ("[Content_Types].xml", format!("{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/></Types>")),
        ("_rels/.rels", format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>")),
        ("word/_rels/document.xml.rels", format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>")),
        ("word/styles.xml", format!("{HEAD}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Yu Gothic\" w:cs=\"Nirmala UI\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"120\" w:line=\"264\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>{}{}{}</w:styles>", heading(1, 36), heading(2, 30), heading(3, 25))),
        ("word/document.xml", format!("{HEAD}<w:document {NS}><w:body>{b}<w:sectPr><w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>")),
    ];
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let e = |x: &dyn std::fmt::Display| bad("The Word file could not be written")(x);
    for (n, t) in parts {
        z.start_file(n, zip::write::SimpleFileOptions::default())
            .map_err(|x| e(&x))?;
        z.write_all(t.as_bytes()).map_err(|x| e(&x))?;
    }
    Ok(z.finish().map_err(|x| e(&x))?.into_inner())
}

/// Rows and columns found from where the text stands.
fn grid(p: &Page) -> Vec<Vec<String>> {
    let mut segs = segments(p, 0.7);
    segs.sort_by(|a, b| (a.y0 + a.y1).total_cmp(&(b.y0 + b.y1)));
    let mut rows: Vec<Vec<Seg>> = vec![];
    for s in segs {
        match rows.last_mut() {
            Some(r) if (s.y0 + s.y1) / 2.0 < r.iter().map(|q| q.y1).fold(0.0, f32::max) => {
                r.push(s)
            }
            _ => rows.push(vec![s]),
        }
    }
    // Columns are the stretches covered by the cells of rows that have several.
    let mut spans: Vec<[f32; 2]> = rows
        .iter()
        .filter(|r| r.len() > 1)
        .flatten()
        .map(|s| [s.x0, s.x1])
        .collect();
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut cols: Vec<[f32; 2]> = vec![];
    for s in spans {
        match cols.last_mut() {
            Some(c) if s[0] < c[1] - 0.5 => c[1] = c[1].max(s[1]),
            _ => cols.push(s),
        }
    }
    rows.into_iter()
        .map(|mut r| {
            r.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            let mut out = vec![String::new(); cols.len().max(1)];
            for s in r {
                let i = cols.iter().rposition(|c| c[0] <= s.x0 + 1.0).unwrap_or(0);
                if !out[i].is_empty() {
                    out[i].push(' ');
                }
                out[i].push_str(&s.text);
            }
            out
        })
        .collect()
}
pub fn xlsx(v: &[Page]) -> Result<Vec<u8>> {
    let s: Vec<_> = v
        .iter()
        .map(|p| crate::sheet::Sheet {
            name: format!("Page {}", p.number + 1),
            rows: grid(p)
                .into_iter()
                .map(|r| r.into_iter().map(|t| crate::sheet::guess(&t)).collect())
                .collect(),
        })
        .collect();
    crate::sheet::xlsx(&s)
}
