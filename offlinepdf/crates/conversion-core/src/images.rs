//! Pictures: reading with limits, colors to sRGB, writing with quality and resolution.
use crate::{bad, Error, Result, Settings};
use document_core::kind::Kind;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::io::Cursor;

/// Every page of a TIFF, or the one picture of other formats, upright and in sRGB.
pub fn load(b: &[u8], kind: Kind) -> Result<Vec<DynamicImage>> {
    if kind == Kind::Tiff {
        if let Ok(v) = tiff_pages(b) {
            if v.len() > 1 {
                return Ok(v);
            }
        }
    }
    let err = bad("The picture could not be read");
    let f = match kind {
        Kind::Jpg => ImageFormat::Jpeg,
        Kind::Png => ImageFormat::Png,
        Kind::Webp => ImageFormat::WebP,
        Kind::Tiff => ImageFormat::Tiff,
        Kind::Bmp => ImageFormat::Bmp,
        _ => ImageFormat::Gif,
    };
    let mut r = ImageReader::with_format(Cursor::new(b), f);
    let mut l = Limits::default();
    l.max_image_width = Some(40_000);
    l.max_image_height = Some(40_000);
    l.max_alloc = Some(1 << 30);
    r.limits(l);
    let mut d = r.into_decoder().map_err(|e| err(&e))?;
    let turn = d.orientation().ok();
    let icc = d.icc_profile().ok().flatten();
    let mut im = DynamicImage::from_decoder(d).map_err(|e| err(&e))?;
    if let Some(t) = turn {
        im.apply_orientation(t);
    }
    Ok(vec![match icc.and_then(|p| to_srgb(&im, &p)) {
        Some(x) => x,
        None => im,
    }])
}
/// Colors as they look in the picture's own profile. None if the profile cannot be used.
fn to_srgb(im: &DynamicImage, icc: &[u8]) -> Option<DynamicImage> {
    use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
    let p = ColorProfile::new_from_slice(icc).ok()?;
    if p.color_space != DataColorSpace::Rgb {
        return None;
    }
    let t = p
        .create_transform_8bit(
            Layout::Rgba,
            &ColorProfile::new_srgb(),
            Layout::Rgba,
            TransformOptions::default(),
        )
        .ok()?;
    let src = im.to_rgba8();
    let mut out = image::RgbaImage::new(src.width(), src.height());
    let row = src.width() as usize * 4;
    for (a, b) in src
        .as_raw()
        .chunks_exact(row)
        .zip(out.chunks_exact_mut(row))
    {
        t.transform(a, b).ok()?;
    }
    let out = DynamicImage::from(out);
    Some(if im.color().has_alpha() {
        out
    } else {
        out.to_rgb8().into()
    })
}
fn tiff_pages(b: &[u8]) -> Result<Vec<DynamicImage>> {
    use tiff::{decoder::*, ColorType};
    let e = |x: tiff::TiffError| bad("The picture could not be read")(&x);
    let mut limits = tiff::decoder::Limits::default();
    limits.decoding_buffer_size = 1 << 30;
    let mut d = Decoder::new(Cursor::new(b)).map_err(e)?.with_limits(limits);
    let mut v = vec![];
    loop {
        let (w, h) = d.dimensions().map_err(e)?;
        let c = d.colortype().map_err(e)?;
        let odd = || Error::from("This kind of TIFF cannot be read.");
        let im: DynamicImage = match (c, d.read_image().map_err(e)?) {
            (ColorType::Gray(8), DecodingResult::U8(p)) => {
                image::GrayImage::from_raw(w, h, p).ok_or_else(odd)?.into()
            }
            (ColorType::Gray(1), DecodingResult::U8(p)) => {
                let row = (w as usize).div_ceil(8);
                image::GrayImage::from_fn(w, h, |x, y| {
                    image::Luma([
                        if p.get(y as usize * row + x as usize / 8)
                            .is_some_and(|b| b >> (7 - x % 8) & 1 == 1)
                        {
                            255
                        } else {
                            0
                        },
                    ])
                })
                .into()
            }
            (ColorType::RGB(8), DecodingResult::U8(p)) => {
                image::RgbImage::from_raw(w, h, p).ok_or_else(odd)?.into()
            }
            (ColorType::RGBA(8), DecodingResult::U8(p)) => {
                image::RgbaImage::from_raw(w, h, p).ok_or_else(odd)?.into()
            }
            _ => return Err(odd()),
        };
        v.push(im);
        if v.len() > 5000 || !d.more_images() {
            return Ok(v);
        }
        d.next_image().map_err(e)?;
    }
}

