//! Pictures as PDF pages.
use crate::{bad, images, stopped, Result, Settings};
use image::DynamicImage;
use lopdf::{dictionary, Document, Object, Stream};
use std::io::Write;
use std::sync::atomic::AtomicBool;

fn deflate(b: &[u8]) -> Result<Vec<u8>> {
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    z.write_all(b)
        .and_then(|_| z.finish())
        .map_err(|e| bad("The PDF could not be written")(&e))
}
/// One page per picture; named groups also get an entry in the contents.
pub fn pictures(
    groups: Vec<(Vec<DynamicImage>, Option<String>)>,
    s: &Settings,
    stop: &AtomicBool,
) -> Result<Vec<u8>> {
    let mut d = Document::with_version("1.5");
    let pages = d.new_object_id();
    let (mut kids, mut marks): (Vec<Object>, Vec<(String, Object)>) = (vec![], vec![]);
    for (v, name) in groups {
        for (i, im) in v.into_iter().enumerate() {
            stopped(stop)?;
            let im = images::fit(im, s);
            let (w, h) = (im.width(), im.height());
            let x = |cs: &str, filter: &str| dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64, "ColorSpace" => Object::Name(cs.into()), "BitsPerComponent" => 8, "Filter" => Object::Name(filter.into()) };
            let has_alpha = im.color().has_alpha() && im.to_rgba8().pixels().any(|p| p[3] < 255);
            let flat = if has_alpha {
                DynamicImage::from(im.to_rgb8())
            } else {
                images::opaque(&im)
            };
            let cs = if flat.color().channel_count() == 1 {
                "DeviceGray"
            } else {
                "DeviceRGB"
            };
            // Drawings with few colors stay sharp and small without loss; photos are far smaller as JPEG.
            let lossless = deflate(flat.as_bytes())?;
            let photo = if s.quality < 100 {
                Some(images::encode(&flat, "jpg", s)?)
            } else {
                None
            };
            let mut img = match photo {
                Some(j) if j.len() * 3 < lossless.len() * 2 => Stream::new(x(cs, "DCTDecode"), j),
                _ => Stream::new(x(cs, "FlateDecode"), lossless),
            };
            if has_alpha {
                let a: Vec<u8> = im.to_rgba8().pixels().map(|p| p[3]).collect();
                let m = d.add_object(
                    Stream::new(x("DeviceGray", "FlateDecode"), deflate(&a)?)
                        .with_compression(false),
                );
                img.dict.set("SMask", m);
            }
            let img = d.add_object(img.with_compression(false));
            let k = 72.0 / s.dpi.clamp(18, 1200) as f64;
            let (mut iw, mut ih) = (w as f64 * k, h as f64 * k);
            let (pw, ph) = match s.paper.as_str() {
                "a4" | "letter" => {
                    let (a, b) = if s.paper == "a4" {
                        (595.28, 841.89)
                    } else {
                        (612.0, 792.0)
                    };
                    // The sheet turns with the picture.
                    let (a, b) = if w > h { (b, a) } else { (a, b) };
                    let m = (s.margin.clamp(0.0, 60.0) as f64 / 25.4 * 72.0).min(a / 3.0);
                    let f = ((a - 2.0 * m) / iw).min((b - 2.0 * m) / ih);
                    (iw, ih) = (iw * f, ih * f);
                    (a, b)
                }
                _ => {
                    // PDF pages may be at most 14400 units long.
                    let f = (14_400.0 / iw.max(ih)).min(1.0);
                    (iw, ih) = (iw * f, ih * f);
                    (iw, ih)
                }
            };
            let ops = format!(
                "q {iw:.3} 0 0 {ih:.3} {:.3} {:.3} cm /Im Do Q",
                (pw - iw) / 2.0,
                (ph - ih) / 2.0
            );
            let c = d.add_object(Stream::new(dictionary! {}, ops.into_bytes()));
            let p = d.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), Object::Real(pw), Object::Real(ph)], "Contents" => c, "Resources" => dictionary! { "XObject" => dictionary! { "Im" => img } } });
            if let (0, Some(n)) = (i, &name) {
                marks.push((n.clone(), p.into()));
            }
            kids.push(p.into());
        }
    }
    if kids.is_empty() {
        return Err("There are no pictures to convert.".into());
    }
    let count = kids.len() as i64;
    d.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }.into(),
    );
    let mut cat = dictionary! { "Type" => "Catalog", "Pages" => pages };
    if marks.len() > 1 {
        let root = d.new_object_id();
        let ids: Vec<_> = marks.iter().map(|_| d.new_object_id()).collect();
        for (i, (t, p)) in marks.into_iter().enumerate() {
            let title: Vec<u8> = [0xFE, 0xFF]
                .into_iter()
                .chain(t.encode_utf16().flat_map(u16::to_be_bytes))
                .collect();
            let mut o = dictionary! { "Title" => Object::String(title, lopdf::StringFormat::Hexadecimal), "Parent" => root, "Dest" => vec![p, "Fit".into()] };
            if i > 0 {
                o.set("Prev", ids[i - 1]);
            }
            if let Some(n) = ids.get(i + 1) {
                o.set("Next", *n);
            }
            d.objects.insert(ids[i], o.into());
        }
        d.objects.insert(root, dictionary! { "Type" => "Outlines", "First" => ids[0], "Last" => ids[ids.len() - 1], "Count" => ids.len() as i64 }.into());
        cat.set("Outlines", root);
    }
    let cat = d.add_object(cat);
    d.trailer.set("Root", cat);
    let mut out = vec![];
    d.save_to(&mut out)
        .map_err(|e| bad("The PDF could not be written")(&e))?;
    Ok(out)
}
