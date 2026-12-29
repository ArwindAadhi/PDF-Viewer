//! Makes a file smaller: large pictures get the resolution they are shown at, equal data is stored once.
use crate::{deref, map_refs, name_of};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug)]
pub struct Shrink {
    /// highest resolution of pictures; None leaves pictures alone
    pub dpi: Option<f32>,
    /// JPEG quality from 1 to 100
    pub quality: u8,
}

/// Largest size at which each picture is painted, in points.
struct Placed {
    size: HashMap<ObjectId, [f32; 2]>,
    forms: HashSet<ObjectId>,
    /// drawing steps that may still be read
    left: usize,
}
type Matrix = [f32; 6];
fn mul(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}
fn matrix(v: &[Object]) -> Option<Matrix> {
    let v: Vec<f32> = v.iter().filter_map(|x| x.as_float().ok()).collect();
    v.try_into().ok()
}
impl Placed {
    /// None if something could not be read, so the sizes would be too small.
    fn read(
        &mut self,
        doc: &Document,
        content: &[u8],
        res: &Dictionary,
        mut m: Matrix,
        depth: usize,
    ) -> Option<()> {
        let objects = res
            .get(b"XObject")
            .ok()
            .and_then(|x| deref(doc, x).as_dict().ok());
        let Some(objects) = objects.filter(|x| !x.is_empty()) else {
            return Some(());
        };
        let mut stack = vec![];
        for op in Content::decode(content).ok()?.operations {
            self.left = self.left.checked_sub(1)?;
            match op.operator.as_str() {
                "q" => stack.push(m),
                "Q" => m = stack.pop().unwrap_or(m),
                "cm" => m = mul(matrix(&op.operands)?, m),
                "Do" => {
                    let Some(id) = op
                        .operands
                        .first()
                        .and_then(|n| n.as_name().ok())
                        .and_then(|n| objects.get(n).ok())
                        .and_then(|o| o.as_reference().ok())
                    else {
                        continue;
                    };
                    let Ok(s) = doc.get_object(id).and_then(Object::as_stream) else {
                        continue;
                    };
                    match s
                        .dict
                        .get(b"Subtype")
                        .map(name_of)
                        .unwrap_or_default()
                        .as_str()
                    {
                        "Image" => {
                            let e = self.size.entry(id).or_default();
                            *e = [e[0].max(m[0].hypot(m[1])), e[1].max(m[2].hypot(m[3]))];
                        }
                        "Form" => {
                            if depth > 8 {
                                return None;
                            }
                            self.forms.insert(id);
                            let own = s
                                .dict
                                .get(b"Matrix")
                                .ok()
                                .and_then(|x| deref(doc, x).as_array().ok())
                                .and_then(|x| matrix(x));
                            let inner = s
                                .dict
                                .get(b"Resources")
                                .ok()
                                .and_then(|r| deref(doc, r).as_dict().ok())
                                .unwrap_or(res);
                            let c = s
                                .decompressed_content()
                                .unwrap_or_else(|_| s.content.clone());
                            self.read(doc, &c, inner, own.map_or(m, |o| mul(o, m)), depth + 1)?;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Some(())
    }
}
fn placed(doc: &Document) -> Option<HashMap<ObjectId, [f32; 2]>> {
    let mut p = Placed {
        size: HashMap::new(),
        forms: HashSet::new(),
        left: 20_000_000,
    };
    for page in doc.page_iter() {
        let d = crate::inherited(doc, page);
        let Some(res) = d
            .get(b"Resources")
            .ok()
            .and_then(|r| deref(doc, r).as_dict().ok())
        else {
            continue;
        };
        let u = d
            .get(b"UserUnit")
            .ok()
            .and_then(|u| u.as_float().ok())
            .unwrap_or(1.0);
        p.read(
            doc,
            &doc.get_page_content(page),
            res,
            [u, 0.0, 0.0, u, 0.0, 0.0],
            0,
        )?;
    }
    // Pictures that are also used elsewhere, such as in stamps and patterns, may be needed larger there.
    for (id, o) in &doc.objects {
        if let Object::Stream(s) = o {
            if p.forms.contains(id) {
                continue;
            }
            let x = s
                .dict
                .get(b"Resources")
                .ok()
                .and_then(|r| deref(doc, r).as_dict().ok())
                .and_then(|r| r.get(b"XObject").ok())
                .and_then(|x| deref(doc, x).as_dict().ok());
            for (_, o) in x.into_iter().flat_map(|x| x.iter()) {
                if let Ok(id) = o.as_reference() {
                    p.size.remove(&id);
                }
            }
        }
    }
    Some(p.size)
}

/// A smaller version of one picture, or None if it is better left alone.
fn smaller(doc: &Document, s: &Stream, at: [f32; 2], dpi: f32, quality: u8) -> Option<Stream> {
    let d = &s.dict;
    let num = |k: &[u8]| {
        d.get(k)
            .ok()
            .and_then(|v| deref(doc, v).as_i64().ok())
            .and_then(|v| u32::try_from(v).ok())
    };
    let (w, h) = (num(b"Width")?, num(b"Height")?);
    if w < 32
        || h < 32
        || w as u64 * h as u64 > 200_000_000
        || num(b"BitsPerComponent") != Some(8)
        || d.has(b"ImageMask")
        || d.has(b"Decode")
    {
        return None;
    }
    // A color that counts as transparent would not survive.
    if d.get(b"Mask")
        .is_ok_and(|m| deref(doc, m).as_array().is_ok())
    {
        return None;
    }
    let space = deref(doc, d.get(b"ColorSpace").ok()?);
    let parts = match space {
        Object::Name(n) if n == b"DeviceRGB" => 3,
        Object::Name(n) if n == b"DeviceGray" => 1,
        Object::Array(a) if name_of(deref(doc, a.first()?)) == "ICCBased" => deref(doc, a.get(1)?)
            .as_stream()
            .ok()?
            .dict
            .get(b"N")
            .ok()?
            .as_i64()
            .ok()?,
        _ => return None,
    };
    let filter = match deref(doc, d.get(b"Filter").unwrap_or(&Object::Null)) {
        Object::Name(n) => String::from_utf8_lossy(n).into_owned(),
        Object::Array(a) if a.len() == 1 => name_of(deref(doc, &a[0])),
        Object::Null => String::new(),
        _ => return None,
    };
    use image::{DynamicImage, GrayImage, RgbImage};
    let jpeg = filter == "DCTDecode";
    let img: DynamicImage = if jpeg {
        image::load_from_memory_with_format(&s.content, image::ImageFormat::Jpeg).ok()?
    } else if matches!(filter.as_str(), "" | "FlateDecode" | "LZWDecode") {
        let mut raw = if filter.is_empty() {
            s.content.clone()
        } else {
            s.decompressed_content().ok()?
        };
        let n = (w as usize)
            .checked_mul(h as usize)?
            .checked_mul(parts as usize)?;
        if raw.len() < n {
            return None;
        }
        raw.truncate(n);
        if parts == 3 {
            RgbImage::from_raw(w, h, raw)?.into()
        } else {
            GrayImage::from_raw(w, h, raw)?.into()
        }
    } else {
        return None;
    };
    let right = matches!(
        (&img, parts),
        (DynamicImage::ImageLuma8(_), 1) | (DynamicImage::ImageRgb8(_), 3)
    );
    if !right || (img.width(), img.height()) != (w, h) {
        return None;
    }
    let want = |px: u32, pt: f32| {
        if pt > 0.0 {
            (pt / 72.0 * dpi).ceil().clamp(8.0, px as f32) as u32
        } else {
            px
        }
    };
    let (nw, nh) = (want(w, at[0]), want(h, at[1]));
    // A few percent are not worth another round of loss.
    let img = if nw as f32 * 1.2 < w as f32 || nh as f32 * 1.2 < h as f32 {
        img.resize_exact(nw, nh, image::imageops::FilterType::CatmullRom)
    } else {
        img
    };
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(20, 95))
        .encode_image(&img)
        .ok()?;
    if out.len() as f32 > s.content.len() as f32 * if jpeg { 0.85 } else { 0.6 } {
        return None;
    }
    let mut d = d.clone();
    d.remove(b"DecodeParms");
    d.set("Width", img.width() as i64);
    d.set("Height", img.height() as i64);
    d.set("Filter", "DCTDecode");
    Some(Stream::new(d, out).with_compression(false))
}

pub(crate) fn shrink(doc: &mut Document, o: Shrink) {
    if let Some((dpi, sizes)) = o.dpi.and_then(|d| Some((d, placed(doc)?))) {
        let jobs: Vec<_> = sizes.into_iter().collect();
        let (next, done) = (AtomicUsize::new(0), Mutex::new(vec![]));
        let n = std::thread::available_parallelism()
            .map_or(2, |n| n.get() / 2)
            .clamp(1, 4);
        std::thread::scope(|t| {
            for _ in 0..n {
                t.spawn(|| {
                    while let Some((id, at)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let r = doc
                            .get_object(*id)
                            .and_then(Object::as_stream)
                            .ok()
                            .and_then(|s| smaller(doc, s, *at, dpi, o.quality));
                        if let Some(s) = r {
                            done.lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push((*id, s));
                        }
                    }
                });
            }
        });
        for (id, s) in done.into_inner().unwrap_or_else(|e| e.into_inner()) {
            doc.objects.insert(id, s.into());
        }
    }
    for x in doc.objects.values_mut() {
        if let Object::Stream(s) = x {
            if !s.dict.has(b"Filter") && s.content.len() > 200 {
                let _ = s.compress();
            }
        }
    }
    once(doc);
    doc.prune_objects();
}

/// Streams with the same content and details are stored once. Repeated, because equal pictures may differ only in
/// pointing to equal color profiles.
fn once(doc: &mut Document) {
    for _ in 0..3 {
        let mut seen: HashMap<(usize, u64), Vec<ObjectId>> = HashMap::new();
        let mut to: HashMap<ObjectId, ObjectId> = HashMap::new();
        for (id, x) in &doc.objects {
            let Object::Stream(s) = x else { continue };
            let mut h = std::hash::DefaultHasher::new();
            std::hash::Hasher::write(&mut h, &s.content);
            let same = seen
                .entry((s.content.len(), std::hash::Hasher::finish(&h)))
                .or_default();
            match same.iter().find(|k| matches!(&doc.objects[*k], Object::Stream(t) if t.content == s.content && t.dict == s.dict)) {
                Some(k) => drop(to.insert(*id, *k)),
                None => same.push(*id),
            }
        }
        if to.is_empty() {
            return;
        }
        let mut f = |id: &mut ObjectId| {
            if let Some(k) = to.get(id) {
                *id = *k;
            }
        };
        doc.objects.values_mut().for_each(|o| map_refs(o, &mut f));
        doc.trailer
            .iter_mut()
            .for_each(|(_, o)| map_refs(o, &mut f));
        to.keys().for_each(|k| drop(doc.objects.remove(k)));
    }
}
