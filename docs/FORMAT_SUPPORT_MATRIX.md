# Format support

Every pair below is offered by the app and has an automated test that converts a synthetic sample and opens the result
again (`offlinepdf/crates/conversion-core/tests/convert.rs`; in the running app: `offlinepdf/tests/ui/convert.mjs`).
Samples: `node scripts/make-samples.mjs`. They are small. Long, unusual or damaged files from real programs were not
tested beyond the broken-file checks, so "PASS" means the listed content survives, not that every document looks identical.

Engines: **own** = `conversion-core` with PDFium; **browser** = WebView2, already part of Windows 11;
**LO** = LibreOffice, optional and not shipped (tested with 26.8.4).

| From | To | Engine | Status | Limits |
|---|---|---|---|---|
| PDF | JPG, PNG, WebP, TIFF | own | PASS | TIFF holds all pages in one file |
| PDF | TXT | own | PASS | Scans without text are refused with a hint to OCR |
| PDF | HTML | own | PASS | Page look with selectable text, or flowing text |
| PDF | DOCX | own | PARTIAL | Text, headings, bold. No pictures, columns or exact positions |
| PDF | XLSX | own | PARTIAL | Tables whose columns line up; no merged cells |
| DOCX | PDF | LO, else browser | PASS | Without LO: simplified layout |
| DOCX | HTML, TXT | own | PASS | No headers, footers or page layout; Windows metafile pictures are left out |
| DOC, ODT, RTF | PDF, DOCX, TXT | LO | PASS | Need LO |
| XLSX | PDF | LO, else browser | PASS | Without LO: plain tables |
| XLSX | CSV, HTML | own | PASS | Values only; hidden sheets are left out |
| XLS, ODS | PDF | LO, else browser | PASS | As XLSX |
| XLS, ODS | XLSX | LO, else own | PASS | Without LO: values only |
| XLS, ODS | CSV | own | PASS | One file per sheet |
| CSV | XLSX, HTML, PDF | own, browser | PASS | |
| PPTX, ODP | PDF, PNG, JPG | LO | PASS | Need LO |
| PPT | PDF | LO | PASS | Needs LO |
| TXT | PDF, HTML, TXT | own, browser | PASS | Encoding is detected; TXT to TXT writes UTF-8 |
| MD | PDF, HTML, TXT | own, browser | PASS | Local pictures only below the file's folder |
| HTML | PDF, TXT | browser, own | PASS | Scripts and internet content are blocked |
| EPUB | PDF, TXT | browser, own | PASS | Book's own styling is dropped; copy-protected books are refused |
| JPG, PNG, WebP, TIFF, BMP, GIF | PDF, PNG, JPG, WebP, TIFF, BMP | own | PASS | GIF: first picture only |
| SVG | PDF, PNG, JPG, WebP | own | PASS | Linked files are not loaded. Text in Indian scripts: laid out by the browser engine, no transparency |
| Several pictures | one PDF | own | PASS | |
| Several PDFs | one PDF | own | PASS | Merge, tested in `tests/ui/edit-b.mjs` |
| PDF scan | searchable PDF, TXT, DOCX, XLSX, HTML | OCR | PASS | See OCR_IMPLEMENTATION; TXT, XLSX and PDF have tests |
| JPG, PNG, WebP, TIFF, BMP, GIF | TXT | OCR | PASS | |

Transparency is kept in PNG and WebP and becomes white elsewhere (tested). Embedded color profiles are converted to
sRGB; that has no test of its own.
