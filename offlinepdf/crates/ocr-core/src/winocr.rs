use crate::{Engine, Error, Language, Result, Word};
use image::{imageops, GrayImage};
use windows::core::HSTRING;
use windows::Globalization::Language as WinLanguage;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

pub fn languages() -> Vec<Language> {
    let Ok(l) = OcrEngine::AvailableRecognizerLanguages() else {
        return vec![];
    };
    l.into_iter()
        .filter_map(|l| {
            Some(Language {
                id: format!("windows:{}", l.LanguageTag().ok()?),
                engine: Engine::Windows,
                name: l.DisplayName().ok()?.to_string(),
                bytes: None,
            })
        })
        .collect()
}
pub fn recognize(im: &GrayImage, language: &str) -> Result<Vec<Word>> {
    let e = |e: windows::core::Error| {
        Error::Other(format!(
            "Windows could not read the picture: {}",
            e.message()
        ))
    };
    let lang = WinLanguage::CreateLanguage(&HSTRING::from(language)).map_err(e)?;
    let engine = OcrEngine::TryCreateFromLanguage(&lang).map_err(|_| {
        Error::Other(format!(
            "The Windows text recognition for {language} is not installed."
        ))
    })?;
    let max = OcrEngine::MaxImageDimension().map_err(e)?;
    let k = (max as f32 / im.width().max(im.height()) as f32).min(1.0);
    let small = (k < 1.0).then(|| {
        imageops::resize(
            im,
            (im.width() as f32 * k) as u32,
            (im.height() as f32 * k) as u32,
            imageops::FilterType::Triangle,
        )
    });
    let im = small.as_ref().unwrap_or(im);
    let w = DataWriter::new().map_err(e)?;
    w.WriteBytes(im.as_raw()).map_err(e)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &w.DetachBuffer().map_err(e)?,
        BitmapPixelFormat::Gray8,
        im.width() as i32,
        im.height() as i32,
    )
    .map_err(e)?;
    let r = engine
        .RecognizeAsync(&bitmap)
        .map_err(e)?
        .join()
        .map_err(e)?;
    // Boxes are given as if the page had been straightened around its middle.
    let angle = r.TextAngle().and_then(|a| a.Value()).unwrap_or(0.0) as f32;
    let (cx, cy) = (im.width() as f32, im.height() as f32);
    let mut out = vec![];
    for (n, line) in r.Lines().map_err(e)?.into_iter().enumerate() {
        for word in line.Words().map_err(e)? {
            let b = word.BoundingRect().map_err(e)?;
            let mut w = Word {
                text: word.Text().map_err(e)?.to_string(),
                at: [b.X, b.Y + b.Height / 2.0],
                w: b.Width / k,
                h: b.Height / k,
                angle: 0.0,
                line: n as u32,
                sure: None,
            };
            w.tilt(angle, cx, cy);
            w.at = w.at.map(|v| v / k);
            out.push(w);
        }
    }
    Ok(out)
}
