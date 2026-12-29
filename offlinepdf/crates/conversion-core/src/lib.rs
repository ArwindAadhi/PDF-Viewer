//! Turns one document format into another. Works on bytes and paths only; the app supplies the PDF engine, the
//! browser engine for printing web pages, and the place where results go.
mod docx;
mod epub;
pub mod images;
pub mod linear;
mod markup;
mod ocr;
pub mod office;
mod pdf_out;
mod pdf_text;
mod sheet;
mod svg;
pub mod tool;
mod xml;

use document_core::kind::Kind;
use pdf_engine::{prio, DocId, Engine, RenderSpec};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Other(String),
    #[error("Stopped.")]
    Cancelled,
    #[error("This PDF needs a password.")]
    Password,
}
pub type Result<T> = std::result::Result<T, Error>;
impl From<String> for Error {
    fn from(s: String) -> Self {
        Error::Other(s)
    }
}
impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Error::Other(s.into())
    }
}
impl From<pdf_engine::PdfError> for Error {
    fn from(e: pdf_engine::PdfError) -> Self {
        match e {
            pdf_engine::PdfError::PasswordRequired => Error::Password,
            pdf_engine::PdfError::Cancelled => Error::Cancelled,
            e => Error::Other(e.to_string()),
        }
    }
}
pub(crate) fn bad(what: &str) -> impl Fn(&dyn std::fmt::Display) -> Error + '_ {
    move |e| Error::Other(format!("{what}: {e}"))
}

/// The engine that does the work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// this crate
    Native,
    /// this crate, then the browser engine lays out the pages
    Browser,
    /// LibreOffice, if it is there
    Office,
    /// text recognition
    Ocr,
}
#[derive(Clone, Debug, Serialize)]
pub struct Target {
    pub ext: &'static str,
    pub how: How,
    /// what the user should know before choosing it; empty if nothing is lost
    pub note: &'static str,
}

const SIMPLE: &str = "Text, headings, lists, tables and pictures are kept. Page layout is simplified, because LibreOffice is not installed.";
const VALUES: &str = "Cell values are kept. Colors, formulas and charts are not.";
const GRID: &str = "Every sheet becomes a plain table. Colors and charts are not kept, because LibreOffice is not installed.";
const CSVNOTE: &str = "One file per sheet, values only.";
const WORDS: &str = "Text only.";

