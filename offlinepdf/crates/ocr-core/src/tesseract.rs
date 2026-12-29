//! Tesseract as a separate program that sees one picture in an empty folder.
use crate::{Engine, Error, Language, Result, Word};
use image::GrayImage;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const NAMES: [(&str, &str); 40] = [
    ("ara", "Arabic"),
    ("ben", "Bengali"),
    ("bul", "Bulgarian"),
    ("ces", "Czech"),
    ("chi_sim", "Chinese (simplified)"),
    ("chi_tra", "Chinese (traditional)"),
    ("dan", "Danish"),
    ("deu", "German"),
    ("ell", "Greek"),
    ("eng", "English"),
    ("est", "Estonian"),
    ("fas", "Persian"),
    ("fin", "Finnish"),
    ("fra", "French"),
    ("guj", "Gujarati"),
    ("heb", "Hebrew"),
    ("hin", "Hindi"),
    ("hrv", "Croatian"),
    ("hun", "Hungarian"),
    ("ind", "Indonesian"),
    ("ita", "Italian"),
    ("jpn", "Japanese"),
    ("kan", "Kannada"),
    ("kor", "Korean"),
    ("mal", "Malayalam"),
    ("mar", "Marathi"),
    ("nld", "Dutch"),
    ("nor", "Norwegian"),
    ("pan", "Punjabi"),
    ("pol", "Polish"),
    ("por", "Portuguese"),
    ("ron", "Romanian"),
    ("rus", "Russian"),
    ("spa", "Spanish"),
    ("swe", "Swedish"),
    ("tam", "Tamil"),
    ("tel", "Telugu"),
    ("tur", "Turkish"),
    ("ukr", "Ukrainian"),
    ("urd", "Urdu"),
];
pub fn languages(exe: &Path) -> Vec<Language> {
    let dir = exe.with_file_name("tessdata");
    let mut v: Vec<Language> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let n = f
                .file_name()
                .to_string_lossy()
                .strip_suffix(".traineddata")?
                .to_string();
            // These two help with layout and are not languages.
            if n == "osd" || n == "equ" {
                return None;
            }
            Some(Language {
                name: NAMES
                    .iter()
                    .find(|x| x.0 == n)
                    .map_or(n.clone(), |x| x.1.into()),
                id: format!("tesseract:{n}"),
                engine: Engine::Tesseract,
                bytes: f.metadata().ok().map(|m| m.len()),
            })
        })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

pub fn recognize(
    im: &GrayImage,
    lang: &str,
    exe: &Path,
    tmp: &Path,
    stop: &AtomicBool,
) -> Result<Vec<Word>> {
    if lang.is_empty()
        || !lang
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+".contains(&b))
    {
        return Err("Unknown language.".into());
    }
    let io = |e: std::io::Error| Error::Other(format!("Tesseract could not be started: {e}"));
    let (input, out) = (tmp.join("ocr.png"), tmp.join("ocr"));
    // Tesseract loses most of a tilted page, so it is straightened first.
    let tilt = crate::tilt(im);
    let straight = (tilt.abs() > 0.3).then(|| crate::rotated(im, -tilt));
    let page = straight.as_ref().unwrap_or(im);
    page.save(&input).map_err(|e| Error::Other(e.to_string()))?;
    let mut c = Command::new(exe);
    c.arg(&input)
        .arg(&out)
        .arg("--tessdata-dir")
        .arg(exe.with_file_name("tessdata"));
    c.args([
        "-l",
        lang,
        "--psm",
        "3",
        "--dpi",
        "300",
        "-c",
        "tessedit_create_tsv=1",
    ]);
    c.current_dir(tmp)
        .env("OMP_THREAD_LIMIT", "2")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    let mut child = c.spawn().map_err(io)?;
    let start = Instant::now();
    let ok = loop {
        if let Some(s) = child.try_wait().map_err(io)? {
            break s.success();
        }
        let late = start.elapsed() > Duration::from_secs(180);
        if late || stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if late {
                "Tesseract did not finish this page within three minutes.".into()
            } else {
                Error::Cancelled
            });
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    if !ok {
        return Err("Tesseract could not read this page.".into());
    }
    let t = std::fs::read_to_string(out.with_extension("tsv"))
        .map_err(|e| Error::Other(e.to_string()))?;
    let mut v = parse(&t);
    if straight.is_some() {
        v.iter_mut()
            .for_each(|w| w.tilt(tilt, im.width() as f32, im.height() as f32));
    }
    Ok(v)
}
fn parse(t: &str) -> Vec<Word> {
    let (mut v, mut lines): (Vec<Word>, Vec<(String, f32, f32)>) = (vec![], vec![]);
    for l in t.lines().skip(1) {
        let f: Vec<&str> = l.splitn(12, '\t').collect();
        let [level, _, block, par, line, _, x, y, w, h, conf, text] = f[..] else {
            continue;
        };
        let n = |s: &str| s.parse::<f32>().unwrap_or(0.0);
        if level == "4" {
            lines.push((format!("{block}.{par}.{line}"), n(y), n(h)));
        }
        if level != "5" || text.trim().is_empty() {
            continue;
        }
        // Words without high or low letters have flat boxes; the line's height gives an even text size.
        let (y, h) = lines
            .last()
            .filter(|l| l.2 < n(h) * 2.2)
            .map_or((n(y), n(h)), |l| (l.1, l.2));
        v.push(Word {
            // It puts an invisible joiner after some Indian letters, which would spoil searching.
            text: text.trim().trim_end_matches('\u{200c}').into(),
            at: [n(x), y + h / 2.0],
            w: n(w),
            h,
            angle: 0.0,
            line: lines.len() as u32,
            sure: Some(n(conf) / 100.0),
        });
    }
    v
}
