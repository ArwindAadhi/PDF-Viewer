//! Turns annotations into standard PDF annotations with an appearance.
use crate::text::{n, shape, Fonts, Needs};
use crate::{real, rgb, rgb_ops, text_string, Error, Host};
use document_core::edit::{Annot, AnnotKind};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::collections::HashMap;
use std::fmt::Write;

pub const LINE: f32 = 1.2;
/// Private key that lets this app edit its own annotations again.
pub const OWN_KEY: &str = "OfflinePDF";

/// Moves from "upright as placed" coordinates (origin top-left, y down) to the page.
pub fn upright(rect: [f32; 4], turn: u8) -> ([f32; 6], f32, f32) {
    let [l, b, r, t] = rect;
    let (w, h) = (r - l, t - b);
    match turn & 3 {
        0 => ([1.0, 0.0, 0.0, -1.0, l, t], w, h),
        1 => ([0.0, 1.0, 1.0, 0.0, l, b], h, w),
        2 => ([-1.0, 0.0, 0.0, 1.0, r, b], w, h),
        _ => ([0.0, -1.0, -1.0, 0.0, r, t], h, w),
    }
}
pub fn cm(m: [f32; 6]) -> String {
    format!("{} cm\n", m.map(n).join(" "))
}
fn poly(out: &mut String, s: &[f32]) {
    if s.len() < 2 {
        return;
    }
    let _ = write!(out, "{} {} m ", n(s[0]), n(s[1]));
    if s.len() < 4 {
        let _ = write!(out, "{} {} l ", n(s[0] + 0.01), n(s[1]));
    }
    for p in s[2..].as_chunks::<2>().0 {
        let _ = write!(out, "{} {} l ", n(p[0]), n(p[1]));
    }
    out.push_str("S\n");
}

#[derive(Default)]
pub struct Images(HashMap<String, ObjectId>);
impl Images {
    pub fn get(
        &mut self,
        doc: &mut Document,
        host: &dyn Host,
        key: &str,
    ) -> Result<ObjectId, Error> {
        if let Some(id) = self.0.get(key) {
            return Ok(*id);
        }
        let img = image::load_from_memory(&host.image(key).map_err(Error::Other)?)
            .map_err(|e| Error::Other(format!("A picture could not be read: {e}")))?
            .to_rgba8();
        let (w, h) = (img.width() as i64, img.height() as i64);
        let (mut rgb, mut alpha) = (
            Vec::with_capacity(img.len()),
            Vec::with_capacity(img.len() / 4),
        );
        for p in img.pixels() {
            rgb.extend_from_slice(&p.0[..3]);
            alpha.push(p.0[3]);
        }
        let mut d = dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w, "Height" => h, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 };
        if alpha.iter().any(|a| *a < 255) {
            let mut m = Stream::new(
                dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w, "Height" => h, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8 },
                alpha,
            );
            let _ = m.compress();
            d.set("SMask", doc.add_object(m));
        }
        let mut s = Stream::new(d, rgb);
        let _ = s.compress();
        let id = doc.add_object(s);
        self.0.insert(key.into(), id);
        Ok(id)
    }
}

pub struct Kit<'a> {
    pub fonts: &'a mut Fonts,
    pub images: &'a mut Images,
    pub host: &'a dyn Host,
    /// PDF date for new and changed annotations
    pub now: &'a str,
}

