//! Adds a signature field at the end of a PDF without touching a byte of what is there, so earlier signatures stay
//! valid. Only the PDF side is here: the caller signs the bytes with a certificate.
use crate::shapes::{cm, form, upright, Images};
use crate::text::{n, shape, wrap, Fonts, Needs};
use crate::{deref, forms, name_of, num, real, rgb_ops, text_string, Error, Host};
use lopdf::{
    dictionary, Dictionary, Document, LoadOptions, Object, ObjectId, StringFormat, Writer,
};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;

pub struct Place {
    /// page number from 0
    pub page: usize,
    pub rect: [f32; 4],
    /// quarter turns clockwise, so that the text stands upright on a turned page
    pub turn: u8,
}
pub struct Request<'a> {
    pub place: Option<Place>,
    /// an empty signature field of the document to fill instead of making a new one
    pub field: Option<String>,
    pub name: String,
    pub reason: String,
    pub location: String,
    /// PDF date of this computer's clock, and the same for people
    pub now: String,
    pub date: String,
    /// key of a picture to show beside the text
    pub image: Option<String>,
    pub host: &'a dyn Host,
    /// room for the signature in bytes
    pub room: usize,
}
/// A file with an empty space where the signature goes.
pub struct Prepared {
    pub bytes: Vec<u8>,
    /// first byte of `<`, and the byte after `>`
    gap: (usize, usize),
}
impl Prepared {
    /// Everything that is signed.
    pub fn parts(&self) -> [&[u8]; 2] {
        [&self.bytes[..self.gap.0], &self.bytes[self.gap.1..]]
    }
    pub fn finish(mut self, signature: &[u8]) -> Result<Vec<u8>, Error> {
        if signature.len() * 2 > self.gap.1 - self.gap.0 - 2 {
            return Err("The signature is larger than expected. Nothing was written.".into());
        }
        let hex: String = signature.iter().map(|b| format!("{b:02x}")).collect();
        let at = self.gap.0 + 1;
        self.bytes[at..at + hex.len()].copy_from_slice(hex.as_bytes());
        Ok(self.bytes)
    }
}

pub(crate) fn open(
    bytes: &[u8],
    password: Option<&str>,
) -> Result<(Document, Option<lopdf::EncryptionState>), Error> {
    let mut d = Document::load_mem_with_options(
        bytes,
        LoadOptions {
            password: password.map(String::from),
            ..Default::default()
        },
    )?;
    if d.is_encrypted() {
        d.decrypt(password.unwrap_or(""))?;
    }
    let lock = d.encryption_state.take();
    Ok((d, lock))
}
fn is_sig(d: &Document, f: &forms::Field) -> bool {
    f.attrs
        .get(b"FT")
        .is_ok_and(|t| name_of(deref(d, t)) == "Sig")
}
fn filled(d: &Document, f: &forms::Field) -> bool {
    f.attrs
        .get(b"V")
        .is_ok_and(|v| deref(d, v).as_dict().is_ok())
}

/// Names of signature fields that still wait for a signature.
pub fn empty_fields(bytes: &[u8], password: Option<&str>) -> Result<Vec<String>, Error> {
    aside(|| {
        let own = document_core::lock::separate(bytes);
        let (d, _) = open(own.as_deref().unwrap_or(bytes), password)?;
        Ok(forms::fields(&d)
            .into_iter()
            .filter(|f| is_sig(&d, f) && !filled(&d, f) && f.widgets.len() == 1)
            .map(|f| f.name)
            .collect())
    })
}
/// Hostile files nest deeply, so they are read on a thread with a large stack.
pub(crate) fn aside<T: Send>(f: impl FnOnce() -> Result<T, Error> + Send) -> Result<T, Error> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(s, f)
            .map_err(|e| Error::Other(e.to_string()))?
            .join()
            .unwrap_or_else(|_| Err("This PDF has a structure that could not be processed.".into()))
    })
}

pub fn prepare(bytes: Vec<u8>, password: Option<&str>, r: &Request) -> Result<Prepared, Error> {
    aside(move || run(bytes, password, r))
}

