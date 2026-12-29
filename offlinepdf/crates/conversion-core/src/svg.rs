//! SVG drawings. Files and addresses they refer to are never loaded.
use crate::{bad, Result};
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};

fn tree(b: &[u8]) -> Result<usvg::Tree> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut d = usvg::fontdb::Database::new();
        d.load_system_fonts();
        Arc::new(d)
    });
    let mut o = usvg::Options {
        fontdb: fonts.clone(),
        font_family: "Arial".into(),
        ..Default::default()
    };
    o.image_href_resolver.resolve_string = Box::new(|_, _| None);
    usvg::Tree::from_data(b, &o).map_err(|e| bad("The drawing could not be read")(&e))
}
pub fn picture(b: &[u8], dpi: u32) -> Result<image::DynamicImage> {
    let t = tree(b)?;
    let (w, h) = (t.size().width(), t.size().height());
    let k = (dpi.clamp(18, 1200) as f32 / 96.0)
        .min((120e6 / (w * h)).sqrt())
        .min(16_000.0 / w.max(h));
    let mut p = tiny_skia::Pixmap::new(
        (w * k).ceil().max(1.0) as u32,
        (h * k).ceil().max(1.0) as u32,
    )
    .ok_or("The drawing has no usable size.")?;
    resvg::render(&t, tiny_skia::Transform::from_scale(k, k), &mut p.as_mut());
    let (w, h) = (p.width(), p.height());
    let px = p
        .pixels()
        .iter()
        .flat_map(|c| {
            let c = c.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    image::RgbaImage::from_raw(w, h, px)
        .map(Into::into)
        .ok_or_else(|| "The drawing could not be drawn.".into())
}
pub fn pdf(b: &[u8]) -> Result<Vec<u8>> {
    // The page has the drawing's own size: 96 units are one inch.
    svg2pdf::to_pdf(
        &tree(b)?,
        svg2pdf::ConversionOptions::default(),
        svg2pdf::PageOptions { dpi: 96.0 },
    )
    .map_err(|e| bad("The drawing could not be converted")(&format!("{e:?}")))
}