pub fn build(
    doc: &mut Document,
    page: ObjectId,
    a: &Annot,
    kit: &mut Kit,
) -> Result<ObjectId, Error> {
    use AnnotKind::*;
    let [l, b, r, t] = a.rect;
    let (w, h, hw) = (r - l, t - b, a.width / 2.0);
    let mut c = String::from("/G0 gs\n");
    let (mut needs, mut xobjects) = (Needs::default(), Dictionary::new());
    let col = rgb(&a.color);
    let stroke = format!("{}{} w 1 J 1 j\n", rgb_ops(&a.color, true), n(a.width));
    let mut d = dictionary! {
        "Type" => "Annot", "NM" => Object::string_literal(a.id.as_str()), "P" => page, "F" => 4,
        "M" => Object::string_literal(kit.now), "Rect" => a.rect.map(real).to_vec(),
        "C" => col.map(real).to_vec(), "CA" => real(a.opacity),
    };
    if !a.text.is_empty() {
        d.set("Contents", text_string(&a.text));
    }
    let mut multiply = false;
    let ends = |s: &[f32]| [s[0], s[1], s[s.len() - 2], s[s.len() - 1]];
    match a.kind {
        Highlight | Underline | Strikeout => {
            d.set(
                "Subtype",
                match a.kind {
                    Highlight => "Highlight",
                    Underline => "Underline",
                    _ => "StrikeOut",
                },
            );
            d.set(
                "QuadPoints",
                a.quads
                    .iter()
                    .flat_map(|q| [q[0], q[3], q[2], q[3], q[0], q[1], q[2], q[1]])
                    .map(real)
                    .collect::<Vec<_>>(),
            );
            if a.kind == Highlight {
                multiply = true;
                c += &rgb_ops(&a.color, false);
                for q in &a.quads {
                    let _ = writeln!(
                        c,
                        "{} {} {} {} re f",
                        n(q[0]),
                        n(q[1]),
                        n(q[2] - q[0]),
                        n(q[3] - q[1])
                    );
                }
            } else {
                c += &stroke;
                let k = if a.kind == Strikeout { 0.45 } else { 0.08 };
                for q in &a.quads {
                    let [l, b, r, t] = *q;
                    let s = match a.turn & 3 {
                        1 => {
                            let x = r - (r - l) * k;
                            [x, b, x, t]
                        }
                        2 => {
                            let y = t - (t - b) * k;
                            [l, y, r, y]
                        }
                        3 => {
                            let x = l + (r - l) * k;
                            [x, b, x, t]
                        }
                        _ => {
                            let y = b + (t - b) * k;
                            [l, y, r, y]
                        }
                    };
                    poly(&mut c, &s);
                }
            }
        }
        Ink | Marker => {
            d.set("Subtype", "Ink");
            d.set(
                "InkList",
                a.strokes
                    .iter()
                    .map(|s| Object::Array(s.iter().map(|v| real(*v)).collect()))
                    .collect::<Vec<_>>(),
            );
            multiply = a.kind == Marker;
            c += &stroke;
            a.strokes.iter().for_each(|s| poly(&mut c, s));
        }
        Line | Arrow => {
            let s = a
                .strokes
                .first()
                .filter(|s| s.len() >= 4)
                .ok_or("A line has no points.")?;
            let e = ends(s);
            d.set("Subtype", "Line");
            d.set("L", e.map(real).to_vec());
            c += &stroke;
            poly(&mut c, s);
            if a.kind == Arrow {
                d.set("LE", vec!["None".into(), "OpenArrow".into()]);
                let (ang, len) = ((e[3] - e[1]).atan2(e[2] - e[0]), 6.0 + a.width * 3.0);
                let p = |k: f32| [e[2] - len * (ang + k).cos(), e[3] - len * (ang + k).sin()];
                let (p, q) = (p(0.45), p(-0.45));
                poly(&mut c, &[p[0], p[1], e[2], e[3], q[0], q[1]]);
            }
        }
        Rect | Ellipse => {
            d.set("Subtype", if a.kind == Rect { "Square" } else { "Circle" });
            c += &stroke;
            if let Some(f) = &a.fill {
                d.set("IC", rgb(f).map(real).to_vec());
                c += &rgb_ops(f, false);
            }
            let op = if a.fill.is_some() { "B" } else { "S" };
            if a.kind == Rect {
                let _ = writeln!(
                    c,
                    "{} {} {} {} re {op}",
                    n(l + hw),
                    n(b + hw),
                    n((w - a.width).max(0.0)),
                    n((h - a.width).max(0.0))
                );
            } else {
                let (x, y, rx, ry) = (
                    (l + r) / 2.0,
                    (b + t) / 2.0,
                    (w / 2.0 - hw).max(0.0),
                    (h / 2.0 - hw).max(0.0),
                );
                const K: f32 = 0.552_285;
                let _ = write!(c, "{} {} m ", n(x + rx), n(y));
                for (p, q, e) in [
                    ([1.0, K], [K, 1.0], [0.0, 1.0]),
                    ([-K, 1.0], [-1.0, K], [-1.0, 0.0]),
                    ([-1.0, -K], [-K, -1.0], [0.0, -1.0]),
                    ([K, -1.0], [1.0, -K], [1.0, 0.0]),
                ] {
                    let _ = write!(
                        c,
                        "{} {} {} {} {} {} c ",
                        n(x + rx * p[0]),
                        n(y + ry * p[1]),
                        n(x + rx * q[0]),
                        n(y + ry * q[1]),
                        n(x + rx * e[0]),
                        n(y + ry * e[1])
                    );
                }
                let _ = writeln!(c, "h {op}");
            }
        }
        Note => {
            d.set("Subtype", "Text");
            d.set("Name", "Note");
            d.set("F", 28); // print, and keep its size and direction
            let _ = writeln!(
                c,
                "{}0.353 0.29 0.071 RG 0.7 w {} {} {} {} re B 1 w",
                rgb_ops(&a.color, false),
                n(l),
                n(b),
                n(w),
                n(h)
            );
            for (y, k) in [(6.0, 1.0), (10.0, 1.0), (14.0, 0.6)] {
                let _ = writeln!(
                    c,
                    "{} {} m {} {} l S",
                    n(l + 4.0),
                    n(t - y),
                    n(l + 4.0 + (w - 8.0) * k),
                    n(t - y)
                );
            }
        }
        Text => {
            d.set("Subtype", "FreeText");
            d.set(
                "DA",
                Object::string_literal(format!(
                    "{}/Helv {} Tf",
                    rgb_ops(&a.color, false).replace('\n', " "),
                    n(a.size)
                )),
            );
            d.set("Rotate", (a.turn as i64 & 3) * 90);
            d.set("BS", dictionary! { "W" => 0 });
            d.remove(b"C");
            let (m, bw, bh) = upright(a.rect, a.turn);
            c += &cm(m);
            if let Some(f) = &a.fill {
                d.set("C", rgb(f).map(real).to_vec());
                let _ = writeln!(c, "{}0 0 {} {} re f", rgb_ops(f, false), n(bw), n(bh));
            }
            c += &rgb_ops(&a.color, false);
            for (i, s) in a.text.split('\n').enumerate() {
                kit.fonts.draw(
                    doc,
                    &mut needs,
                    &mut c,
                    &shape(s, false),
                    1.0,
                    a.size * (0.95 + i as f32 * LINE),
                    a.size,
                    true,
                );
            }
        }
        Image => {
            d.set("Subtype", "Stamp");
            d.remove(b"C");
            let id = kit
                .images
                .get(doc, kit.host, a.image.as_deref().unwrap_or_default())?;
            xobjects.set("Im", id);
            let (m, bw, bh) = upright(a.rect, a.turn);
            // Images fill the unit square with y up.
            let _ = writeln!(c, "{}{} 0 0 {} 0 {} cm /Im Do", cm(m), n(bw), n(-bh), n(bh));
        }
    }
    if a.kind != Text && a.kind != Image && a.kind != Highlight {
        d.set("BS", dictionary! { "W" => real(a.width) });
    }
    let own = serde_json::to_string(a).map_err(|e| Error::Other(e.to_string()))?;
    d.set(OWN_KEY, text_string(&own));
    let mut gs = dictionary! { "ca" => real(a.opacity), "CA" => real(a.opacity) };
    if multiply {
        gs.set("BM", "Multiply");
    }
    let mut res = dictionary! { "ExtGState" => dictionary! { "G0" => gs }, "Font" => needs.dict() };
    if !xobjects.is_empty() {
        res.set("XObject", xobjects);
    }
    d.set("AP", dictionary! { "N" => form(doc, a.rect, c, res) });
    Ok(doc.add_object(d))
}

pub fn form(
    doc: &mut Document,
    bbox: [f32; 4],
    content: String,
    resources: Dictionary,
) -> ObjectId {
    let mut s = Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox.map(real).to_vec(), "Resources" => resources },
        content.into_bytes(),
    );
    let _ = s.compress();
    doc.add_object(s)
}