/// What a format can become with the engines at hand. An empty list means there is no way to convert it.
pub fn targets(kind: Kind, office: bool) -> Vec<Target> {
    use How::*;
    let t = |ext, how, note| Target { ext, how, note };
    let lay = |ext, fallback: Option<&'static str>| match (office, fallback) {
        (true, _) => Some(t(ext, Office, "")),
        (_, Some(note)) => Some(t(ext, Browser, note)),
        _ => None,
    };
    let v: Vec<Option<Target>> = match kind {
        Kind::Pdf => vec![
            Some(t("jpg", Native, "")),
            Some(t("png", Native, "")),
            Some(t("webp", Native, "")),
            Some(t("tiff", Native, "")),
            Some(t("pdf", Ocr, "Searchable PDF: recognized text is laid invisibly over scanned pages. Digital signatures are not kept.")),
            Some(t("txt", Native, WORDS)),
            Some(t("html", Native, "")),
            Some(t("docx", Native, "Editable text with headings. Pictures, columns and exact positions are not kept.")),
            Some(t("xlsx", Native, "For tables whose columns line up. Check the result: columns can be split or joined wrongly.")),
        ],
        Kind::Docx => vec![lay("pdf", Some(SIMPLE)), Some(t("html", Native, "Page layout, headers and footers are not kept.")), Some(t("txt", Native, WORDS))],
        Kind::Doc | Kind::Rtf | Kind::Odt => vec![lay("pdf", None), lay("docx", None), lay("txt", None)],
        Kind::Xlsx => vec![lay("pdf", Some(GRID)), Some(t("csv", Native, CSVNOTE)), Some(t("html", Native, VALUES))],
        Kind::Xls | Kind::Ods => vec![
            lay("pdf", Some(GRID)),
            Some(if office { t("xlsx", Office, "") } else { t("xlsx", Native, VALUES) }),
            Some(t("csv", Native, CSVNOTE)),
        ],
        Kind::Pptx | Kind::Odp => vec![lay("pdf", None), lay("png", None), lay("jpg", None)],
        Kind::Ppt => vec![lay("pdf", None)],
        Kind::Txt => vec![Some(t("pdf", Browser, "")), Some(t("html", Native, "")), Some(t("txt", Native, "Rewritten as UTF-8, which every program can read."))],
        Kind::Md => vec![Some(t("pdf", Browser, "")), Some(t("html", Native, "")), Some(t("txt", Native, "Text without its formatting."))],
        Kind::Html => vec![Some(t("pdf", Browser, "Scripts do not run and nothing is loaded from the internet.")), Some(t("txt", Native, WORDS))],
        Kind::Csv => vec![Some(t("xlsx", Native, "")), Some(t("html", Native, "")), Some(t("pdf", Browser, ""))],
        Kind::Epub => vec![Some(t("pdf", Browser, "The book's own fonts and styling are not kept.")), Some(t("txt", Native, WORDS))],
        Kind::Jpg | Kind::Png | Kind::Webp | Kind::Tiff | Kind::Bmp | Kind::Gif => {
            let mut v = ["pdf", "png", "jpg", "webp", "tiff", "bmp"].map(|e| Some(t(e, Native, if kind == Kind::Gif && e != "pdf" { "First picture of an animation only." } else { "" }))).to_vec();
            v.push(Some(t("txt", Ocr, "Recognized text. Check it: recognition makes mistakes.")));
            v
        }
        Kind::Svg => ["pdf", "png", "jpg", "webp"].map(|e| Some(t(e, Native, ""))).to_vec(),
        Kind::Unknown => vec![],
    };
    // Pages of flowing text are laid out by WebView2, which only Windows has.
    v.into_iter()
        .flatten()
        .filter(|t| cfg!(windows) || !matches!(t.how, Browser))
        .collect()
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// 1 to 100, for JPG and WebP; WebP at 100 is lossless
    pub quality: u8,
    pub dpi: u32,
    /// such as "1-3, 7"; empty means every page
    pub pages: String,
    /// longest side of a picture in pixels; 0 keeps the size
    pub max_side: u32,
    pub gray: bool,
    /// "auto", "a4" or "letter"
    pub paper: String,
    pub landscape: bool,
    /// margin of printed pages in millimetres
    pub margin: f32,
    /// PDF to HTML: true keeps the look of each page, false makes plain flowing text
    pub look: bool,
    /// recognise text on scanned pages before converting
    pub ocr: bool,
    /// also on pages that contain some text already
    pub ocr_all: bool,
    /// see `ocr_core::Language::id`
    pub language: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            quality: 85,
            dpi: 150,
            pages: String::new(),
            max_side: 0,
            gray: false,
            paper: "auto".into(),
            landscape: false,
            margin: 18.0,
            look: true,
            ocr: false,
            ocr_all: false,
            language: String::new(),
        }
    }
}
/// Paper for printed web pages, in inches.
#[derive(Clone, Copy, Debug)]
pub struct Paper {
    pub width: f64,
    pub height: f64,
    pub margin: f64,
    pub landscape: bool,
}
impl Settings {
    fn paper(&self) -> Paper {
        let (width, height) = if self.paper == "letter" {
            (8.5, 11.0)
        } else {
            (8.2677, 11.6929)
        };
        Paper {
            width,
            height,
            margin: self.margin.clamp(0.0, 60.0) as f64 / 25.4,
            landscape: self.landscape,
        }
    }
}

/// What the app provides to a running conversion.
pub trait Host: Sync {
    fn engine(&self) -> Result<Engine>;
    /// Lays out a self-contained web page and returns it as a PDF.
    fn print(&self, html: &str, paper: Paper, stop: &AtomicBool) -> Result<Vec<u8>>;
    fn office(&self) -> Option<PathBuf>;
    /// where LibreOffice keeps its settings; never used by two jobs at once, and kept because a new one costs seconds
    fn office_profile(&self) -> PathBuf;
    fn tesseract(&self) -> Option<PathBuf>;
    /// the time as a PDF date
    fn now(&self) -> String;
    /// an empty folder that exists only for this job
    fn temp(&self) -> PathBuf;
    /// Writes one result. `part` tells several results of one source apart, such as "page 3".
    fn emit(&self, part: &str, ext: &str, bytes: &[u8]) -> Result<()>;
    fn progress(&self, done: usize, total: usize);
}

