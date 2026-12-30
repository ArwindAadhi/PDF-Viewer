//! Finds an installed font for letters that the document's own font does not contain.
use super::font::{Font, Program, Traits};
use crate::text::{add, can_subset, loaded, Loaded};
use fontdb::{Database, Source, ID};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use ttf_parser::{Face, Permissions};

/// Fonts installed on this computer. Reading their names takes a moment, so it happens once.
pub fn installed() -> &'static Database {
    static D: OnceLock<Database> = OnceLock::new();
    D.get_or_init(|| {
        let mut d = Database::new();
        d.load_system_fonts();
        #[cfg(target_os = "android")]
        d.load_fonts_dir("/system/fonts");
        d
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub font: usize,
    pub scale: f32,
    pub name: String,
    /// not the same font, only one that looks alike
    pub closest: bool,
}

/// Letters and digits only, and without the additions that some makers put into names.
fn plain(s: &str) -> String {
    let s: String = s
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let s = s.strip_suffix("mt").unwrap_or(&s);
    s.replace("newromanps", "newroman")
        .replace("couriernewps", "couriernew")
        .replace("regular", "")
        .replace("oblique", "italic")
}
fn family(s: &str) -> String {
    let mut s = plain(s);
    for w in [
        "extrabold",
        "semibold",
        "demibold",
        "semilight",
        "bold",
        "italic",
        "light",
        "medium",
        "black",
        "heavy",
        "book",
        "roman",
    ] {
        if s != w {
            s = s.replace(w, "");
        }
    }
    // "roman" above also belongs to the best known of all names.
    if s == "timesnew" || s == "times" {
        "timesnewroman".into()
    } else {
        s
    }
}

/// Fonts may forbid being placed in documents that are edited.
fn allowed(f: &Face) -> bool {
    matches!(
        f.permissions(),
        None | Some(Permissions::Installable | Permissions::Editable)
    ) && f.is_subsetting_allowed()
}
fn covers(f: &Face, chars: &[char]) -> bool {
    chars.iter().all(|c| {
        f.glyph_index(*c)
            .is_some_and(|g| g.0 != 0 && f.glyph_bounding_box(g).is_some())
    })
}
fn load(id: ID) -> Option<usize> {
    let d = installed();
    let (source, index) = d.face_source(id)?;
    let key = match &source {
        Source::File(p) | Source::SharedFile(p, _) => format!("{}|{index}", p.display()),
        Source::Binary(_) => return None,
    };
    add(&key, || {
        d.with_face_data(id, |b, i| Loaded::new(b.to_vec(), i))?
    })
}

/// Fonts with the same letter widths as those that every PDF reader has to provide.
pub fn metric_twin(name: &str, bold: bool, italic: bool) -> Option<&'static Face<'static>> {
    let n = plain(name);
    let twin = [
        ("helvetica", "arial"),
        ("arial", "arial"),
        ("times", "timesnewroman"),
        ("courier", "couriernew"),
    ]
    .iter()
    .find(|k| n.starts_with(k.0))?
    .1;
    let d = installed();
    let f = d.faces().find(|f| {
        f.families.iter().any(|x| plain(&x.0) == twin)
            && (f.weight.0 >= 600) == bold
            && (f.style != fontdb::Style::Normal) == italic
    })?;
    Some(&loaded(load(f.id)?)?.face)
}

fn same(t: &Traits, chars: &[char]) -> Option<ID> {
    let d = installed();
    let ok = |id: ID| {
        d.with_face_data(id, |b, i| {
            Face::parse(b, i).is_ok_and(|f| allowed(&f) && covers(&f, chars) && !f.is_variable())
        })
        .unwrap_or(false)
    };
    let name = plain(&t.name);
    if name.is_empty() {
        return None;
    }
    if let Some(f) = d
        .faces()
        .find(|f| plain(&f.post_script_name) == name && ok(f.id))
    {
        return Some(f.id);
    }
    let fam = family(&t.name);
    let mut v: Vec<_> = d
        .faces()
        .filter(|f| {
            f.families.iter().any(|x| plain(&x.0) == fam)
                && (f.style != fontdb::Style::Normal) == t.italic
                && f.weight.0.abs_diff(t.weight) <= 150
        })
        .collect();
    v.sort_by_key(|f| {
        (
            f.weight.0.abs_diff(t.weight),
            f.stretch != fontdb::Stretch::Normal,
        )
    });
    v.into_iter().map(|f| f.id).find(|id| ok(*id))
}

/// Smaller is more alike. Also returns the size that makes small letters equally tall.
fn compare(f: &Face, want: &Traits, x: Option<f32>, sample: &[(char, f32)]) -> Option<(f32, f32)> {
    let em = f.units_per_em() as f32;
    let own = f
        .glyph_index('x')
        .and_then(|g| f.glyph_bounding_box(g))
        .map(|b| b.y_max as f32 / em);
    // Fonts with small capitals instead of small letters.
    if let (Some(x), Some(d)) = (
        own,
        f.glyph_index('d').and_then(|g| f.glyph_bounding_box(g)),
    ) {
        if (d.y_max as f32 / em) < x * 1.12 {
            return None;
        }
    }
    let scale = match (x, own) {
        (Some(a), Some(b)) if b > 0.1 => (a / b).clamp(0.8, 1.25),
        _ => 1.0,
    };
    let mut score = 0.0;
    let known: Vec<(f32, f32)> = sample
        .iter()
        .filter_map(|(c, w)| {
            let g = f.glyph_index(*c).filter(|g| g.0 != 0)?;
            Some((*w, f.glyph_hor_advance(g)? as f32 / em * scale))
        })
        .collect();
    if !known.is_empty() {
        let total: f32 = known.iter().map(|k| k.0).sum();
        score += 4.0 * known.iter().map(|k| (k.0 - k.1).abs()).sum::<f32>() / total;
    }
    // The maker's own description of the design.
    let panose = f
        .raw_face()
        .table(ttf_parser::Tag::from_bytes(b"OS/2"))
        .and_then(|t| t.get(32..42));
    match panose {
        Some([2, 2..=10, ..]) => score += if want.serif { 0.0 } else { 1.0 },
        Some([2, 11..=15, ..]) => score += if want.serif { 1.0 } else { 0.0 },
        Some([3..=5, ..]) => score += 1.5,
        _ => score += 0.4,
    }
    if f.is_monospaced() != want.fixed {
        score += 1.5;
    }
    if (f.is_italic() || f.is_oblique()) != want.italic {
        score += 1.0;
    }
    score += f.weight().to_number().abs_diff(want.weight) as f32 / 400.0;
    if f.width() != ttf_parser::Width::Normal {
        score += 0.2;
    }
    Some((score, scale))
}

/// A font for these characters, in the order: the document's own font file, the same font installed on this computer,
/// the installed font that looks most alike.
pub fn find(font: &Font, text: &str, complex: bool) -> Option<Found> {
    let mut chars: Vec<char> = text
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '\u{200b}'..='\u{200f}'))
        .collect();
    chars.sort();
    chars.dedup();
    let mut hash = std::hash::DefaultHasher::new();
    if let Program::Sfnt(b) = &font.program {
        b.hash(&mut hash);
    }
    let own = hash.finish();
    type Seen = HashMap<(String, u64, Vec<char>), Option<Found>>;
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let key = (format!("{:?}", font.traits), own, chars.clone());
    let known = SEEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_default()
        .get(&key)
        .cloned();
    if let Some(f) = known {
        return f;
    }
    let r = search(font, own, &chars, complex);
    let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_default();
    if m.len() > 5000 {
        m.clear();
    }
    m.insert(key, r.clone());
    r
}
fn search(font: &Font, own: u64, chars: &[char], complex: bool) -> Option<Found> {
    let t = &font.traits;
    // Joining letters needs the rules that come with the font; parts of fonts often lack them.
    let rules = |f: &Face| {
        !complex
            || f.raw_face()
                .table(ttf_parser::Tag::from_bytes(b"GSUB"))
                .is_some()
    };
    let cut = |f: &Face, b: &[u8], i: u32| {
        chars
            .first()
            .and_then(|c| f.glyph_index(*c))
            .is_none_or(|g| can_subset(b, i, g.0))
    };
    if let Program::Sfnt(b) = &font.program {
        let ok = Face::parse(b, 0)
            .is_ok_and(|f| allowed(&f) && covers(&f, chars) && rules(&f) && cut(&f, b, 0));
        if ok {
            if let Some(i) = add(&format!("document|{own:x}"), || Loaded::new(b.to_vec(), 0)) {
                return Some(Found {
                    font: i,
                    scale: 1.0,
                    name: t.name.clone(),
                    closest: false,
                });
            }
        }
    }
    let d = installed();
    let named = |id: ID| {
        d.face(id).map_or(String::new(), |f| {
            let mut n = f.families.first().map_or(String::new(), |x| x.0.clone());
            if f.weight.0 >= 600 {
                n += " Bold";
            }
            if f.style != fontdb::Style::Normal {
                n += " Italic";
            }
            n
        })
    };
    let fine = |id: ID| {
        d.with_face_data(id, |b, i| {
            Face::parse(b, i).is_ok_and(|f| rules(&f) && cut(&f, b, i))
        })
        .unwrap_or(false)
    };
    if let Some(id) = same(t, chars).filter(|id| fine(*id)) {
        return Some(Found {
            font: load(id)?,
            scale: 1.0,
            name: named(id),
            closest: false,
        });
    }
    let (x, sample) = (font.x_height(), font.sample());
    let mut best: Vec<(f32, f32, ID)> = d
        .faces()
        .filter_map(|i| {
            d.with_face_data(i.id, |b, n| {
                let f = Face::parse(b, n).ok()?;
                if !allowed(&f) || f.is_variable() || !covers(&f, chars) {
                    return None;
                }
                compare(&f, t, x, &sample).map(|s| (s.0, s.1, i.id))
            })
            .flatten()
        })
        .collect();
    best.sort_by(|a, b| a.0.total_cmp(&b.0));
    best.into_iter().take(12).find(|b| fine(b.2)).and_then(|b| {
        Some(Found {
            font: load(b.2)?,
            scale: b.1,
            name: named(b.2),
            closest: true,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_the_same_font_meet() {
        for (a, b) in [
            ("TimesNewRoman,Bold", "TimesNewRomanPS-BoldMT"),
            ("Calibri,BoldItalic", "Calibri-BoldItalic"),
            ("Arial", "ArialMT"),
            ("CourierNew", "CourierNewPSMT"),
        ] {
            assert_eq!(plain(a), plain(b));
        }
        assert_eq!(family("TimesNewRomanPS-BoldMT"), "timesnewroman");
        assert_eq!(family("Georgia-BoldItalic"), "georgia");
    }
}
