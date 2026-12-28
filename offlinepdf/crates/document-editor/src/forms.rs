//! Fills form fields: stores the value and draws how it looks.
use crate::shapes::form;
use crate::text::{n, shape, wrap, Fonts, Needs};
use crate::{deref, name_of, num, real, rect_of, string_of, text_string, Error};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

const PUSH: i64 = 1 << 16;
const MULTILINE: i64 = 1 << 12;
const PASSWORD: i64 = 1 << 13;
const COMB: i64 = 1 << 24;

/// A field that holds a value, with the attributes it inherits.
pub struct Field {
    pub id: ObjectId,
    pub name: String,
    pub attrs: Dictionary,
    pub widgets: Vec<ObjectId>,
}
const INHERITED: [&[u8]; 8] = [b"FT", b"Ff", b"V", b"DA", b"Q", b"MaxLen", b"Opt", b"TU"];

pub fn acroform(doc: &Document) -> Option<Dictionary> {
    deref(doc, doc.catalog().ok()?.get(b"AcroForm").ok()?)
        .as_dict()
        .ok()
        .cloned()
}

pub fn fields(doc: &Document) -> Vec<Field> {
    let Some(form) = acroform(doc) else {
        return vec![];
    };
    let mut base = Dictionary::new();
    for k in [&b"DA"[..], b"Q"] {
        if let Ok(v) = form.get(k) {
            base.set(k, v.clone());
        }
    }
    let mut out = vec![];
    let mut seen = HashSet::new();
    for r in refs(doc, form.get(b"Fields").ok()) {
        walk(doc, r, String::new(), &base, &mut seen, &mut out, 0);
    }
    out
}
fn refs(doc: &Document, o: Option<&Object>) -> Vec<ObjectId> {
    o.and_then(|o| deref(doc, o).as_array().ok())
        .into_iter()
        .flatten()
        .filter_map(|o| o.as_reference().ok())
        .collect()
}
fn walk(
    doc: &Document,
    id: ObjectId,
    prefix: String,
    up: &Dictionary,
    seen: &mut HashSet<ObjectId>,
    out: &mut Vec<Field>,
    depth: usize,
) {
    if depth > 40 || !seen.insert(id) {
        return;
    }
    let Ok(d) = doc.get_dictionary(id) else {
        return;
    };
    let mut attrs = up.clone();
    for k in INHERITED {
        if let Ok(v) = d.get(k) {
            attrs.set(k, v.clone());
        }
    }
    let name = match d.get(b"T").ok().map(|t| string_of(deref(doc, t))) {
        Some(t) if prefix.is_empty() => t,
        Some(t) => format!("{prefix}.{t}"),
        None => prefix,
    };
    let kids = refs(doc, d.get(b"Kids").ok());
    let (sub, widgets): (Vec<_>, Vec<_>) = kids
        .into_iter()
        .partition(|k| doc.get_dictionary(*k).is_ok_and(|k| k.has(b"T")));
    let own = d.get(b"Subtype").is_ok_and(|s| name_of(s) == "Widget");
    if own || !widgets.is_empty() || (sub.is_empty() && attrs.has(b"FT")) {
        out.push(Field {
            id,
            name: name.clone(),
            attrs: attrs.clone(),
            widgets: if own { vec![id] } else { widgets },
        });
    }
    for k in sub {
        walk(doc, k, name.clone(), &attrs, seen, out, depth + 1);
    }
}

/// Boxes of signature fields that hold a signature.
pub fn signatures(doc: &Document) -> Vec<ObjectId> {
    fields(doc)
        .into_iter()
        .filter(|f| {
            f.attrs
                .get(b"FT")
                .is_ok_and(|t| name_of(deref(doc, t)) == "Sig")
                && f.attrs
                    .get(b"V")
                    .is_ok_and(|v| deref(doc, v).as_dict().is_ok())
        })
        .flat_map(|f| f.widgets.into_iter().chain([f.id]))
        .collect()
}