/// Where the last cross-reference section starts, and whether it is a table of the old kind.
fn last_section(b: &[u8]) -> Option<(usize, bool)> {
    let tail = b.len().saturating_sub(2048);
    let at = b[tail..].windows(9).rposition(|w| w == b"startxref")? + tail + 9;
    let digits: String = b[at..]
        .iter()
        .skip_while(|c| c.is_ascii_whitespace())
        .take_while(|c| c.is_ascii_digit())
        .map(|c| *c as char)
        .collect();
    let start: usize = digits.parse().ok()?;
    let there = b.get(start..)?;
    let there = &there[there.iter().position(|c| !c.is_ascii_whitespace())?..];
    if there.starts_with(b"xref") {
        return Some((start, true));
    }
    // "12 0 obj"
    let head = String::from_utf8_lossy(&there[..there.len().min(40)]).into_owned();
    let mut w = head.split_whitespace();
    let number = |s: Option<&str>| s.is_some_and(|s| s.bytes().all(|c| c.is_ascii_digit()));
    (number(w.next()) && number(w.next()) && w.next().is_some_and(|s| s.starts_with("obj")))
        .then_some((start, false))
}

fn run(mut bytes: Vec<u8>, password: Option<&str>, r: &Request) -> Result<Prepared, Error> {
    let odd = || Error::Unsuited;
    if let Some(b) = document_core::lock::separate(&bytes) {
        bytes = b;
    }
    let (prev, table) = last_section(&bytes).ok_or_else(odd)?;
    if !bytes.starts_with(b"%PDF-") {
        return Err(odd()); // positions in the file would be counted differently by other programs
    }
    let (mut d, lock) = open(&bytes, password)?;
    if d.xref_recovery.is_some() {
        return Err(odd());
    }
    // The author of a certified document can forbid every later change.
    if locked(&d) {
        return Err(
            "This document was certified so that nothing may be added, not even another signature."
                .into(),
        );
    }
    let old: BTreeSet<ObjectId> = d.objects.keys().copied().collect();
    let size = d
        .trailer
        .get(b"Size")
        .ok()
        .and_then(|s| s.as_i64().ok())
        .unwrap_or(0) as u32;
    d.max_id = d.max_id.max(size.saturating_sub(1));
    let mut touched: BTreeSet<ObjectId> = BTreeSet::new();
    let pages: Vec<ObjectId> = d.page_iter().collect();
    let all = forms::fields(&d);

    // ---- the signature and its field
    let marker = [1_111_111_111i64, 1_222_222_222, 1_333_333_333];
    let mut sig = dictionary! {
        "Type" => "Sig", "Filter" => "Adobe.PPKLite", "SubFilter" => "ETSI.CAdES.detached",
        "ByteRange" => vec![0.into(), marker[0].into(), marker[1].into(), marker[2].into()],
        "Contents" => Object::String(vec![0; r.room], StringFormat::Hexadecimal),
        "M" => Object::string_literal(r.now.as_str()), "Name" => text_string(&r.name),
    };
    for (k, v) in [("Reason", &r.reason), ("Location", &r.location)] {
        if !v.trim().is_empty() {
            sig.set(k, text_string(v.trim()));
        }
    }
    let sig = d.add_object(sig);
    let (mut fonts, mut images) = (Fonts::default(), Images::default());
    let mut look = |d: &mut Document, rect: [f32; 4], turn: u8| {
        appearance(d, rect, turn, r, &mut fonts, &mut images)
    };
    if let Some(name) = &r.field {
        let f = all
            .iter()
            .find(|f| f.name == *name && is_sig(&d, f) && !filled(&d, f))
            .ok_or("This signature field is missing or already signed.")?;
        let w = *f
            .widgets
            .first()
            .ok_or("This signature field has no place in the document.")?;
        let wd = d.get_dictionary(w)?.clone();
        let rect = crate::rect_of(&d, wd.get(b"Rect").ok()).unwrap_or([0.0; 4]);
        let turn = wd
            .get(b"MK")
            .ok()
            .and_then(|m| deref(&d, m).as_dict().ok())
            .and_then(|m| m.get(b"R").ok().and_then(num))
            .map_or(0, |v| (v as i32 / 90).rem_euclid(4) as u8);
        if rect[2] - rect[0] > 1.0 && rect[3] - rect[1] > 1.0 {
            let ap = look(&mut d, rect, turn)?;
            d.get_dictionary_mut(w)?
                .set("AP", dictionary! { "N" => ap });
        }
        d.get_dictionary_mut(f.id)?.set("V", sig);
        touched.extend([w, f.id]);
    } else {
        let (page, rect, turn) = match &r.place {
            Some(p) => (p.page, p.rect, p.turn),
            None => (0, [0.0; 4], 0),
        };
        let page = *pages.get(page).ok_or("That page is not in the document.")?;
        let taken: BTreeSet<&str> = all.iter().map(|f| f.name.as_str()).collect();
        let name = (1..)
            .map(|i| format!("Signature{i}"))
            .find(|n| !taken.contains(n.as_str()))
            .unwrap();
        let mut w = dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig", "T" => Object::string_literal(name), "V" => sig,
            "Rect" => rect.map(real).to_vec(), "P" => page, "F" => 132, // print, locked
        };
        if turn > 0 {
            w.set("MK", dictionary! { "R" => (turn as i64) * 90 });
        }
        let ap = if r.place.is_some() {
            look(&mut d, rect, turn)?
        } else {
            form(&mut d, [0.0; 4], String::new(), Dictionary::new())
        };
        w.set("AP", dictionary! { "N" => ap });
        let w = d.add_object(w);
        let mut list = crate::annots(&d, page);
        list.push(w.into());
        d.get_dictionary_mut(page)?.set("Annots", list);
        touched.insert(page);
        // The form, which may be missing, direct, or an object of its own
        let root = d.trailer.get(b"Root")?.as_reference()?;
        let mut f = forms::acroform(&d).unwrap_or_default();
        let mut fields = crate::array(&d, f.get(b"Fields").ok());
        fields.push(w.into());
        f.set("Fields", fields);
        f.set("SigFlags", 3);
        match d.catalog()?.get(b"AcroForm").and_then(Object::as_reference) {
            Ok(id) => {
                d.objects.insert(id, f.into());
                touched.insert(id);
            }
            Err(_) => {
                d.catalog_mut()?.set("AcroForm", f);
                touched.insert(root);
            }
        }
    }
    if r.field.is_some() {
        // A form with an empty signature field may not say yet that it holds signatures.
        let mut f = forms::acroform(&d).unwrap_or_default();
        if !f
            .get(b"SigFlags")
            .and_then(Object::as_i64)
            .is_ok_and(|v| v == 3)
        {
            f.set("SigFlags", 3);
            let root = d.trailer.get(b"Root")?.as_reference()?;
            match d.catalog()?.get(b"AcroForm").and_then(Object::as_reference) {
                Ok(id) => {
                    d.objects.insert(id, f.into());
                    touched.insert(id);
                }
                Err(_) => {
                    d.catalog_mut()?.set("AcroForm", f);
                    touched.insert(root);
                }
            }
        }
    }
    fonts.finish(&mut d).map_err(Error::Other)?;
    touched.extend(d.objects.keys().filter(|k| !old.contains(k)));

    // ---- the addition to the file
    let start = bytes.len();
    if !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    let mut at: BTreeMap<ObjectId, usize> = BTreeMap::new();
    let mut gap = None;
    let skip = lock.as_ref().and_then(|l| l.encrypt_object_id());
    for id in &touched {
        if Some(*id) == skip {
            continue;
        }
        let mut o = d.objects[id].clone();
        if let Some(s) = &lock {
            // The signature itself is the one string that is never encrypted.
            let own = (*id == sig)
                .then(|| o.as_dict_mut().ok()?.remove(b"Contents"))
                .flatten();
            lopdf::encryption::encrypt_object(s, *id, &mut o).map_err(lopdf::Error::from)?;
            if let (Some(c), Ok(d)) = (own, o.as_dict_mut()) {
                d.set("Contents", c);
            }
        }
        at.insert(*id, bytes.len());
        writeln!(bytes, "{} {} obj", id.0, id.1).map_err(io)?;
        let from = bytes.len();
        Writer::write_object(&mut bytes, &o).map_err(io)?;
        if *id == sig {
            let zeros = vec![b'0'; r.room * 2];
            let i =
                find(&bytes[from..], &zeros).ok_or("The signature could not be placed.")? + from;
            gap = Some((from, i - 1, i + zeros.len() + 1));
        }
        bytes.extend_from_slice(b"\nendobj\n");
    }
    let mut t = Dictionary::new();
    for k in [&b"Root"[..], b"Info"] {
        if let Ok(v) = d.trailer.get(k) {
            t.set(k, v.clone());
        }
    }
    if lock.is_some() {
        t.set("Encrypt", skip.ok_or_else(odd)?);
    }
    // Encryption depends on the first ID; the second one names this version.
    let first = crate::array(&d, d.trailer.get(b"ID").ok())
        .into_iter()
        .next();
    let mut h = [0u8; 16];
    for (i, b) in r
        .now
        .bytes()
        .chain((bytes.len() as u64).to_le_bytes())
        .enumerate()
    {
        h[i % 16] = h[i % 16].wrapping_mul(31).wrapping_add(b ^ i as u8);
    }
    let second = Object::String(h.to_vec(), StringFormat::Hexadecimal);
    t.set("ID", vec![first.unwrap_or_else(|| second.clone()), second]);
    t.set("Prev", prev as i64);
    let here = bytes.len();
    if table {
        t.set("Size", d.max_id as i64 + 1);
        bytes.extend_from_slice(b"xref\n");
        for run in runs(&at) {
            writeln!(bytes, "{} {}", run[0].0 .0, run.len()).map_err(io)?;
            for (id, pos) in run {
                writeln!(bytes, "{pos:010} {:05} n ", id.1).map_err(io)?;
            }
        }
        bytes.extend_from_slice(b"trailer\n");
        Writer::write_object(&mut bytes, &t.into()).map_err(io)?;
    } else {
        // Files with compressed tables are continued in the same way.
        let own = (d.max_id + 1, 0);
        at.insert(own, here);
        t.set("Type", "XRef");
        t.set("Size", own.0 as i64 + 1);
        t.set("W", vec![1.into(), 4.into(), 2.into()]);
        let (mut index, mut body) = (vec![], vec![]);
        for run in runs(&at) {
            index.extend([Object::from(run[0].0 .0 as i64), (run.len() as i64).into()]);
            for (id, pos) in run {
                body.push(1u8);
                body.extend(
                    u32::try_from(pos)
                        .map_err(|_| Error::from("This file is too large to sign."))?
                        .to_be_bytes(),
                );
                body.extend(id.1.to_be_bytes());
            }
        }
        t.set("Index", index);
        writeln!(bytes, "{} 0 obj", own.0).map_err(io)?;
        Writer::write_object(&mut bytes, &lopdf::Stream::new(t, body).into()).map_err(io)?;
        bytes.extend_from_slice(b"\nendobj");
    }
    write!(bytes, "\nstartxref\n{here}\n%%EOF\n").map_err(io)?;

    let (from, a, b) = gap.ok_or("The signature could not be placed.")?;
    for (m, v) in marker.iter().zip([a, b, bytes.len() - b]) {
        // Searched only inside the new object, never in what the document contains.
        let i = find(&bytes[from..], m.to_string().as_bytes())
            .ok_or("The signature could not be placed.")?
            + from;
        bytes[i..i + 10].copy_from_slice(format!("{v:<10}").as_bytes());
    }
    debug_assert!(a > start && bytes[a] == b'<' && bytes[b - 1] == b'>');
    Ok(Prepared { bytes, gap: (a, b) })
}
fn io(e: impl std::fmt::Display) -> Error {
    Error::Other(e.to_string())
}
fn find(b: &[u8], what: &[u8]) -> Option<usize> {
    b.windows(what.len()).position(|w| w == what)
}
/// Objects with neighbouring numbers.
fn runs(at: &BTreeMap<ObjectId, usize>) -> Vec<Vec<(ObjectId, usize)>> {
    let mut v: Vec<Vec<(ObjectId, usize)>> = vec![];
    for (id, pos) in at {
        match v.last_mut() {
            Some(r) if r[r.len() - 1].0 .0 + 1 == id.0 => r.push((*id, *pos)),
            _ => v.push(vec![(*id, *pos)]),
        }
    }
    v
}
/// A certification that allows no changes at all.
fn locked(d: &Document) -> bool {
    fn dict_of<'a>(d: &'a Document, o: Option<&'a Object>) -> Option<&'a Dictionary> {
        deref(d, o?).as_dict().ok()
    }
    let Some(sig) = dict_of(d, d.catalog().ok().and_then(|c| c.get(b"Perms").ok()))
        .and_then(|p| dict_of(d, p.get(b"DocMDP").ok()))
    else {
        return false;
    };
    crate::array(d, sig.get(b"Reference").ok()).iter().any(|r| {
        dict_of(d, Some(r))
            .and_then(|r| dict_of(d, r.get(b"TransformParams").ok()))
            .and_then(|p| p.get(b"P").ok())
            .and_then(|p| deref(d, p).as_i64().ok())
            == Some(1)
    })
}