pub struct Job<'a> {
    pub path: &'a Path,
    pub kind: Kind,
    pub to: &'a str,
    pub password: Option<&'a str>,
    pub settings: &'a Settings,
    pub stop: &'a AtomicBool,
}
const MAX_FILE: u64 = 2 << 30;

pub(crate) fn read(path: &Path) -> Result<Vec<u8>> {
    let m = std::fs::metadata(path).map_err(|e| bad("The file could not be read")(&e))?;
    if m.len() > MAX_FILE {
        return Err("Files over 2 GB cannot be converted.".into());
    }
    std::fs::read(path).map_err(|e| bad("The file could not be read")(&e))
}
fn stopped(s: &AtomicBool) -> Result<()> {
    if s.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

pub fn convert(job: &Job, host: &dyn Host) -> Result<()> {
    let office = host.office();
    let t = targets(job.kind, office.is_some())
        .into_iter()
        .find(|t| t.ext == job.to)
        .ok_or_else(|| {
            Error::Other(format!(
                "{} files cannot be converted to {} here.",
                job.kind.ext().to_uppercase(),
                job.to.to_uppercase()
            ))
        })?;
    let s = job.settings;
    stopped(job.stop)?;
    let out = |b: &[u8]| -> Result<()> {
        check(host, job.to, b)?;
        host.emit("", job.to, b)
    };
    let print = |html: String| -> Result<()> { out(&host.print(&html, s.paper(), job.stop)?) };
    match (job.kind, t.how) {
        (Kind::Pdf, How::Ocr) => {
            let b = ocr::searchable(job, host, read(job.path)?, job.password, true)?;
            host.emit("searchable", "pdf", &b)
        }
        (Kind::Pdf, _) if s.ocr && matches!(job.to, "txt" | "html" | "docx" | "xlsx") => {
            let b = ocr::searchable(job, host, read(job.path)?, job.password, false)?;
            from_pdf(job, host, Source::Bytes(b))
        }
        (Kind::Pdf, _) => from_pdf(job, host, Source::Path(job.path)),
        (_, How::Office) => {
            let exe = office.unwrap();
            let pictures = matches!(job.to, "png" | "jpg");
            let b = office::convert(
                &exe,
                job.path,
                job.kind,
                if pictures { "pdf" } else { job.to },
                &host.temp(),
                &host.office_profile(),
                job.stop,
            )?;
            if pictures {
                return from_pdf(job, host, Source::Bytes(b));
            }
            out(&b)
        }
        (Kind::Jpg | Kind::Png | Kind::Webp | Kind::Tiff | Kind::Bmp | Kind::Gif, _) => {
            let v = images::load(&read(job.path)?, job.kind)?;
            if matches!(job.to, "pdf" | "txt") {
                let mut b = pdf_out::pictures(vec![(v, None)], s, job.stop)?;
                if s.ocr || job.to == "txt" {
                    b = ocr::searchable(job, host, b, None, false)?;
                }
                if job.to == "txt" {
                    return from_pdf(job, host, Source::Bytes(b));
                }
                return out(&b);
            }
            let many = v.len() > 1 && job.to != "tiff";
            if job.to == "tiff" {
                return out(&images::tiff(
                    &v.into_iter().map(|i| images::fit(i, s)).collect::<Vec<_>>(),
                    s.dpi,
                )?);
            }
            for (i, im) in v.into_iter().enumerate() {
                stopped(job.stop)?;
                let part = if many {
                    format!("page {}", i + 1)
                } else {
                    String::new()
                };
                host.emit(
                    &part,
                    job.to,
                    &images::encode(&images::fit(im, s), job.to, s)?,
                )?;
            }
            Ok(())
        }
        (Kind::Svg, _) => {
            let b = read(job.path)?;
            if let Some((html, paper)) = svg::for_browser(&b)? {
                let p = host.print(&html, paper, job.stop)?;
                if job.to == "pdf" {
                    return out(&p);
                }
                return from_pdf(job, host, Source::Bytes(p));
            }
            if job.to == "pdf" {
                out(&svg::pdf(&b)?)
            } else {
                host.emit(
                    "",
                    job.to,
                    &images::encode(&images::fit(svg::picture(&b, s.dpi)?, s), job.to, s)?,
                )
            }
        }
        (Kind::Docx, _) => {
            let html = docx::html(&read(job.path)?)?;
            match job.to {
                "pdf" => print(html),
                "txt" => out(markup::text_of(&html).as_bytes()),
                _ => out(html.as_bytes()),
            }
        }
        (Kind::Xlsx | Kind::Xls | Kind::Ods | Kind::Csv, _) => {
            let b = read(job.path)?;
            let v = if job.kind == Kind::Csv {
                sheet::from_csv(&markup::decode(&b), &stem(job.path))
            } else {
                sheet::open(b)?
            };
            match job.to {
                "pdf" => print(sheet::html(&v, &stem(job.path))),
                "html" => out(sheet::html(&v, &stem(job.path)).as_bytes()),
                "xlsx" => out(&sheet::xlsx(&v)?),
                _ => {
                    for x in &v {
                        stopped(job.stop)?;
                        host.emit(
                            if v.len() > 1 { &x.name } else { "" },
                            "csv",
                            sheet::csv(x).as_bytes(),
                        )?;
                    }
                    Ok(())
                }
            }
        }
        (Kind::Epub, _) => {
            let html = epub::html(&read(job.path)?)?;
            if job.to == "pdf" {
                print(html)
            } else {
                out(markup::text_of(&html).as_bytes())
            }
        }
        (Kind::Txt | Kind::Md | Kind::Html, _) => {
            let text = markup::decode(&read(job.path)?);
            let html = match job.kind {
                Kind::Txt => markup::from_text(&text, &stem(job.path)),
                Kind::Md => markup::from_markdown(&text, &stem(job.path)),
                _ => text.clone(),
            };
            match (job.to, job.kind) {
                ("pdf", _) => print(markup::embed_pictures(&html, job.path.parent())),
                ("txt", Kind::Txt) => out(text.as_bytes()),
                ("txt", _) => out(markup::text_of(&html).as_bytes()),
                _ => out(html.as_bytes()),
            }
        }
        _ => Err("This conversion is not available.".into()),
    }
}

/// Several files (pictures and PDFs are not mixed here) into one PDF, one or more pages each.
pub fn pictures_to_pdf(
    paths: &[(PathBuf, Kind)],
    s: &Settings,
    host: &dyn Host,
    stop: &AtomicBool,
) -> Result<()> {
    let mut v = vec![];
    for (i, (p, k)) in paths.iter().enumerate() {
        stopped(stop)?;
        host.progress(i, paths.len());
        let b = read(p)?;
        let name = || {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let im = if *k == Kind::Svg {
            svg::picture(&b, s.dpi).map(|x| vec![x])
        } else {
            images::load(&b, *k)
        };
        v.push((
            im.map_err(|e| Error::Other(format!("{}: {e}", name())))?,
            Some(stem(p)),
        ));
    }
    let mut b = pdf_out::pictures(v, s, stop)?;
    if s.ocr {
        let job = Job {
            path: &paths[0].0,
            kind: Kind::Pdf,
            to: "pdf",
            password: None,
            settings: s,
            stop,
        };
        b = ocr::searchable(&job, host, b, None, false)?;
    }
    check(host, "pdf", &b)?;
    host.emit("", "pdf", &b)
}

pub(crate) fn stem(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Opens a result the way another program would. An empty or broken file is an error, not a success.
fn check(host: &dyn Host, ext: &str, b: &[u8]) -> Result<()> {
    if b.is_empty() {
        return Err("The result was empty, so nothing was written.".into());
    }
    let broken = |e: &dyn std::fmt::Display| {
        Error::Other(format!(
            "The result failed its check, so nothing was written: {e}"
        ))
    };
    match ext {
        "pdf" => {
            let e = host.engine()?;
            let (id, _) = e.open_bytes(b.to_vec(), None).map_err(|x| broken(&x))?;
            let r = e.geometry(id, 0, prio::BACKGROUND);
            e.close(id);
            r.map(drop).map_err(|x| broken(&x))
        }
        "docx" => xml::Zip::open(b)
            .and_then(|mut z| z.xml("word/document.xml"))
            .map(drop)
            .map_err(|x| broken(&x)),
        "xlsx" => sheet::open(b.to_vec()).map(drop).map_err(|x| broken(&x)),
        _ => Ok(()),
    }
}

enum Source<'a> {
    Path(&'a Path),
    Bytes(Vec<u8>),
}
fn from_pdf(job: &Job, host: &dyn Host, src: Source) -> Result<()> {
    let e = host.engine()?;
    let (id, count) = match src {
        Source::Path(p) => e.open_file(p, job.password)?,
        Source::Bytes(b) => e.open_bytes(b, None)?,
    };
    let r = (|| {
        let i = e.info(id)?;
        // 16: copy text and pictures. Pictures of pages count as copying too.
        if i.encrypted && i.permissions & 16 == 0 {
            return Err("The owner of this PDF does not allow copying its content.".into());
        }
        let pages = if job.settings.pages.trim().is_empty() {
            (0..count).collect()
        } else {
            document_core::ranges::parse(&job.settings.pages, count)?
        };
        pdf_pages(job, host, &e, id, &pages)
    })();
    e.close(id);
    r
}
fn pdf_pages(job: &Job, host: &dyn Host, e: &Engine, id: DocId, pages: &[u32]) -> Result<()> {
    let s = job.settings;
    let width = pages.iter().max().map_or(1, |m| (m + 1).to_string().len());
    let picture = |p: u32, dpi: u32| -> Result<image::DynamicImage> {
        let z = e.sizes(id, p, p + 1, prio::BACKGROUND)?[0];
        let mut k = dpi.clamp(18, 1200) as f32 / 72.0;
        // A poster at 600 dpi would need gigabytes.
        k = k
            .min((120e6 / (z[0] * z[1])).sqrt())
            .min(16_000.0 / z[0].max(z[1]));
        let (w, h) = (
            (z[0] * k).round().max(1.0) as u32,
            (z[1] * k).round().max(1.0) as u32,
        );
        let b = e.render(
            id,
            RenderSpec::new(p, w, h),
            prio::BACKGROUND,
            Default::default(),
        )?;
        image::RgbImage::from_raw(w, h, b.to_rgb())
            .map(Into::into)
            .ok_or_else(|| "The page could not be drawn.".into())
    };
    let mut texts = vec![];
    let mut frames = vec![];
    for (n, &p) in pages.iter().enumerate() {
        stopped(job.stop)?;
        host.progress(n, pages.len());
        match job.to {
            "jpg" | "png" | "webp" => {
                let part = if pages.len() == 1 && job.kind != Kind::Pdf {
                    String::new()
                } else {
                    format!("page {:0width$}", p + 1)
                };
                host.emit(
                    &part,
                    job.to,
                    &images::encode(&images::fit(picture(p, s.dpi)?, s), job.to, s)?,
                )?;
            }
            "tiff" => {
                frames.push(images::tiff_frame(
                    &images::fit(picture(p, s.dpi)?, s),
                    s.dpi,
                )?);
            }
            _ => {
                let t = pdf_text::Page {
                    number: p,
                    size: e.sizes(id, p, p + 1, prio::BACKGROUND)?[0],
                    geom: e.geometry(id, p, prio::BACKGROUND)?,
                    text: e.text(id, p, prio::BACKGROUND)?,
                };
                let look = (job.to == "html" && s.look)
                    .then(|| picture(p, s.dpi.min(200)))
                    .transpose()?;
                texts.push((t, look));
            }
        }
    }
    host.progress(pages.len(), pages.len());
    let title = stem(job.path);
    let b = match job.to {
        "jpg" | "png" | "webp" => return Ok(()),
        "tiff" => images::tiff_join(frames)?,
        "html" if s.look => pdf_text::html_look(&texts, &title, s)?.into_bytes(),
        _ => {
            let v: Vec<pdf_text::Page> = texts.into_iter().map(|t| t.0).collect();
            if v.iter()
                .all(|p| p.text.chars.iter().all(|c| c.is_whitespace()))
            {
                return Err(
                    "These pages contain no text, only pictures. Turn on text recognition (OCR) to read them."
                        .into(),
                );
            }
            match job.to {
                "txt" => pdf_text::txt(&v).into_bytes(),
                "html" => pdf_text::html_flow(&v, &title).into_bytes(),
                "docx" => pdf_text::docx(&v)?,
                _ => pdf_text::xlsx(&v)?,
            }
        }
    };
    check(host, job.to, &b)?;
    host.emit("", job.to, &b)
}