/// On-state names of a checkbox or radio widget.
fn states(doc: &Document, w: ObjectId) -> Vec<String> {
    let Ok(d) = doc.get_dictionary(w) else {
        return vec![];
    };
    d.get(b"AP")
        .ok()
        .and_then(|a| deref(doc, a).as_dict().ok())
        .and_then(|a| a.get(b"N").ok())
        .and_then(|n| deref(doc, n).as_dict().ok())
        .map(|n| {
            n.iter()
                .map(|(k, _)| String::from_utf8_lossy(k).into_owned())
                .filter(|k| k != "Off")
                .collect()
        })
        .unwrap_or_default()
}

pub fn fill(
    doc: &mut Document,
    values: &BTreeMap<String, String>,
    fonts: &mut Fonts,
) -> Result<(), Error> {
    if values.is_empty() {
        return Ok(());
    }
    for f in fields(doc) {
        let Some(value) = values.get(&f.name) else {
            continue;
        };
        let flags = f
            .attrs
            .get(b"Ff")
            .ok()
            .and_then(|v| deref(doc, v).as_i64().ok())
            .unwrap_or(0);
        let ft = f
            .attrs
            .get(b"FT")
            .map(|v| name_of(deref(doc, v)))
            .unwrap_or_default();
        let opt: Vec<(String, String)> = f
            .attrs
            .get(b"Opt")
            .ok()
            .and_then(|o| deref(doc, o).as_array().ok())
            .into_iter()
            .flatten()
            .map(|o| match deref(doc, o) {
                Object::Array(a) if a.len() > 1 => {
                    (string_of(deref(doc, &a[0])), string_of(deref(doc, &a[1])))
                }
                o => (string_of(o), string_of(o)),
            })
            .collect();
        match ft.as_str() {
            "Btn" if flags & PUSH == 0 => {
                let mut chosen = "Off".to_string();
                for w in &f.widgets {
                    let on = states(doc, *w).into_iter().find(|s| {
                        s == value
                            || s.parse::<usize>()
                                .ok()
                                .and_then(|i| opt.get(i))
                                .is_some_and(|o| o.0 == *value)
                    });
                    // Unmatched buttons are switched off.
                    let state = on.unwrap_or_else(|| "Off".into());
                    if state != "Off" {
                        chosen = state.clone();
                    }
                    doc.get_dictionary_mut(*w)?
                        .set("AS", Object::Name(state.into_bytes()));
                }
                if chosen == "Off" && value != "Off" && !value.is_empty() {
                    return Err(Error::Other(format!(
                        "The form field \"{}\" has no option \"{value}\".",
                        f.name
                    )));
                }
                doc.get_dictionary_mut(f.id)?
                    .set("V", Object::Name(chosen.into_bytes()));
            }
            "Tx" | "Ch" => {
                let hit = opt.iter().position(|o| o.1 == *value || o.0 == *value);
                let (store, show) = match hit {
                    Some(i) if ft == "Ch" => (opt[i].0.clone(), opt[i].1.clone()),
                    _ => (value.clone(), value.clone()),
                };
                let show = if flags & PASSWORD != 0 && ft == "Tx" {
                    "*".repeat(show.chars().count())
                } else {
                    show
                };
                for w in &f.widgets {
                    let ap = appearance(doc, *w, &f.attrs, flags, &show, fonts);
                    let d = doc.get_dictionary_mut(*w)?;
                    d.set("AP", dictionary! { "N" => ap });
                    d.remove(b"AS");
                }
                let d = doc.get_dictionary_mut(f.id)?;
                d.set("V", text_string(&store));
                d.remove(b"RV");
                d.remove(b"I");
                if let (Some(i), "Ch") = (hit, ft.as_str()) {
                    d.set("I", vec![(i as i64).into()]);
                }
            }
            _ => {}
        }
    }
    // An XFA copy of the form would still show the old values.
    let catalog = doc.catalog()?.get(b"AcroForm").cloned();
    match catalog {
        Ok(Object::Reference(id)) => drop(doc.get_dictionary_mut(id)?.remove(b"XFA")),
        Ok(Object::Dictionary(mut d)) => {
            d.remove(b"XFA");
            doc.catalog_mut()?.set("AcroForm", d);
        }
        _ => {}
    }
    Ok(())
}

