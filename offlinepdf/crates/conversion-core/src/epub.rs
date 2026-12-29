//! E-books: chapters in reading order as one web page.
use crate::xml::{esc, Kid, Node, Zip};
use crate::{markup, Result};
use std::collections::HashMap;

fn join(base: &str, rel: &str) -> String {
    let mut v: Vec<&str> = base.split('/').collect();
    v.pop();
    for p in rel.split('/') {
        match p {
            "." | "" => {}
            ".." => drop(v.pop()),
            p => v.push(p),
        }
    }
    v.join("/")
}
pub fn html(b: &[u8]) -> Result<String> {
    let mut z = Zip::open(b)?;
    if let Ok(e) = z.xml("META-INF/encryption.xml") {
        // Books may scramble their fonts; anything else scrambled is copy protection.
        fn uses(n: &Node, out: &mut Vec<String>) {
            if n.name == "CipherReference" {
                out.extend(n.attr("URI").map(str::to_lowercase));
            }
            n.nodes().for_each(|k| uses(k, out));
        }
        let mut v = vec![];
        uses(&e, &mut v);
        if v.iter().any(|u| {
            !u.ends_with(".otf")
                && !u.ends_with(".ttf")
                && !u.ends_with(".woff")
                && !u.ends_with(".woff2")
        }) {
            return Err("This book is copy-protected and cannot be converted.".into());
        }
    }
    let c = z.xml("META-INF/container.xml")?;
    let opf = c
        .find("rootfile")
        .and_then(|r| r.attr("full-path"))
        .ok_or("The book is damaged: its table of parts is missing.")?
        .to_string();
    let p = z.xml(&opf)?;
    let title = p.find("title").map_or("Book".into(), |t| t.text());
    let items: HashMap<String, String> = p
        .find("manifest")
        .into_iter()
        .flat_map(|m| m.nodes())
        .filter_map(|i| {
            Some((
                i.attr("id")?.to_string(),
                join(&opf, &markup::percent(i.attr("href")?)),
            ))
        })
        .collect();
    let spine: Vec<String> = p
        .find("spine")
        .into_iter()
        .flat_map(|s| s.nodes())
        .filter_map(|i| items.get(i.attr("idref")?).cloned())
        .collect();
    let mut body = String::new();
    for path in spine {
        let Ok(x) = z.xml(&path) else { continue };
        if let Some(n) = x.find("body") {
            body.push_str("<section class=\"chapter\">");
            write(n, &path, &mut z, &mut body);
            body.push_str("</section>\n");
        }
    }
    if body.is_empty() {
        return Err("The book has no readable chapters.".into());
    }
    Ok(markup::document(
        &title,
        "section.chapter+section.chapter{break-before:page}",
        &body,
    ))
}
fn write(n: &Node, path: &str, z: &mut Zip, o: &mut String) {
    for k in &n.kids {
        let k = match k {
            Kid::Text(t) => {
                o.push_str(&esc(t));
                continue;
            }
            Kid::Node(k) => k,
        };
        match k.name.as_str() {
            "script" | "style" | "head" => {}
            "br" | "hr" => o.push_str(&format!("<{}>", k.name)),
            "img" | "image" => {
                let src = k.attr("src").or_else(|| k.attr("href")).unwrap_or("");
                let file = join(path, &markup::percent(src));
                let kind = match file
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_lowercase()
                    .as_str()
                {
                    "jpg" | "jpeg" => "jpeg",
                    "png" => "png",
                    "gif" => "gif",
                    "webp" => "webp",
                    "svg" => "svg+xml",
                    _ => continue,
                };
                if let Ok(b) = z.bytes(&file) {
                    o.push_str(&format!(
                        "<img alt=\"{}\" src=\"{}\">",
                        esc(k.attr("alt").unwrap_or("")),
                        markup::data_uri(kind, &b)
                    ));
                }
            }
            t @ ("p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "li"
            | "blockquote" | "pre" | "code" | "em" | "strong" | "i" | "b" | "u" | "s"
            | "sub" | "sup" | "small" | "table" | "thead" | "tbody" | "tr" | "figure"
            | "figcaption" | "dl" | "dt" | "dd") => {
                o.push_str(&format!("<{t}>"));
                write(k, path, z, o);
                o.push_str(&format!("</{t}>"));
            }
            t @ ("td" | "th") => {
                let span = |a: &str| {
                    k.attr(a)
                        .and_then(|v| v.parse::<u16>().ok())
                        .filter(|v| *v > 1)
                        .map_or(String::new(), |v| format!(" {a}=\"{v}\""))
                };
                o.push_str(&format!("<{t}{}{}>", span("colspan"), span("rowspan")));
                write(k, path, z, o);
                o.push_str(&format!("</{t}>"));
            }
            _ => write(k, path, z, o),
        }
    }
}
