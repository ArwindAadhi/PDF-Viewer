# Text recognition

`crates/ocr-core` recognises pictures; `conversion-core/src/ocr.rs` renders pages at 300 dpi, recognises them and adds the
text; `document-editor` (`text_layer`) writes it as invisible text with a blank font that stores any script exactly.
Every OCR conversion (searchable PDF, text, Word, Excel, web page) first makes a searchable PDF and then converts that.

## Engines
| | Windows (default) | Tesseract 5.5 (optional) |
|---|---|---|
| Download | none, part of Windows | about 90 MB unpacked, not shipped |
| Languages | those added in Windows Settings (here: English) | about 100, one data file each (Tamil "best" 6 MB, English 4 MB) |
| License | part of Windows | Apache 2.0, engine and data |
| One full page, 200 dpi | about 0.2 s | about 1.9 s |

Single measurements on this PC. The app never downloads engines or languages. Settings lists what is ready. Tesseract is
found in the chosen folder or in Program Files.

## Quality on synthetic scans (`cargo test -p conversion-core --test ocr`)
Share of words found exactly:

| Scan | Engine | Words |
|---|---|---|
| Clean 300 dpi; tilted 2° with noise; turned 90, 180, 270°; two columns; text beside pictures | Windows | 100 % |
| Coarse 100 dpi | Windows | 96 % |
| Table to Excel | Windows | 11 of 12 cells ("price" for "Price") |
| Tilted 2° | Tesseract | 100 % |
| German, 3 lines | Tesseract | 100 % |
| Tamil, 3 lines, "best" data | Tesseract | 100 % (the "fast" data makes mistakes) |

These are printed letters on clean backgrounds. Real scans, photos, handwriting and stamps will do worse; handwriting was
not tested. Two scanned pages took 1.3 s in the running app.

## Behaviour
- Pages with 12 or more letters are skipped unless "Also read pages that contain some text" is on; then words that are
  already there are not added again.
- Direction: if a page does not look like words, the other three directions are tried. Tesseract pages are straightened first.
- Page range, batch, progress and stop work as for every conversion. The original stays; password protection is kept.
- Limits: characters beyond 16 bits are left out of the text layer; tables need clear columns.