fn color_ops(v: &[f32], stroke: bool) -> String {
    let op = match (v.len(), stroke) {
        (1, false) => "g",
        (1, true) => "G",
        (3, false) => "rg",
        (3, true) => "RG",
        (4, false) => "k",
        (4, true) => "K",
        _ => return String::new(),
    };
    v.iter().map(|x| n(*x) + " ").collect::<String>() + op + "\n"
}

fn appearance(
    doc: &mut Document,
    w: ObjectId,
    attrs: &Dictionary,
    flags: i64,
    text: &str,
    fonts: &mut Fonts,
) -> ObjectId {
    let d = doc.get_dictionary(w).cloned().unwrap_or_default();
    let r = rect_of(doc, d.get(b"Rect").ok()).unwrap_or([0.0, 0.0, 100.0, 20.0]);
    let get = |k: &[u8]| {
        d.get(k)
            .or_else(|_| attrs.get(k))
            .ok()
            .map(|o| deref(doc, o).clone())
    };
    let mk = get(b"MK")
        .and_then(|m| m.as_dict().ok().cloned())
        .unwrap_or_default();
    let colors = |k: &[u8]| -> Vec<f32> {
        mk.get(k)
            .ok()
            .and_then(|a| deref(doc, a).as_array().ok())
            .map(|a| a.iter().filter_map(num).collect())
            .unwrap_or_default()
    };
    let turn = mk
        .get(b"R")
        .ok()
        .and_then(num)
        .map_or(0, |v| (v as i32 / 90).rem_euclid(4));
    let (rw, rh) = (r[2] - r[0], r[3] - r[1]);
    let (bw, bh) = if turn % 2 == 1 { (rh, rw) } else { (rw, rh) };
    let border = get(b"BS")
        .and_then(|b| b.as_dict().ok().cloned())
        .and_then(|b| b.get(b"W").ok().and_then(num))
        .unwrap_or(1.0);
    let (bg, bc) = (colors(b"BG"), colors(b"BC"));
    let align = get(b"Q").and_then(|q| q.as_i64().ok()).unwrap_or(0);
    let max = get(b"MaxLen")
        .and_then(|q| q.as_i64().ok())
        .unwrap_or(0)
        .clamp(0, 500) as usize;
    // Default appearance, such as "0 0 1 rg /Helv 12 Tf".
    let da = get(b"DA").map(|s| string_of(&s)).unwrap_or_default();
    let words: Vec<&str> = da.split_whitespace().collect();
    let mut size = 0.0;
    let mut ink = String::from("0 g\n");
    for (i, w) in words.iter().enumerate() {
        let back = |k: usize| {
            words[i.saturating_sub(k)..i]
                .iter()
                .filter_map(|v| v.parse::<f32>().ok())
                .collect::<Vec<_>>()
        };
        match *w {
            "Tf" => size = back(1).first().copied().unwrap_or(0.0),
            "g" => ink = color_ops(&back(1), false),
            "rg" => ink = color_ops(&back(3), false),
            "k" => ink = color_ops(&back(4), false),
            _ => {}
        }
    }

    let mut c = String::new();
    if !bg.is_empty() {
        let _ = writeln!(c, "{}0 0 {} {} re f", color_ops(&bg, false), n(bw), n(bh));
    }
    if !bc.is_empty() && border > 0.0 {
        let _ = writeln!(
            c,
            "{}{} w {} {} {} {} re S",
            color_ops(&bc, true),
            n(border),
            n(border / 2.0),
            n(border / 2.0),
            n(bw - border),
            n(bh - border)
        );
    }
    let pad = if bc.is_empty() { 2.0 } else { 2.0 + border };
    let (iw, ih) = ((bw - 2.0 * pad).max(1.0), (bh - 2.0 * border).max(1.0));
    let _ = writeln!(
        c,
        "/Tx BMC q {} {} {} {} re W n\n{ink}",
        n(border),
        n(border),
        n(bw - 2.0 * border),
        n(ih)
    );
    let mut needs = Needs::default();
    let place = |width: f32, size: f32| match align {
        1 => (bw - width * size) / 2.0,
        2 => bw - pad - width * size,
        _ => pad,
    };
    if flags & MULTILINE != 0 {
        let mut lines;
        let auto = size <= 0.0;
        if auto {
            size = 12.0;
        }
        loop {
            lines = wrap(text, iw / size, false);
            if !auto || size <= 4.0 || lines.len() as f32 * size * 1.15 <= ih {
                break;
            }
            size -= 0.5;
        }
        for (i, l) in lines.iter().enumerate() {
            let l = shape(l.trim_end(), false);
            let y = bh - pad - size * (0.92 + i as f32 * 1.15);
            if y < -size {
                break;
            }
            let x = place(l.width, size);
            fonts.draw(doc, &mut needs, &mut c, &l, x, y, size, false);
        }
    } else {
        let text: String = text
            .chars()
            .map(|c| if c == '\n' { ' ' } else { c })
            .collect();
        let line = shape(&text, false);
        if size <= 0.0 {
            size = (ih / 1.2).clamp(4.0, 12.0);
            if flags & COMB == 0 && line.width * size > iw {
                size = (iw / line.width).max(4.0);
            }
        }
        let y = (bh - size * 0.72) / 2.0;
        if flags & COMB != 0 && max > 0 {
            let cell = bw / max as f32;
            for (i, ch) in text.chars().take(max).enumerate() {
                let l = shape(&ch.to_string(), false);
                let x = cell * (i as f32 + 0.5) - l.width * size / 2.0;
                fonts.draw(doc, &mut needs, &mut c, &l, x, y, size, false);
            }
        } else {
            let x = place(line.width, size).max(if align == 0 { pad } else { f32::MIN });
            fonts.draw(doc, &mut needs, &mut c, &line, x, y, size, false);
        }
    }
    c.push_str("Q EMC\n");
    let id = form(
        doc,
        [0.0, 0.0, bw, bh],
        c,
        dictionary! { "Font" => needs.dict() },
    );
    if turn > 0 {
        let m = match turn {
            1 => [0.0, 1.0, -1.0, 0.0, rw, 0.0],
            2 => [-1.0, 0.0, 0.0, -1.0, rw, rh],
            _ => [0.0, -1.0, 1.0, 0.0, 0.0, rh],
        };
        if let Ok(Object::Stream(s)) = doc.get_object_mut(id) {
            s.dict.set("Matrix", m.map(real).to_vec());
        }
    }
    id
}

