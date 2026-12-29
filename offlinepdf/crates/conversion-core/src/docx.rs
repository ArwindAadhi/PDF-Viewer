//! Word documents as a web page: text, headings, lists, tables, pictures and notes.
use crate::xml::{esc, Node, Zip};
use crate::{markup, Result};
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Default)]
struct Style {
    based: Option<String>,
    level: Option<u8>,
    num: Option<(String, u8)>,
    run: Run,
}
#[derive(Default, Clone, PartialEq)]
struct Run {
    b: Option<bool>,
    i: Option<bool>,
    u: Option<bool>,
    s: Option<bool>,
    color: Option<String>,
    size: Option<f32>,
    mark: Option<String>,
    up: i8,
}
impl Run {
    fn over(&self, base: &Run) -> Run {
        Run {
            b: self.b.or(base.b),
            i: self.i.or(base.i),
            u: self.u.or(base.u),
            s: self.s.or(base.s),
            color: self.color.clone().or(base.color.clone()),
            size: self.size.or(base.size),
            mark: self.mark.clone().or(base.mark.clone()),
            up: if self.up != 0 { self.up } else { base.up },
        }
    }
}
fn val(n: &Node, k: &str) -> Option<String> {
    n.child(k).and_then(|c| c.attr("val")).map(String::from)
}
/// A switch such as <w:b/>; it can also be written out as "off".
fn on(p: &Node, k: &str) -> Option<bool> {
    p.child(k)
        .map(|c| !matches!(c.attr("val"), Some("0" | "false" | "none" | "off")))
}
fn run_of(p: Option<&Node>) -> Run {
    let Some(p) = p else { return Run::default() };
    let hex = |v: String| {
        (v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{v}"))
    };
    Run {
        b: on(p, "b"),
        i: on(p, "i"),
        u: on(p, "u"),
        s: on(p, "strike").or(on(p, "dstrike")),
        color: val(p, "color").and_then(hex).filter(|c| c != "#000000"),
        size: val(p, "sz")
            .and_then(|v| v.parse::<f32>().ok())
            .map(|v| v / 2.0),
        mark: val(p, "highlight")
            .filter(|v| v != "none" && v.bytes().all(|b| b.is_ascii_alphabetic()))
            .or_else(|| {
                p.child("shd")
                    .and_then(|s| s.attr("fill"))
                    .map(String::from)
                    .and_then(hex)
            }),
        up: match val(p, "vertAlign").as_deref() {
            Some("superscript") => 1,
            Some("subscript") => -1,
            _ => 0,
        },
    }
}

struct Doc<'a> {
    zip: Zip<'a>,
    styles: HashMap<String, Style>,
    /// numbering id and level to "is a bullet"
    lists: HashMap<(String, u8), bool>,
    rels: HashMap<String, String>,
    notes: HashMap<String, Node>,
    used_notes: Vec<String>,
    /// lists that are open right now: numbered or not
    open: Vec<bool>,
    counts: HashMap<(String, u8), u32>,
}
pub fn html(b: &[u8]) -> Result<String> {
    let mut zip = Zip::open(b)?;
    let doc = zip.xml("word/document.xml")?;
    let mut d = Doc {
        styles: HashMap::new(),
        lists: HashMap::new(),
        rels: HashMap::new(),
        notes: HashMap::new(),
        used_notes: vec![],
        open: vec![],
        counts: HashMap::new(),
        zip,
    };
    if let Ok(s) = d.zip.xml("word/styles.xml") {
        for s in s
            .find("styles")
            .into_iter()
            .flat_map(|s| s.nodes())
            .filter(|s| s.name == "style")
        {
            let name = val(s, "name").unwrap_or_default().to_lowercase();
            let p = s.child("pPr");
            let level = if name == "title" {
                Some(1)
            } else {
                name.strip_prefix("heading ")
                    .and_then(|n| n.parse().ok())
                    .or_else(|| {
                        p.and_then(|p| val(p, "outlineLvl"))
                            .and_then(|v| v.parse::<u8>().ok())
                            .filter(|v| *v < 6)
                            .map(|v| v + 1)
                    })
            };
            let num = p.and_then(|p| p.child("numPr")).and_then(|n| {
                Some((
                    val(n, "numId")?,
                    val(n, "ilvl").and_then(|v| v.parse().ok()).unwrap_or(0),
                ))
            });
            d.styles.insert(
                s.attr("styleId").unwrap_or("").into(),
                Style {
                    based: val(s, "basedOn"),
                    level,
                    num,
                    run: run_of(s.child("rPr")),
                },
            );
        }
    }
    if let Ok(n) = d.zip.xml("word/numbering.xml") {
        let root = n.find("numbering").cloned().unwrap_or_default();
        let mut kinds = HashMap::new();
        for a in root.nodes().filter(|a| a.name == "abstractNum") {
            for l in a.nodes().filter(|l| l.name == "lvl") {
                let at: u8 = l.attr("ilvl").and_then(|v| v.parse().ok()).unwrap_or(0);
                kinds.insert(
                    (a.attr("abstractNumId").unwrap_or("").to_string(), at),
                    matches!(val(l, "numFmt").as_deref(), Some("bullet" | "none")),
                );
            }
        }
        for m in root.nodes().filter(|a| a.name == "num") {
            let a = val(m, "abstractNumId").unwrap_or_default();
            for ((k, l), bullet) in &kinds {
                if *k == a {
                    d.lists
                        .insert((m.attr("numId").unwrap_or("").into(), *l), *bullet);
                }
            }
        }
    }
    if let Ok(r) = d.zip.xml("word/_rels/document.xml.rels") {
        for r in r.find("Relationships").into_iter().flat_map(|r| r.nodes()) {
            d.rels.insert(
                r.attr("Id").unwrap_or("").into(),
                r.attr("Target").unwrap_or("").into(),
            );
        }
    }
    for (f, k) in [("word/footnotes.xml", "f"), ("word/endnotes.xml", "e")] {
        if let Ok(n) = d.zip.xml(f) {
            for n in n
                .nodes()
                .flat_map(|n| n.nodes())
                .filter(|n| n.attr("type").is_none())
            {
                d.notes
                    .insert(format!("{k}{}", n.attr("id").unwrap_or("")), n.clone());
            }
        }
    }
    let title = d
        .zip
        .xml("docProps/core.xml")
        .ok()
        .and_then(|c| c.find("title").map(|t| t.text()))
        .filter(|t| !t.trim().is_empty())
        .unwrap_or("Document".into());
    let mut o = String::new();
    d.blocks(
        doc.find("body")
            .ok_or("The file is damaged: it has no text part.")?,
        &mut o,
    );
    if !d.used_notes.is_empty() {
        o.push_str("<hr>\n");
        // A note can refer to another one, so the list may grow while it is written.
        let mut i = 0;
        while i < d.used_notes.len() {
            let n = d.notes.remove(&d.used_notes[i]).unwrap_or_default();
            let mut t = String::new();
            d.blocks(&n, &mut t);
            let _ = write!(
                o,
                "<div class=\"note\" id=\"note-{0}\"><sup>{0}</sup> {t}</div>",
                i + 1
            );
            i += 1;
        }
    }
    Ok(markup::document(
        &title,
        ".note{font-size:.9em}.note p{display:inline}.break{break-before:page}",
        &o,
    ))
}
impl Doc<'_> {
    fn close(&mut self, to: usize, o: &mut String) {
        while self.open.len() > to {
            o.push_str(if self.open.pop() == Some(true) {
                "</li></ol>\n"
            } else {
                "</li></ul>\n"
            });
        }
    }
    fn blocks(&mut self, n: &Node, o: &mut String) {
        let outer = std::mem::take(&mut self.open);
        self.inner(n, o);
        self.close(0, o);
        self.open = outer;
    }
    fn inner(&mut self, n: &Node, o: &mut String) {
        for k in n.nodes() {
            match k.name.as_str() {
                "p" => self.paragraph(k, o),
                "tbl" => {
                    self.close(0, o);
                    self.table(k, o);
                }
                "sdt" | "sdtContent" | "customXml" | "ins" | "smartTag" => self.inner(k, o),
                _ => {}
            }
        }
    }
    fn table(&mut self, n: &Node, o: &mut String) {
        // Vertically merged cells: count how far each one reaches down.
        let rows: Vec<&Node> = n.nodes().filter(|r| r.name == "tr").collect();
        let cells = |r: &Node| -> Vec<(usize, usize, Option<bool>)> {
            let mut at = 0;
            r.nodes()
                .filter(|c| c.name == "tc")
                .map(|c| {
                    let p = c.child("tcPr");
                    let span = p
                        .and_then(|p| val(p, "gridSpan"))
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1)
                        .clamp(1, 200);
                    let merge = p
                        .and_then(|p| p.child("vMerge"))
                        .map(|m| m.attr("val") == Some("restart"));
                    at += span;
                    (at - span, span, merge)
                })
                .collect()
        };
        let map: Vec<_> = rows.iter().map(|r| cells(r)).collect();
        o.push_str("<table>\n");
        for (y, r) in rows.iter().enumerate() {
            o.push_str("<tr>");
            for (c, (at, span, merge)) in r.nodes().filter(|c| c.name == "tc").zip(&map[y]) {
                if *merge == Some(false) {
                    continue;
                }
                let down = if *merge == Some(true) {
                    1 + map[y + 1..]
                        .iter()
                        .take_while(|r| r.iter().any(|x| x.0 == *at && x.2 == Some(false)))
                        .count()
                } else {
                    1
                };
                o.push_str("<td");
                if *span > 1 {
                    let _ = write!(o, " colspan=\"{span}\"");
                }
                if down > 1 {
                    let _ = write!(o, " rowspan=\"{down}\"");
                }
                if let Some(f) = c
                    .child("tcPr")
                    .and_then(|p| p.child("shd"))
                    .and_then(|s| s.attr("fill"))
                    .filter(|f| {
                        f.len() == 6 && f.bytes().all(|b| b.is_ascii_hexdigit()) && *f != "FFFFFF"
                    })
                {
                    let _ = write!(o, " style=\"background:#{f}\"");
                }
                o.push('>');
                self.blocks(c, o);
                o.push_str("</td>");
            }
            o.push_str("</tr>\n");
        }
        o.push_str("</table>\n");
    }
    fn style<T>(&self, id: Option<&str>, f: impl Fn(&Style) -> Option<T>) -> Option<T> {
        let mut at = id.map(String::from);
        for _ in 0..12 {
            let s = self.styles.get(at.as_deref()?)?;
            if let Some(v) = f(s) {
                return Some(v);
            }
            at = s.based.clone();
        }
        None
    }
    fn style_run(&self, id: Option<&str>) -> Run {
        let (mut r, mut at) = (Run::default(), id.map(String::from));
        for _ in 0..12 {
            let Some(s) = at.as_deref().and_then(|a| self.styles.get(a)) else {
                break;
            };
            r = r.over(&s.run);
            at = s.based.clone();
        }
        r
    }
    fn paragraph(&mut self, n: &Node, o: &mut String) {
        let p = n.child("pPr");
        let id = p.and_then(|p| val(p, "pStyle"));
        let level = self.style(id.as_deref(), |s| s.level);
        let direct = p.and_then(|p| p.child("numPr")).map(|n| {
            (
                val(n, "numId").unwrap_or_default(),
                val(n, "ilvl").and_then(|v| v.parse().ok()).unwrap_or(0u8),
            )
        });
        let num = direct
            .or_else(|| self.style(id.as_deref(), |s| s.num.clone()))
            .filter(|(i, l)| self.lists.contains_key(&(i.clone(), *l)));
        let mut t = String::new();
        // Headings already look like headings.
        let base = if level.is_some() {
            Run::default()
        } else {
            self.style_run(id.as_deref())
        };
        self.runs(n, &base, level.is_some(), &mut t);
        let mut attrs = String::new();
        if p.is_some_and(|p| on(p, "pageBreakBefore") == Some(true)) {
            attrs.push_str(" class=\"break\"");
        }
        if let Some(a) = p.and_then(|p| val(p, "jc")).and_then(|j| match j.as_str() {
            "center" => Some("center"),
            "right" | "end" => Some("right"),
            "both" => Some("justify"),
            _ => None,
        }) {
            let _ = write!(attrs, " style=\"text-align:{a}\"");
        }
        if p.is_some_and(|p| on(p, "bidi") == Some(true)) {
            attrs.push_str(" dir=\"rtl\"");
        }
        match (num, level) {
            (Some((i, l)), None) => {
                let ordered = !self.lists[&(i.clone(), l)];
                let depth = l as usize + 1;
                self.close(depth, o);
                if self.open.len() == depth && self.open.last() != Some(&ordered) {
                    self.close(depth - 1, o);
                }
                let c = self.counts.entry((i.clone(), l)).or_default();
                *c += 1;
                let c = *c;
                self.counts.retain(|k, _| k.0 != i || k.1 <= l);
                if self.open.len() == depth {
                    o.push_str("</li>\n");
                }
                while self.open.len() < depth {
                    if !self.open.is_empty()
                        && self.open.len() + 1 < depth
                        && o.ends_with("</li>\n")
                    {
                        break;
                    }
                    let last = self.open.len() + 1 == depth;
                    let start = if last && ordered && c > 1 {
                        format!(" start=\"{c}\"")
                    } else {
                        String::new()
                    };
                    o.push_str(&if ordered {
                        format!("<ol{start}>\n")
                    } else {
                        "<ul>\n".into()
                    });
                    if !last {
                        o.push_str("<li>");
                    }
                    self.open.push(ordered);
                }
                let _ = write!(o, "<li{attrs}>{t}");
            }
            (_, level) => {
                self.close(0, o);
                if t.is_empty() {
                    return;
                }
                let tag = level.map_or("p".into(), |l| format!("h{}", l.clamp(1, 6)));
                let _ = writeln!(o, "<{tag}{attrs}>{t}</{tag}>");
            }
        }
    }
    fn runs(&mut self, n: &Node, base: &Run, heading: bool, o: &mut String) {
        for k in n.nodes() {
            match k.name.as_str() {
                "r" => {
                    let p = k.child("rPr");
                    let own = run_of(p);
                    let named = self.style_run(p.and_then(|p| val(p, "rStyle")).as_deref());
                    let mut r = own.over(&named).over(base);
                    if heading {
                        (r.b, r.size) = (None, None);
                    }
                    let mut t = String::new();
                    self.content(k, &mut t);
                    wrap(&t, &r, o);
                }
                "hyperlink" => {
                    let to = k
                        .attr("id")
                        .and_then(|i| self.rels.get(i))
                        .filter(|u| {
                            ["http://", "https://", "mailto:"]
                                .iter()
                                .any(|p| u.to_lowercase().starts_with(p))
                        })
                        .cloned();
                    if let Some(u) = &to {
                        let _ = write!(o, "<a href=\"{}\">", esc(u));
                    }
                    self.runs(k, base, heading, o);
                    if to.is_some() {
                        o.push_str("</a>");
                    }
                }
                "ins" | "sdt" | "sdtContent" | "smartTag" | "customXml" | "fldSimple" | "dir"
                | "bdo" => self.runs(k, base, heading, o),
                "oMath" | "oMathPara" => o.push_str(&esc(&k.text())),
                _ => {}
            }
        }
    }
    fn content(&mut self, n: &Node, o: &mut String) {
        for k in n.nodes() {
            match k.name.as_str() {
                "t" => o.push_str(&esc(&k.text())),
                "tab" | "ptab" => o.push_str("&emsp;"),
                "cr" => o.push_str("<br>"),
                "br" if k.attr("type") == Some("page") => {
                    o.push_str("<span class=\"break\" style=\"display:block\"></span>")
                }
                "br" => o.push_str("<br>"),
                "noBreakHyphen" => o.push('\u{2011}'),
                "sym" => o.push('•'),
                "footnoteReference" | "endnoteReference" => {
                    let id = format!("{}{}", &k.name[..1], k.attr("id").unwrap_or(""));
                    if self.notes.contains_key(&id) && !self.used_notes.contains(&id) {
                        self.used_notes.push(id);
                        let _ = write!(
                            o,
                            "<sup><a href=\"#note-{0}\">{0}</a></sup>",
                            self.used_notes.len()
                        );
                    }
                }
                // Two versions of the same thing; the first is the one meant for current programs.
                "AlternateContent" => {
                    if let Some(c) = k.child("Choice").or(k.child("Fallback")) {
                        self.content(c, o);
                    }
                }
                "drawing" | "pict" | "object" => self.picture(k, o),
                _ => {}
            }
        }
    }
    fn picture(&mut self, n: &Node, o: &mut String) {
        for k in n.nodes() {
            match k.name.as_str() {
                "txbxContent" => {
                    let mut t = String::new();
                    self.blocks(k, &mut t);
                    // Text boxes hang inside a line of text, where paragraphs are not allowed.
                    o.push_str(
                        &t.replace("<p", "<span style=\"display:block\"")
                            .replace("</p>", "</span>"),
                    );
                }
                "blip" | "imagedata" => {
                    let Some(t) = k
                        .attr("embed")
                        .or(k.attr("id"))
                        .and_then(|i| self.rels.get(i))
                        .cloned()
                    else {
                        continue;
                    };
                    let path = if let Some(a) = t.strip_prefix('/') {
                        a.to_string()
                    } else {
                        format!("word/{t}")
                    };
                    let kind = match path
                        .rsplit('.')
                        .next()
                        .unwrap_or("")
                        .to_lowercase()
                        .as_str()
                    {
                        "png" => "png",
                        "jpg" | "jpeg" => "jpeg",
                        "gif" => "gif",
                        "bmp" => "bmp",
                        "svg" => "svg+xml",
                        // Windows metafiles cannot be shown on a web page.
                        _ => continue,
                    };
                    let size = n.find("extent").and_then(|e| {
                        Some((
                            e.attr("cx")?.parse::<f64>().ok()?,
                            e.attr("cy")?.parse::<f64>().ok()?,
                        ))
                    });
                    if let Ok(b) = self.zip.bytes(&path) {
                        let alt = n.find("docPr").and_then(|d| d.attr("descr")).unwrap_or("");
                        let w = size
                            .map_or(String::new(), |s| format!(" width=\"{:.0}\"", s.0 / 9525.0));
                        let _ = write!(
                            o,
                            "<img alt=\"{}\"{w} src=\"{}\">",
                            esc(alt),
                            markup::data_uri(kind, &b)
                        );
                    }
                }
                "Fallback" => {}
                _ => self.picture(k, o),
            }
        }
    }
}
fn wrap(t: &str, r: &Run, o: &mut String) {
    if t.is_empty() {
        return;
    }
    let mut css = String::new();
    if let Some(c) = &r.color {
        let _ = write!(css, "color:{c};");
    }
    if let Some(s) = r.size.filter(|s| (*s - 11.0).abs() > 1.1) {
        let _ = write!(css, "font-size:{s}pt;");
    }
    if let Some(m) = &r.mark {
        let _ = write!(css, "background:{m};");
    }
    let mut tags = vec![];
    for (on, tag) in [
        (r.b == Some(true), "strong"),
        (r.i == Some(true), "em"),
        (r.u == Some(true), "u"),
        (r.s == Some(true), "s"),
        (r.up > 0, "sup"),
        (r.up < 0, "sub"),
    ] {
        if on {
            tags.push(tag);
        }
    }
    if !css.is_empty() {
        let _ = write!(o, "<span style=\"{css}\">");
    }
    for t in &tags {
        let _ = write!(o, "<{t}>");
    }
    o.push_str(t);
    for t in tags.iter().rev() {
        let _ = write!(o, "</{t}>");
    }
    if !css.is_empty() {
        o.push_str("</span>");
    }
}