/// Applies the size limit and gray setting.
pub fn fit(mut im: DynamicImage, s: &Settings) -> DynamicImage {
    if s.max_side > 0 && im.width().max(im.height()) > s.max_side {
        im = im.resize(
            s.max_side,
            s.max_side,
            image::imageops::FilterType::Lanczos3,
        );
    }
    if s.gray {
        im = if im.color().has_alpha() {
            im.to_luma_alpha8().into()
        } else {
            im.to_luma8().into()
        };
    }
    im
}
/// Transparent areas become white.
pub fn opaque(im: &DynamicImage) -> DynamicImage {
    if !im.color().has_alpha() {
        return if matches!(
            im,
            DynamicImage::ImageLuma8(_) | DynamicImage::ImageLuma16(_)
        ) {
            im.to_luma8().into()
        } else {
            im.to_rgb8().into()
        };
    }
    let gray = matches!(
        im,
        DynamicImage::ImageLumaA8(_) | DynamicImage::ImageLumaA16(_)
    );
    let mut o = image::RgbImage::new(im.width(), im.height());
    for (p, q) in im.to_rgba8().pixels().zip(o.pixels_mut()) {
        let a = p[3] as u32;
        for i in 0..3 {
            q[i] = ((p[i] as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
        }
    }
    let o = DynamicImage::from(o);
    if gray {
        o.to_luma8().into()
    } else {
        o
    }
}
pub fn encode(im: &DynamicImage, ext: &str, s: &Settings) -> Result<Vec<u8>> {
    let e = |x: image::ImageError| bad("The picture could not be written")(&x);
    let q = s.quality.clamp(1, 100);
    let dpi = s.dpi.clamp(18, 1200);
    let mut out = vec![];
    match ext {
        "jpg" => {
            use image::codecs::jpeg::*;
            let mut c = JpegEncoder::new_with_quality(&mut out, q);
            c.set_pixel_density(PixelDensity::dpi(dpi as u16));
            // Given as plain bytes, because `encode_image` would turn gray into color.
            let flat = opaque(im);
            c.encode(
                flat.as_bytes(),
                flat.width(),
                flat.height(),
                flat.color().into(),
            )
            .map_err(e)?;
        }
        "webp" => {
            let rgba = im.to_rgba8();
            if rgba.width().max(rgba.height()) > 16_383 {
                return Err("WebP pictures can be at most 16383 pixels wide or high. Choose a lower resolution.".into());
            }
            let c = webp::Encoder::from_rgba(&rgba, rgba.width(), rgba.height());
            out = c
                .encode_simple(q == 100, q as f32)
                .map_err(|x| bad("The picture could not be written")(&format!("{x:?}")))?
                .to_vec();
        }
        "png" => {
            im.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
                .map_err(e)?;
            // Resolution goes right after the 33 bytes of signature and header.
            let ppm = (dpi as f64 / 0.0254).round() as u32;
            let mut c = b"pHYs".to_vec();
            c.extend(ppm.to_be_bytes());
            c.extend(ppm.to_be_bytes());
            c.push(1);
            let mut crc = flate2::Crc::new();
            crc.update(&c);
            let chunk: Vec<u8> = 9u32
                .to_be_bytes()
                .into_iter()
                .chain(c)
                .chain(crc.sum().to_be_bytes())
                .collect();
            out.splice(33..33, chunk);
        }
        "bmp" => opaque(im)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Bmp)
            .map_err(e)?,
        "tiff" => return tiff(std::slice::from_ref(im), dpi),
        _ => return Err("Unknown picture format.".into()),
    }
    Ok(out)
}

/// One page, compressed, waiting to be put into a file. Keeps long scans out of memory as raw pixels.
pub struct Frame {
    w: u32,
    h: u32,
    dpi: u32,
    channels: u8,
    data: Vec<u8>,
}
pub fn tiff_frame(im: &DynamicImage, dpi: u32) -> Result<Frame> {
    use std::io::Write;
    let im = opaque(im);
    let (channels, raw) = match &im {
        DynamicImage::ImageLuma8(g) => (1, g.as_raw().as_slice()),
        DynamicImage::ImageRgb8(g) => (3, g.as_raw().as_slice()),
        _ => return Err("Unknown picture format.".into()),
    };
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    let data = z
        .write_all(raw)
        .and_then(|_| z.finish())
        .map_err(|e| bad("The picture could not be written")(&e))?;
    Ok(Frame {
        w: im.width(),
        h: im.height(),
        dpi,
        channels,
        data,
    })
}
/// Baseline TIFF with one Deflate strip per page.
pub fn tiff_join(v: Vec<Frame>) -> Result<Vec<u8>> {
    if v.iter().map(|f| f.data.len() as u64 + 400).sum::<u64>() > u32::MAX as u64 - 16 {
        return Err(
            "A TIFF file can hold at most 4 GB. Choose fewer pages or a lower resolution.".into(),
        );
    }
    let mut o = b"II\x2a\0\0\0\0\0".to_vec();
    let mut link = 4;
    for f in v {
        let data = o.len() as u32;
        let len = f.data.len() as u32;
        o.extend(f.data);
        if o.len() % 2 == 1 {
            o.push(0);
        }
        let bits = o.len() as u32;
        o.extend([8, 0, 8, 0, 8, 0]);
        let res = o.len() as u32;
        o.extend(f.dpi.to_le_bytes());
        o.extend(1u32.to_le_bytes());
        let ifd = o.len() as u32;
        o[link..link + 4].copy_from_slice(&ifd.to_le_bytes());
        let c = f.channels as u32;
        // tag, type (3 short, 4 long, 5 ratio), count, value
        let tags: [(u16, u16, u32, u32); 13] = [
            (256, 4, 1, f.w),
            (257, 4, 1, f.h),
            (258, 3, c, if c == 1 { 8 } else { bits }),
            (259, 3, 1, 8),
            (262, 3, 1, if c == 1 { 1 } else { 2 }),
            (273, 4, 1, data),
            (277, 3, 1, c),
            (278, 4, 1, f.h),
            (279, 4, 1, len),
            (282, 5, 1, res),
            (283, 5, 1, res),
            (284, 3, 1, 1),
            (296, 3, 1, 2),
        ];
        o.extend((tags.len() as u16).to_le_bytes());
        for (t, k, n, x) in tags {
            o.extend(t.to_le_bytes());
            o.extend(k.to_le_bytes());
            o.extend(n.to_le_bytes());
            o.extend(x.to_le_bytes());
        }
        link = o.len();
        o.extend([0; 4]);
    }
    Ok(o)
}
pub fn tiff(v: &[DynamicImage], dpi: u32) -> Result<Vec<u8>> {
    tiff_join(
        v.iter()
            .map(|i| tiff_frame(i, dpi))
            .collect::<Result<_>>()?,
    )
}