/// The visible part: a picture on the left if there is one, and who signed when and why.
fn appearance(
    d: &mut Document,
    rect: [f32; 4],
    turn: u8,
    r: &Request,
    fonts: &mut Fonts,
    images: &mut Images,
) -> Result<ObjectId, Error> {
    let zero = [0.0, 0.0, rect[2] - rect[0], rect[3] - rect[1]];
    let (m, w, h) = upright(zero, turn);
    let mut c = cm(m)
        + "0.6 w 0.45 0.5 0.58 RG "
        + &format!("0.3 0.3 {} {} re S\n", n(w - 0.6), n(h - 0.6));
    let (mut left, mut needs, mut x) = (0.0, Needs::default(), Dictionary::new());
    if let Some(key) = &r.image {
        let id = images.get(d, r.host, key)?;
        let side = |k: &[u8]| {
            d.get_object(id)
                .ok()
                .and_then(|o| o.as_stream().ok())
                .and_then(|s| s.dict.get(k).ok().and_then(num))
                .unwrap_or(1.0)
                .max(1.0)
        };
        let (iw, ih) = (side(b"Width"), side(b"Height"));
        let room = (w * 0.42 - 6.0, h - 6.0);
        let k = (room.0 / iw).min(room.1 / ih).max(0.0);
        let (pw, ph) = (iw * k, ih * k);
        x.set("Im", id);
        c += &format!(
            "q {} 0 0 {} {} {} cm /Im Do Q\n",
            n(pw),
            n(-ph),
            n(3.0 + (room.0 - pw) / 2.0),
            n((h + ph) / 2.0)
        );
        left = w * 0.42;
    }
    let mut lines = vec![
        (format!("Signed by {}", r.name), true),
        (r.date.clone(), false),
    ];
    for (k, v) in [("Reason", &r.reason), ("Place", &r.location)] {
        if !v.trim().is_empty() {
            lines.push((format!("{k}: {}", v.trim()), false));
        }
    }
    let room = (w - left - 8.0).max(4.0);
    let mut size: f32 = 10.0;
    let broken = loop {
        let v: Vec<(String, bool)> = lines
            .iter()
            .flat_map(|(t, b)| wrap(t, room / size, *b).into_iter().map(|l| (l, *b)))
            .collect();
        if v.len() as f32 * size * 1.2 <= h - 6.0 || size <= 3.0 {
            break v;
        }
        size -= 0.5;
    };
    c += &rgb_ops("#14233c", false);
    let top = (h - broken.len() as f32 * size * 1.2) / 2.0;
    for (i, (l, bold)) in broken.iter().enumerate() {
        fonts.draw(
            d,
            &mut needs,
            &mut c,
            &shape(l.trim_end(), *bold),
            left + 4.0,
            top + size * (0.95 + i as f32 * 1.2),
            size,
            true,
        );
    }
    let mut res = dictionary! { "Font" => needs.dict() };
    if !x.is_empty() {
        res.set("XObject", x);
    }
    Ok(form(d, zero, c, res))
}
