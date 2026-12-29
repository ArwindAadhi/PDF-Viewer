//! Text recognition with what is on this computer: the recogniser built into Windows, or Tesseract if it is there.
use image::{imageops, GrayImage};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
mod tesseract;
#[cfg(windows)]
mod winocr;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Other(String),
    #[error("Stopped.")]
    Cancelled,
}
pub type Result<T> = std::result::Result<T, Error>;
impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Error::Other(s.into())
    }
}

/// One word. `at` is the middle of its left edge and `w`, `h` its size, all in pixels of the picture that was given;
/// `angle` is the direction of the text in degrees, clockwise.
#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub at: [f32; 2],
    pub w: f32,
    pub h: f32,
    pub angle: f32,
    /// words with the same number form a line
    pub line: u32,
    /// 0 to 1, if the engine tells
    pub sure: Option<f32>,
}

impl Word {
    /// From a page that was straightened around its middle back to the tilted one.
    pub(crate) fn tilt(&mut self, angle: f32, w: f32, h: f32) {
        let (sin, cos) = angle.to_radians().sin_cos();
        let (dx, dy) = (self.at[0] - w / 2.0, self.at[1] - h / 2.0);
        self.at = [w / 2.0 + dx * cos - dy * sin, h / 2.0 + dx * sin + dy * cos];
        self.angle = angle;
    }
}
/// Turns a picture clockwise around its middle; the size stays, new corners are white.
pub fn rotated(im: &GrayImage, angle: f32) -> GrayImage {
    let (sin, cos) = (-angle).to_radians().sin_cos();
    let (w, h) = (im.width() as f32 / 2.0, im.height() as f32 / 2.0);
    GrayImage::from_fn(im.width(), im.height(), |x, y| {
        let (dx, dy) = (x as f32 - w, y as f32 - h);
        let (u, v) = (w + dx * cos - dy * sin, h + dx * sin + dy * cos);
        let (x0, y0) = (u.floor(), v.floor());
        if x0 < 0.0 || y0 < 0.0 || x0 + 1.0 >= im.width() as f32 || y0 + 1.0 >= im.height() as f32 {
            return image::Luma([255]);
        }
        let p = |a: f32, b: f32| im.get_pixel((x0 + a) as u32, (y0 + b) as u32)[0] as f32;
        let (fx, fy) = (u - x0, v - y0);
        let top = p(0.0, 0.0) * (1.0 - fx) + p(1.0, 0.0) * fx;
        let low = p(0.0, 1.0) * (1.0 - fx) + p(1.0, 1.0) * fx;
        image::Luma([(top * (1.0 - fy) + low * fy) as u8])
    })
}
/// How far lines of text lean, clockwise in degrees, up to 7 either way: at the right angle dark dots gather in rows.
pub fn tilt(im: &GrayImage) -> f32 {
    let k = (900.0 / im.width().max(im.height()) as f32).min(1.0);
    let s = imageops::resize(
        im,
        ((im.width() as f32 * k) as u32).max(1),
        ((im.height() as f32 * k) as u32).max(1),
        imageops::FilterType::Triangle,
    );
    let mean = s.pixels().map(|p| p[0] as u64).sum::<u64>() / s.pixels().len().max(1) as u64;
    let dark: Vec<(f32, f32)> = s
        .enumerate_pixels()
        .filter(|p| (p.2[0] as u64) < mean * 3 / 4)
        .map(|p| (p.0 as f32, p.1 as f32))
        .collect();
    if dark.len() < 200 || dark.len() > s.pixels().len() / 2 {
        return 0.0;
    }
    let size = (s.width() + s.height()) as usize * 2;
    let sharp = |a: f32| {
        let (sin, cos) = a.to_radians().sin_cos();
        let mut rows = vec![0f32; size];
        dark.iter().for_each(|(x, y)| {
            rows[((y * cos - x * sin) as i64 + size as i64 / 3).clamp(0, size as i64 - 1)
                as usize] += 1.0
        });
        rows.iter().map(|r| r * r).sum::<f32>()
    };
    let best = |v: Vec<f32>| {
        v.into_iter()
            .map(|a| (a, sharp(a)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
            .0
    };
    let rough = best((-14..=14).map(|i| i as f32 * 0.5).collect());
    best((-4..=4).map(|i| rough + i as f32 * 0.1).collect())
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Windows,
    Tesseract,
}
#[derive(Clone, Debug, Serialize)]
pub struct Language {
    /// what `recognize` expects, such as "windows:en-US" or "tesseract:tam"
    pub id: String,
    pub engine: Engine,
    pub name: String,
    /// size of the language data; Windows does not tell
    pub bytes: Option<u64>,
}

/// Languages that can be used right now. Nothing is downloaded.
pub fn languages(tesseract: Option<&Path>) -> Vec<Language> {
    #[cfg(windows)]
    let mut v = winocr::languages();
    #[cfg(not(windows))]
    let mut v = vec![];
    if let Some(t) = tesseract {
        v.extend(tesseract::languages(t));
    }
    v
}
/// Looks in the given folder first, then where Tesseract is normally installed.
pub fn find_tesseract(own: Option<&Path>) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = own.map(Path::to_path_buf).into_iter().collect();
    if let Some(p) = std::env::var_os("ProgramFiles") {
        v.push(Path::new(&p).join("Tesseract-OCR"));
    }
    if cfg!(target_os = "macos") {
        v.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    let program = if cfg!(windows) {
        "tesseract.exe"
    } else {
        "tesseract"
    };
    v.into_iter().map(|d| d.join(program)).find(|p| p.is_file())
}

/// Several languages of one engine can be joined with "+": "tesseract:eng+tam". Windows takes one at a time.
pub struct Request<'a> {
    pub language: &'a str,
    pub tesseract: Option<&'a Path>,
    /// an empty folder for this job
    pub temp: &'a Path,
    /// try the other three directions if the page seems to lie on its side or upside down
    pub turn: bool,
    pub stop: &'a AtomicBool,
}

fn run(im: &GrayImage, r: &Request) -> Result<Vec<Word>> {
    if r.stop.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    match r.language.split_once(':') {
        #[cfg(windows)]
        Some(("windows", l)) => winocr::recognize(im, l),
        Some(("tesseract", l)) => tesseract::recognize(
            im,
            l,
            r.tesseract
                .ok_or("Tesseract was not found on this computer.")?,
            r.temp,
            r.stop,
        ),
        _ => Err("Choose a language for the text recognition.".into()),
    }
}

/// Letters that look like real text, and all letters that could tell. Text read in the wrong direction falls apart into
/// odd signs, capitals inside words and boxes that are higher than wide. Words of one or two letters tell nothing.
pub fn score(v: &[Word]) -> (f32, f32) {
    v.iter().fold((0.0, 0.0), |(sum, all), w| {
        let c: Vec<char> = w.text.chars().collect();
        let n = c.len() as f32;
        // Chinese, Japanese and Korean come one sign at a time.
        if c.iter().any(|c| *c >= '\u{2e80}') {
            return (sum + n, all + n);
        }
        if n < 3.0 {
            return (sum, all);
        }
        let good = c.iter().filter(|c| c.is_alphanumeric()).count() as f32;
        let mixed = c
            .windows(2)
            .filter(|p| {
                p[0].is_lowercase() && p[1].is_uppercase()
                    || p[0].is_alphabetic() && p[1].is_numeric()
            })
            .count() as f32;
        if good < n * 0.6 || w.h > w.w {
            return (sum, all + n);
        }
        let s = (good - 3.0 * mixed).max(0.0) * w.sure.unwrap_or(1.0);
        (sum + s, all + n)
    })
}

pub fn recognize(im: &GrayImage, r: &Request) -> Result<Vec<Word>> {
    let first = run(im, r)?;
    if !r.turn {
        return Ok(first);
    }
    let (s, total) = score(&first);
    // Mostly sensible words: the page stands upright.
    if s > total * 0.88 && total > 20.0 {
        return Ok(first);
    }
    let mut best = (s, 0, first);
    for turn in 1..4u8 {
        let t = match turn {
            1 => imageops::rotate90(im),
            2 => imageops::rotate180(im),
            _ => imageops::rotate270(im),
        };
        let v = run(&t, r)?;
        let s = score(&v).0;
        // The direction as scanned wins unless another one is clearly better.
        if s > best.0 * 1.25 + 4.0 {
            best = (s, turn, v);
        }
    }
    let (w, h) = (im.width() as f32, im.height() as f32);
    let (_, turn, mut v) = best;
    for x in &mut v {
        let [a, b] = x.at;
        // Back into the picture as it was given.
        x.at = match turn {
            0 => [a, b],
            1 => [b, h - a],
            2 => [w - a, h - b],
            _ => [w - b, a],
        };
        x.angle -= 90.0 * turn as f32;
    }
    Ok(v)
}
