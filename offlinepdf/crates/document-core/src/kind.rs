//! File type detection from content, with the extension only as a tie-breaker.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Pdf,
    Docx,
    Doc,
    Xlsx,
    Xls,
    Pptx,
    Ppt,
    Odt,
    Ods,
    Odp,
    Rtf,
    Txt,
    Md,
    Html,
    Csv,
    Epub,
    Jpg,
    Png,
    Webp,
    Tiff,
    Bmp,
    Gif,
    Svg,
    Unknown,
}
use Kind::*;

impl Kind {
    pub fn from_ext(ext: &str) -> Kind {
        match ext.to_ascii_lowercase().as_str() {
            "pdf" => Pdf,
            "docx" => Docx,
            "doc" => Doc,
            "xlsx" | "xlsm" => Xlsx,
            "xls" => Xls,
            "pptx" => Pptx,
            "ppt" => Ppt,
            "odt" => Odt,
            "ods" => Ods,
            "odp" => Odp,
            "rtf" => Rtf,
            "txt" | "log" | "text" => Txt,
            "md" | "markdown" => Md,
            "html" | "htm" | "xhtml" => Html,
            "csv" | "tsv" => Csv,
            "epub" => Epub,
            "jpg" | "jpeg" | "jfif" => Jpg,
            "png" => Png,
            "webp" => Webp,
            "tif" | "tiff" => Tiff,
            "bmp" => Bmp,
            "gif" => Gif,
            "svg" => Svg,
            _ => Unknown,
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Pdf => "pdf",
            Docx => "docx",
            Doc => "doc",
            Xlsx => "xlsx",
            Xls => "xls",
            Pptx => "pptx",
            Ppt => "ppt",
            Odt => "odt",
            Ods => "ods",
            Odp => "odp",
            Rtf => "rtf",
            Txt => "txt",
            Md => "md",
            Html => "html",
            Csv => "csv",
            Epub => "epub",
            Jpg => "jpg",
            Png => "png",
            Webp => "webp",
            Tiff => "tiff",
            Bmp => "bmp",
            Gif => "gif",
            Svg => "svg",
            Unknown => "",
        }
    }
    pub fn category(self) -> &'static str {
        match self {
            Pdf => "pdf",
            Docx | Doc | Odt | Rtf => "word",
            Xlsx | Xls | Ods | Csv => "sheet",
            Pptx | Ppt | Odp => "slides",
            Txt | Md | Html => "text",
            Jpg | Png | Webp | Tiff | Bmp | Gif | Svg => "image",
            Epub => "ebook",
            Unknown => "other",
        }
    }
}

/// `head` is the start of the file (8 KB is enough); `ext` is its extension.
pub fn detect(head: &[u8], ext: &str) -> Kind {
    let by_ext = Kind::from_ext(ext);
    let has = |n: &[u8]| head.windows(n.len()).any(|w| w == n);
    if head[..head.len().min(1024)]
        .windows(5)
        .any(|w| w == b"%PDF-")
    {
        return Pdf;
    }
    match head {
        [0xFF, 0xD8, 0xFF, ..] => return Jpg,
        [0x89, b'P', b'N', b'G', ..] => return Png,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => return Webp,
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => return Tiff,
        [b'G', b'I', b'F', b'8', ..] => return Gif,
        [b'B', b'M', ..] if by_ext == Bmp => return Bmp,
        [b'{', b'\\', b'r', b't', b'f', ..] => return Rtf,
        // Old Office files share one container, so the extension decides.
        [0xD0, 0xCF, 0x11, 0xE0, ..] => {
            return if matches!(by_ext, Doc | Xls | Ppt) {
                by_ext
            } else {
                Unknown
            }
        }
        [b'P', b'K', 3, 4, ..] => {
            for (sig, k) in [
                (&b"application/epub+zip"[..], Epub),
                (b"opendocument.text", Odt),
                (b"opendocument.spreadsheet", Ods),
                (b"opendocument.presentation", Odp),
            ] {
                if has(sig) {
                    return k;
                }
            }
            // The converter checks the container's parts before using it.
            return if matches!(by_ext, Docx | Xlsx | Pptx | Epub | Odt | Ods | Odp) {
                by_ext
            } else {
                Unknown
            };
        }
        _ => {}
    }
    let utf16 = head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]);
    if !utf16 && head.contains(&0) {
        return Unknown;
    }
    let low = String::from_utf8_lossy(&head[..head.len().min(2048)]).to_ascii_lowercase();
    if low.contains("<svg") && !low.contains("<html") {
        return Svg;
    }
    if low.contains("<!doctype html") || low.contains("<html") {
        return Html;
    }
    if matches!(by_ext, Txt | Md | Html | Csv) {
        by_ext
    } else if by_ext == Unknown && !ext.is_empty() {
        Unknown
    } else {
        Txt
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn content_beats_extension() {
        assert_eq!(detect(b"%PDF-1.7", "txt"), Pdf);
        assert_eq!(detect(b"junk\n%PDF-1.4", "pdf"), Pdf);
        assert_eq!(detect(&[0xFF, 0xD8, 0xFF, 0xE0], "png"), Jpg);
        assert_eq!(detect(b"PK\x03\x04....", "docx"), Docx);
        assert_eq!(detect(b"PK\x03\x04....", "pdf"), Unknown);
        assert_eq!(detect(b"MZ\x00\x01", "pdf"), Unknown);
        assert_eq!(detect(b"# Title", "md"), Md);
        assert_eq!(detect(b"<?xml?><svg xmlns=", "svg"), Svg);
        assert_eq!(detect(b"hello", "pdf"), Txt);
        assert_eq!(detect(b"hello", "exe"), Unknown);
    }
}