/// Drops fields whose boxes are all gone. `gone` holds annotations of removed pages.
pub fn prune(doc: &mut Document, gone: &HashSet<ObjectId>) -> Result<(), Error> {
    let Some(mut form) = acroform(doc) else {
        return Ok(());
    };
    let mut seen = HashSet::new();
    let keep: Vec<Object> = refs(doc, form.get(b"Fields").ok())
        .into_iter()
        .filter(|r| alive(doc, *r, gone, &mut seen, 0))
        .map(Object::Reference)
        .collect();
    let empty = keep.is_empty();
    form.set("Fields", keep);
    let slot = doc.catalog()?.get(b"AcroForm").cloned();
    if empty {
        doc.catalog_mut()?.remove(b"AcroForm");
    } else if let Ok(Object::Reference(id)) = slot {
        doc.objects.insert(id, form.into());
    } else {
        doc.catalog_mut()?.set("AcroForm", form);
    }
    Ok(())
}
fn alive(
    doc: &mut Document,
    id: ObjectId,
    gone: &HashSet<ObjectId>,
    seen: &mut HashSet<ObjectId>,
    depth: usize,
) -> bool {
    if depth > 40 || !seen.insert(id) || gone.contains(&id) {
        return false;
    }
    let Ok(d) = doc.get_dictionary(id) else {
        return false;
    };
    if !d.has(b"Kids") {
        return true;
    }
    let kids: Vec<Object> = refs(doc, d.get(b"Kids").ok())
        .into_iter()
        .filter(|k| alive(doc, *k, gone, seen, depth + 1))
        .map(Object::Reference)
        .collect();
    let any = !kids.is_empty();
    if let Ok(d) = doc.get_dictionary_mut(id) {
        d.set("Kids", kids);
    }
    any
}
