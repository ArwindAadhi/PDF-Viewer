//! Plain text, Markdown and HTML.
use crate::xml::{esc, unescape};
use base64::Engine;
use std::path::Path;

/// Text in whatever encoding it was saved.
pub fn decode(b: &[u8]) -> String {
    if let Some((e, n)) = encoding_rs::Encoding::for_bom(b) {
        return e.decode_without_bom_handling(&b[n..]).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(b) {
        return s.into();
    }
    let mut d = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    d.feed(b, true);
    d.guess(None, chardetng::Utf8Detection::Deny)
        .decode_without_bom_handling(b)
        .0
        .into_owned()
}

pub const CSS: &str = "body{font:11pt/1.5 'Segoe UI','Nirmala UI','Microsoft YaHei','Yu Gothic','Malgun Gothic',Arial,sans-serif;color:#1a1a1a;margin:0 auto;max-width:48em;overflow-wrap:anywhere}h1,h2,h3,h4{line-height:1.25;margin:1.2em 0 .4em;break-after:avoid}p{margin:.5em 0}img{max-width:100%}table{border-collapse:collapse;margin:.8em 0}td,th{border:1px solid #b5b5b5;padding:.25em .5em;vertical-align:top;text-align:left}thead{display:table-header-group}tr{break-inside:avoid}pre,code{font-family:Consolas,'Courier New',monospace;font-size:.92em}pre{background:#f5f5f5;padding:.7em;white-space:pre-wrap}blockquote{border-left:3px solid #ccc;margin:.8em 0;padding:0 1em;color:#444}@media print{body{max-width:none}}";
pub fn document(title: &str, css: &str, body: &str) -> String {
    format!("<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{}</title><style>{CSS}{css}</style></head><body>\n{body}\n</body></html>\n", esc(title))
}
pub fn from_text(t: &str, title: &str) -> String {
    // Form feeds are page breaks in plain text.
    let parts: Vec<String> = t
        .replace("\r\n", "\n")
        .split('\u{c}')
        .map(|p| format!("<pre class=\"text\">{}</pre>", esc(p)))
        .collect();
    document(title, "pre.text{background:none;padding:0;margin:0;font-size:10pt;line-height:1.4;tab-size:4}pre.text+pre.text{break-before:page}", &parts.join("\n"))
}
pub fn from_markdown(t: &str, title: &str) -> String {
    use pulldown_cmark::{html, Options, Parser};
    let o = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let mut b = String::new();
    html::push_html(&mut b, Parser::new_ext(t, o));
    document(title, "", &b)
}

/// One tag or stretch of text of an HTML page.
enum Token<'a> {
    Text(&'a str),
    Tag { name: String, close: bool },
}
fn tokens(s: &str) -> Vec<Token<'_>> {
    let (mut v, mut rest) = (vec![], s);
    while !rest.is_empty() {
        let Some(i) = rest.find('<') else {
            v.push(Token::Text(rest));
            break;
        };
        if i > 0 {
            v.push(Token::Text(&rest[..i]));
        }
        rest = &rest[i..];
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.find("-->").map_or("", |e| &r[e + 3..]);
            continue;
        }
        if !rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
        {
            v.push(Token::Text("<"));
            rest = &rest[1..];
            continue;
        }
        // Skip over quoted values, which may contain ">".
        let mut quote = None;
        let end = rest
            .char_indices()
            .find(|(_, c)| match quote {
                Some(q) => {
                    if *c == q {
                        quote = None
                    }
                    false
                }
                None => {
                    if matches!(c, '"' | '\'') {
                        quote = Some(*c)
                    }
                    *c == '>'
                }
            })
            .map_or(rest.len(), |e| e.0 + 1);
        let raw = &rest[..end];
        rest = &rest[end..];
        let close = raw.starts_with("</");
        let name: String = raw
            .trim_start_matches(['<', '/'])
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if !close
            && matches!(
                name.as_str(),
                "script" | "style" | "title" | "template" | "noscript"
            )
            && !raw.ends_with("/>")
        {
            let low = rest.to_ascii_lowercase();
            rest = low.find(&format!("</{name}")).map_or("", |e| {
                rest[e..].find('>').map_or("", |g| &rest[e + g + 1..])
            });
            continue;
        }
        v.push(Token::Tag { name, close });
    }
    v
}
pub fn text_of(html: &str) -> String {
    let mut o = String::new();
    let (mut pre, mut lists, mut cell): (usize, Vec<Option<u32>>, bool) = (0, vec![], false);
    let line = |o: &mut String, n: usize| {
        while o.ends_with([' ', '\t']) {
            o.pop();
        }
        if !o.is_empty() {
            let have = o.len() - o.trim_end_matches('\n').len();
            (have..n).for_each(|_| o.push('\n'));
        }
    };
    for t in tokens(html) {
        match t {
            Token::Text(t) => {
                let t = unescape(t);
                if pre > 0 {
                    o.push_str(&t);
                    continue;
                }
                for (i, w) in t.split([' ', '\n', '\r', '\t']).enumerate() {
                    if i > 0 && !o.is_empty() && !o.ends_with([' ', '\n', '\t']) {
                        o.push(' ');
                    }
                    o.push_str(w);
                }
            }
            Token::Tag { name, close } => match (name.as_str(), close) {
                ("pre", c) => {
                    line(&mut o, 2);
                    pre = if c { pre.saturating_sub(1) } else { pre + 1 }
                }
                ("br", _) => o.push('\n'),
                ("ul", false) => {
                    lists.push(None);
                    line(&mut o, 1)
                }
                ("ol", false) => {
                    lists.push(Some(0));
                    line(&mut o, 1)
                }
                ("ul" | "ol", true) => {
                    lists.pop();
                    line(&mut o, if lists.is_empty() { 2 } else { 1 })
                }
                ("li", false) => {
                    line(&mut o, 1);
                    o.push_str(&"  ".repeat(lists.len().saturating_sub(1)));
                    match lists.last_mut() {
                        Some(Some(n)) => {
                            *n += 1;
                            o.push_str(&format!("{n}. "))
                        }
                        _ => o.push_str("- "),
                    }
                }
                ("td" | "th", false) => {
                    if cell {
                        o.truncate(o.trim_end_matches(' ').len());
                        o.push('\t')
                    }
                    cell = true
                }
                ("tr", _) => {
                    cell = false;
                    line(&mut o, 1)
                }
                (
                    "p" | "div" | "section" | "article" | "table" | "blockquote" | "h1" | "h2"
                    | "h3" | "h4" | "h5" | "h6" | "hr" | "figure" | "header" | "footer",
                    _,
                ) if !cell && lists.is_empty() => line(&mut o, 2),
                _ => {}
            },
        }
    }
    let mut o = o.trim().to_string();
    o.push('\n');
    o
}

