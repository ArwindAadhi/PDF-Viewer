//! Puts filled-in data into an XFA form. Its design and scripts stay as they are.
use crate::{deref, forms, Error};
use lopdf::{dictionary, Object, Stream};

pub fn with_data(bytes: &[u8], password: Option<&str>, data: &[u8]) -> Result<Vec<u8>, Error> {
    crate::sign::aside(|| run(bytes, password, data))
}
/// The engine only updates forms whose data is a part of its own. Forms in one piece are divided for it, in memory.
pub fn divided(bytes: Vec<u8>, password: Option<&str>) -> Result<Vec<u8>, Error> {
    let r = crate::sign::aside(|| divide(&bytes, password))?;
    Ok(r.unwrap_or(bytes))
}
fn divide(bytes: &[u8], password: Option<&str>) -> Result<Option<Vec<u8>>, Error> {
    let (mut d, lock) = crate::sign::open(bytes, password)?;
    let Some(mut form) = forms::acroform(&d) else {
        return Ok(None);
    };
    let Ok(Object::Stream(s)) = form.get(b"XFA").map(|x| deref(&d, x).clone()) else {
        return Ok(None);
    };
    let mut xml = plain(&s)?;
    let data = match find(&xml, b"<xfa:datasets") {
        Some(a) => xml[a..].to_vec(),
        None => vec![],
    };
    let at =
        cut(&mut xml, b"<xfa:datasets", b"</xfa:datasets>").or_else(|| find(&xml, b"</xdp:xdp>"));
    let Some(at) = at else {
        return Ok(None);
    };
    let data = match find(&data, b"</xfa:datasets>") {
        Some(e) => data[..e + 15].to_vec(),
        None => br#"<xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><xfa:data/></xfa:datasets>"#.to_vec(),
    };
    let rest = xml.split_off(at);
    let mut parts: Vec<Object> = vec![];
    for (name, x) in [("preamble", xml), ("datasets", data), ("postamble", rest)] {
        parts.push(Object::string_literal(name));
        parts.push(d.add_object(packed(x)).into());
    }
    form.set("XFA", parts);
    d.catalog_mut()?.set("AcroForm", form);
    if let Some(s) = &lock {
        d.encrypt(s)?;
    }
    let mut out = vec![];
    d.save_to(&mut out)
        .map_err(|e| Error::Other(e.to_string()))?;
    Ok(Some(out))
}
fn plain(s: &Stream) -> Result<Vec<u8>, Error> {
    s.get_plain_content()
        .map_err(|_| "The form in this document is damaged.".into())
}
fn run(bytes: &[u8], password: Option<&str>, data: &[u8]) -> Result<Vec<u8>, Error> {
    let (mut d, lock) = crate::sign::open(bytes, password)?;
    if !forms::signatures(&d).is_empty() {
        return Err(Error::Signed);
    }
    let missing = || Error::from("This document has no XFA form.");
    let mut form = forms::acroform(&d).ok_or_else(missing)?;
    let old = deref(&d, form.get(b"XFA").map_err(|_| missing())?).clone();
    let new: Object =
        match old {
            Object::Array(list) => {
                let mut out: Vec<Object> = vec![];
                let stream = d.add_object(packed(data.to_vec()));
                let mut done = false;
                for p in list.as_chunks::<2>().0 {
                    let name = deref(&d, &p[0]).as_str().unwrap_or_default().to_vec();
                    match name.as_slice() {
                        // A saved state of the form that would show the old values
                        b"form" => {}
                        b"datasets" => {
                            out.extend([p[0].clone(), stream.into()]);
                            done = true;
                        }
                        _ => {
                            out.extend_from_slice(p);
                            if name == b"template"
                                && !list.as_chunks::<2>().0.iter().any(|q| {
                                    deref(&d, &q[0]).as_str().is_ok_and(|s| s == b"datasets")
                                })
                            {
                                out.extend([Object::string_literal("datasets"), stream.into()]);
                                done = true;
                            }
                        }
                    }
                }
                if !done {
                    return Err(missing());
                }
                out.into()
            }
            Object::Stream(s) => {
                let mut xml = plain(&s)?;
                cut(&mut xml, b"<form ", b"</form>");
                let at = cut(&mut xml, b"<xfa:datasets", b"</xfa:datasets>")
                    .or_else(|| find(&xml, b"</xdp:xdp>"))
                    .ok_or_else(missing)?;
                xml.splice(at..at, data.iter().copied());
                d.add_object(packed(xml)).into()
            }
            _ => return Err(missing()),
        };
    form.set("XFA", new);
    let id = d.add_object(form);
    let root = d.catalog_mut()?;
    root.set("AcroForm", id);
    // Extra rights that Adobe granted for the unchanged file; they are invalid now.
    root.remove(b"Perms");
    d.prune_objects();
    if let Some(s) = &lock {
        d.encrypt(s)?;
    }
    let mut out = Vec::with_capacity(bytes.len() + data.len());
    d.save_to(&mut out)
        .map_err(|e| Error::Other(e.to_string()))?;
    Ok(out)
}
fn packed(xml: Vec<u8>) -> Stream {
    let mut s = Stream::new(dictionary! {}, xml);
    let _ = s.compress();
    s
}
fn find(b: &[u8], n: &[u8]) -> Option<usize> {
    b.windows(n.len()).position(|w| w == n)
}
/// Removes a part of the XML and says where it was.
fn cut(b: &mut Vec<u8>, from: &[u8], to: &[u8]) -> Option<usize> {
    let a = find(b, from)?;
    let e = a + find(&b[a..], to)? + to.len();
    b.drain(a..e);
    Some(a)
}
