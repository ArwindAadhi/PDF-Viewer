//! Adds recognised text to scanned pages. Every conversion of a scan goes through such a searchable PDF.
use crate::{pdf_text, stopped, Error, Host, Job, Result};
use document_core::edit::Session;
use document_editor::{LayerWord, Options, Protection, SourceFile};
use pdf_engine::{prio, Engine, RenderSpec};
use std::collections::BTreeMap;

struct Repair<'a>(&'a Engine, u64);
impl document_editor::Host for Repair<'_> {
    fn repaired(&self, _: usize) -> std::result::Result<Vec<u8>, String> {
        self.0.normalized(self.1, true).map_err(|e| e.to_string())
    }
    fn image(&self, _: &str) -> std::result::Result<Vec<u8>, String> {
        Err("There are no pictures to place.".into())
    }
}
/// A page with fewer letters than this counts as a scan; scanners like to add a stamp or a number.
const FEW: usize = 12;

/// `keep` keeps the password protection of the original.
pub fn searchable(
    job: &Job,
    host: &dyn Host,
    src: Vec<u8>,
    password: Option<&str>,
    keep: bool,
) -> Result<Vec<u8>> {
    let e = host.engine()?;
    let (id, count) = e.open_bytes(src.clone(), password)?;
    let r = (|| {
        let i = e.info(id)?;
        if i.encrypted && i.permissions & 24 != 24 {
            return Err(
                "The owner of this PDF does not allow copying or changing its content.".into(),
            );
        }
        let pages = if job.settings.pages.trim().is_empty() {
            (0..count).collect()
        } else {
            document_core::ranges::parse(&job.settings.pages, count)?
        };
        let mut layer = BTreeMap::new();
        let mut had_text = 0;
        for (n, &p) in pages.iter().enumerate() {
            stopped(job.stop)?;
            host.progress(n, pages.len());
            let text = e.text(id, p, prio::BACKGROUND)?;
            let letters = text.chars.iter().filter(|c| c.is_alphanumeric()).count();
            if letters >= FEW && !job.settings.ocr_all {
                had_text += 1;
                continue;
            }
            let geom = e.geometry(id, p, prio::BACKGROUND)?;
            let taken: Vec<[f32; 4]> = text
                .boxes
                .iter()
                .map(|b| pdf_text::on_page(&geom, *b))
                .collect();
            let words = page(&e, id, p, job, host)?;
            let words: Vec<LayerWord> = words
                .into_iter()
                .filter(|w| {
                    let (s, c) = w.angle.to_radians().sin_cos();
                    let mid = [w.at[0] + c * w.w / 2.0, w.at[1] + s * w.w / 2.0];
                    !taken.iter().any(|b| {
                        mid[0] >= b[0] - 1.0
                            && mid[0] <= b[2] + 1.0
                            && mid[1] >= b[1] - 1.0
                            && mid[1] <= b[3] + 1.0
                    })
                })
                .collect();
            if !words.is_empty() {
                layer.insert(p as usize, words);
            }
        }
        host.progress(pages.len(), pages.len());
        if layer.is_empty() {
            if had_text > 0 && job.to != "pdf" {
                return Ok(src.clone());
            }
            return Err(if had_text > 0 {
                "These pages already contain text, so there was nothing to recognize.".into()
            } else {
                Error::Other(
                    "No text was found on these pages. Check that the right language is chosen."
                        .into(),
                )
            });
        }
        let o = Options {
            layer,
            protection: if keep {
                Protection::Keep
            } else {
                Protection::Remove
            },
            drop_signatures: true,
            now: host.now(),
            ..Default::default()
        };
        let file = SourceFile {
            bytes: src.clone(),
            password: password.map(String::from),
            count,
        };
        let b =
            document_editor::build(vec![file], Session::new(count).state(), &o, &Repair(&e, id))
                .map_err(|e| Error::Other(e.to_string()))?;
        // Opened again before anybody gets it.
        let (new, n) = e.open_bytes(b.clone(), password.filter(|_| keep))?;
        e.close(new);
        if n != count {
            return Err("The searchable PDF failed its check, so nothing was written.".into());
        }
        Ok(b)
    })();
    e.close(id);
    r
}

fn page(e: &Engine, id: u64, p: u32, job: &Job, host: &dyn Host) -> Result<Vec<LayerWord>> {
    let z = e.sizes(id, p, p + 1, prio::BACKGROUND)?[0];
    // 300 dpi suits both engines; large posters get less, so that memory stays bounded.
    let k = (300.0f32 / 72.0)
        .min((36e6 / (z[0] * z[1])).sqrt())
        .min(9_900.0 / z[0].max(z[1]));
    let (w, h) = (((z[0] * k) as u32).max(40), ((z[1] * k) as u32).max(40));
    let b = e.render(
        id,
        RenderSpec::new(p, w, h),
        prio::BACKGROUND,
        Default::default(),
    )?;
    let rgb = image::RgbImage::from_raw(w, h, b.to_rgb()).ok_or("The page could not be drawn.")?;
    let gray = image::imageops::grayscale(&rgb);
    drop(rgb);
    let tesseract = host.tesseract();
    let r = ocr_core::Request {
        language: &job.settings.language,
        tesseract: tesseract.as_deref(),
        temp: &host.temp(),
        turn: true,
        stop: job.stop,
    };
    let v = ocr_core::recognize(&gray, &r).map_err(|e| match e {
        ocr_core::Error::Cancelled => Error::Cancelled,
        ocr_core::Error::Other(s) => Error::Other(s),
    })?;
    Ok(v.into_iter()
        .map(|w| LayerWord {
            text: w.text,
            at: w.at.map(|v| v / k),
            w: w.w / k,
            h: w.h / k,
            angle: w.angle,
        })
        .collect())
}
