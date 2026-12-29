//! Small helpers for the zipped XML of office files and e-books, with limits against hostile files.
use crate::{Error, Result};
use quick_xml::events::Event;
use std::io::{Cursor, Read};

pub struct Zip<'a> {
    z: zip::ZipArchive<Cursor<&'a [u8]>>,
    left: u64,
}
const MAX_ENTRY: u64 = 256 << 20;
const MAX_ALL: u64 = 1 << 30;
impl<'a> Zip<'a> {
    pub fn open(b: &'a [u8]) -> Result<Self> {
        let z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| {
            Error::Other(
                "The file is damaged, or it is not the kind of document its name says.".into(),
            )
        })?;
        Ok(Self { z, left: MAX_ALL })
    }
    pub fn bytes(&mut self, name: &str) -> Result<Vec<u8>> {
        let f = self.z.by_name(name).map_err(|_| {
            Error::Other(format!("The file is damaged: its part {name} is missing."))
        })?;
        // The stated size can lie, so count what really comes out.
        let max = MAX_ENTRY.min(self.left);
        let mut v = vec![];
        f.take(max + 1).read_to_end(&mut v).map_err(|_| {
            Error::Other(
                "The file is damaged, or it is not the kind of document its name says.".into(),
            )
        })?;
        if v.len() as u64 > max {
            return Err("The file unpacks to an unreasonable size and was not converted.".into());
        }
        self.left -= v.len() as u64;
        Ok(v)
    }
    pub fn xml(&mut self, name: &str) -> Result<Node> {
        parse(&crate::markup::decode(&self.bytes(name)?))
    }
}

#[derive(Debug, Default, Clone)]
pub struct Node {
    /// without namespace prefix
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<Kid>,
}
#[derive(Debug, Clone)]
pub enum Kid {
    Node(Node),
    Text(String),
}
impl Node {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str())
    }
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.kids.iter().filter_map(|k| match k {
            Kid::Node(n) => Some(n),
            _ => None,
        })
    }
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.nodes().find(|n| n.name == name)
    }
    /// First match at any depth.
    pub fn find(&self, name: &str) -> Option<&Node> {
        self.nodes().find_map(|n| {
            if n.name == name {
                Some(n)
            } else {
                n.find(name)
            }
        })
    }
    pub fn text(&self) -> String {
        self.kids
            .iter()
            .map(|k| match k {
                Kid::Text(t) => t.clone(),
                Kid::Node(n) => n.text(),
            })
            .collect()
    }
}
fn local(n: &str) -> String {
    n.rsplit(':').next().unwrap_or(n).into()
}
/// Entities the document itself defines are ignored, so they can neither grow without end nor read files.
pub fn entity(name: &str) -> Option<String> {
    if let Some(n) = name.strip_prefix('#') {
        let v = n
            .strip_prefix(['x', 'X'])
            .map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
        return char::from_u32(v).map(String::from);
    }
    let c = match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "mdash" => "—",
        "ndash" => "–",
        "hellip" => "…",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "bull" => "•",
        "middot" => "·",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "deg" => "°",
        "euro" => "€",
        "pound" => "£",
        "times" => "×",
        "shy" => "\u{ad}",
        "laquo" => "«",
        "raquo" => "»",
        "auml" => "ä",
        "ouml" => "ö",
        "uuml" => "ü",
        "Auml" => "Ä",
        "Ouml" => "Ö",
        "Uuml" => "Ü",
        "szlig" => "ß",
        "eacute" => "é",
        "egrave" => "è",
        "agrave" => "à",
        "ccedil" => "ç",
        "ntilde" => "ñ",
        _ => return None,
    };
    Some(c.into())
}
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest
            .char_indices()
            .take(12)
            .find(|c| c.1 == ';')
            .map(|c| c.0);
        match end.and_then(|e| entity(&rest[1..e]).map(|t| (e, t))) {
            Some((e, t)) => {
                out.push_str(&t);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn parse(s: &str) -> Result<Node> {
    let mut r = quick_xml::Reader::from_str(s);
    r.config_mut().check_end_names = false;
    let mut stack = vec![Node::default()];
    let text = |stack: &mut Vec<Node>, t: String| {
        let kids = &mut stack.last_mut().unwrap().kids;
        match kids.last_mut() {
            Some(Kid::Text(x)) => x.push_str(&t),
            _ => kids.push(Kid::Text(t)),
        }
    };
    let open = |e: &quick_xml::events::BytesStart| Node {
        name: local(e.name().as_ref()),
        attrs: e
            .attributes()
            .with_checks(false)
            .flatten()
            .map(|a| (local(a.key.as_ref()), unescape(&a.value)))
            .collect(),
        kids: vec![],
    };
    loop {
        match r
            .read_event()
            .map_err(|e| Error::Other(format!("The file is damaged: {e}")))?
        {
            Event::Start(e) => {
                if stack.len() > 400 {
                    return Err("The file is nested too deeply.".into());
                }
                stack.push(open(&e));
            }
            Event::Empty(e) => stack.last_mut().unwrap().kids.push(Kid::Node(open(&e))),
            Event::End(_) => {
                if stack.len() > 1 {
                    let n = stack.pop().unwrap();
                    stack.last_mut().unwrap().kids.push(Kid::Node(n));
                }
            }
            Event::Text(t) => text(&mut stack, unescape(&t)),
            Event::CData(t) => text(&mut stack, t.to_string()),
            Event::GeneralRef(t) => {
                if let Some(v) = entity(&t) {
                    text(&mut stack, v);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    while stack.len() > 1 {
        let n = stack.pop().unwrap();
        stack.last_mut().unwrap().kids.push(Kid::Node(n));
    }
    Ok(stack.pop().unwrap())
}
/// Text for the inside of HTML or XML.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            // XML has no way to write these.
            c if (c < ' ' && !matches!(c, '\n' | '\t' | '\r'))
                || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => o.push(c),
        }
    }
    o
}