/// Puts pictures that lie beside the page (or below its folder) into the page itself. Nothing else is read.
pub fn embed_pictures(html: &str, dir: Option<&Path>) -> String {
    let Some(dir) = dir.and_then(|d| d.canonicalize().ok()) else {
        return html.into();
    };
    let mut o = String::with_capacity(html.len());
    let mut rest = html;
    let mut left = 200usize << 20;
    let low = html.to_ascii_lowercase();
    let mut at = 0;
    while let Some(i) = low[at..].find("<img") {
        let end = html[at + i..].find('>').map_or(html.len(), |e| at + i + e);
        let tag = &html[at + i..end];
        let src = low[at + i..end].find("src=").and_then(|s| {
            let v = &tag[s + 4..];
            let q = v.chars().next()?;
            let (skip, v) = if matches!(q, '"' | '\'') {
                (1, v[1..].split(q).next()?)
            } else {
                (0, v.split([' ', '/']).next()?)
            };
            Some((s + 4 + skip, v))
        });
        if let Some((s, v)) =
            src.filter(|(_, v)| !v.contains(':') && !v.starts_with(['/', '\\', '#']))
        {
            let name = percent(&unescape(v));
            // The canonical path must stay inside, so ".." and links cannot reach other folders.
            let file = dir
                .join(name.split(['?', '#']).next().unwrap_or(""))
                .canonicalize()
                .ok()
                .filter(|f| f.starts_with(&dir));
            let kind = file.as_ref().and_then(|f| f.extension()).and_then(|e| {
                match e.to_string_lossy().to_ascii_lowercase().as_str() {
                    "png" => Some("png"),
                    "jpg" | "jpeg" => Some("jpeg"),
                    "gif" => Some("gif"),
                    "webp" => Some("webp"),
                    "bmp" => Some("bmp"),
                    "svg" => Some("svg+xml"),
                    _ => None,
                }
            });
            if let (Some(f), Some(k)) = (file, kind) {
                if std::fs::metadata(&f).is_ok_and(|m| (m.len() as usize) < left) {
                    if let Ok(b) = std::fs::read(&f) {
                        left -= b.len();
                        let from = at + i + s;
                        o.push_str(&html[html.len() - rest.len()..from]);
                        o.push_str(&data_uri(k, &b));
                        rest = &html[from + v.len()..];
                    }
                }
            }
        }
        at = end;
    }
    o.push_str(rest);
    o
}
pub fn data_uri(kind: &str, b: &[u8]) -> String {
    format!(
        "data:image/{kind};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(b)
    )
}
pub fn percent(s: &str) -> String {
    let b = s.as_bytes();
    let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        match (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            Some(v) => {
                o.push(v);
                i += 3
            }
            None => {
                o.push(b[i]);
                i += 1
            }
        }
    }
    String::from_utf8_lossy(&o).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn html_becomes_readable_text() {
        let t = text_of("<title>x</title><h1>Head &amp; more</h1><p>One\n two<br>three</p><script>bad()</script><ol><li>a<li>b</ol><table><tr><th>A<th>B</tr><tr><td>1<td>2</tr></table><pre> keep  it</pre>1 < 2 &uuml;");
        assert_eq!(
            t,
            "Head & more\n\nOne two\nthree\n\n1. a\n2. b\n\nA\tB\n1\t2\n\n keep  it\n\n1 < 2 ü\n"
        );
    }
    #[test]
    fn encodings() {
        assert_eq!(decode(b"\xff\xfeH\0i\0"), "Hi");
        assert_eq!(decode("Grüße".as_bytes()), "Grüße");
        assert_eq!(
            decode(b"Stra\xdfe, Gr\xfc\xdfe und sch\xf6ne T\xe4ge"),
            "Straße, Grüße und schöne Täge"
        );
    }
    #[test]
    fn only_pictures_below_the_folder_are_embedded() {
        let d = std::env::temp_dir().join(format!("ofpdf-embed-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("out.png"), b"no").unwrap();
        std::fs::write(d.join("sub/a b.png"), b"yes").unwrap();
        std::fs::write(d.join("sub/c.txt"), b"no").unwrap();
        let h = "<p><img src=\"a%20b.png\" alt=x><IMG src='../out.png'><img src=c.txt><img src=\"http://x/y.png\"> end";
        let r = embed_pictures(h, Some(&d.join("sub")));
        assert_eq!(r, h.replace("a%20b.png", &data_uri("png", b"yes")));
        std::fs::remove_dir_all(d).unwrap();
    }
}
