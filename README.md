# OfflinePDF

Read, edit, convert, sign and organise PDF files on your own computer. No account, no uploads.

**Version 1.0.0-rc.3** (release candidate, 30 December 2026) · [Changes](CHANGELOG.md) · [All features with test state](docs/FEATURE_MATRIX.md)

![Changing text in a PDF](docs/images/edit-text.png)

## Classification

| | |
|---|---|
| Category | Productivity: document viewer, editor, converter and library |
| Type | Desktop app, works offline |
| Platform | Windows 11, 64-bit |
| Early versions | Android and macOS, both still 1.0.0-rc.2 and without text editing. Android was not tried on a phone; on a Mac only opening and drawing PDFs was tested |
| Not available | iPhone, Linux |
| Written in | Rust (Tauri 2), TypeScript (React) |
| Stage | Release candidate. Keep a copy of important files |
| Data | Documents stay on the computer |
| Licence | None granted yet, see [below](#licence) |

## Features

- **Read:** tabs, two documents side by side, contents, bookmarks, light, dark and sepia, presentation, search in one document or the library
- **Edit text:** click into the text of a PDF and type. Font, size, colour and direction stay. Letters that the PDF's font lacks come from
  the same font in Windows, or from the closest one with a note. [How it works and its limits](docs/TEXT_EDITING.md)
- **Notes:** highlight, underline, strike out, pen, text, shapes, sticky notes, with undo and recovery after a crash
- **Pages:** rotate, delete, move, insert, extract, crop, merge, split, header, footer, page numbers, watermark
- **Forms and signatures:** fill in forms (also XFA), place a picture of a signature, sign with a certificate, check signatures
- **Protection:** open, set, change and remove passwords (AES-256)
- **Text recognition:** makes scans searchable, with the engine in Windows or with Tesseract if it is installed
- **Library:** favorites, collections, tags, full-text search, duplicates

| Conversion Studio | Dark mode |
|---|---|
| ![Conversion Studio](docs/images/convert.png) | ![Dark mode](docs/images/dark.png) |

## Formats

| From | To |
|---|---|
| PDF | JPG, PNG, WebP, TIFF, TXT, HTML, DOCX (text, headings and bold only), XLSX (tables with clear columns) |
| DOCX, XLSX, CSV, TXT, Markdown, HTML, EPUB, pictures, SVG | PDF and others |
| DOC, ODT, RTF, PPT, PPTX, ODP | PDF and others, needs [LibreOffice](https://www.libreoffice.org) |
| Scans | searchable PDF, TXT, DOCX, XLSX, HTML |

Every pair with its limits: [docs/FORMAT_SUPPORT_MATRIX.md](docs/FORMAT_SUPPORT_MATRIX.md).

## Install

1. Download `OfflinePDF_1.0.0-rc.3_x64-setup.exe` from the [release](../../releases/tag/v1.0.0-rc.3).
2. Run it. The installer is not signed, so Windows may warn about an unknown publisher.
3. Open "OfflinePDF" from the Start menu, or a PDF with "Open with".

## Known limits

- Text that runs from right to left, vertical text and scans cannot be edited, and PDFs whose owner forbids changes stay unchanged.
- Editing a signed PDF removes its signatures, after a warning.
- PDF to Word does not keep pictures, columns or exact positions.
- Not tested: printing on paper, handwriting, smart cards, official XFA forms.

More: [test results](docs/QA_RESULTS.md), [known defects](docs/DEFECT_REGISTER.md).

## Tests and speed

Version 1.0.0-rc.3 on Windows 11: 109 Rust tests, 6 interface tests and 117 checks in the running app passed. All test documents were made
for testing or come from open-source projects.

Time to the first picture of a page, app already running, 11 kinds of file, 3 rounds on one PC (Intel Core i5-9400F, 16 GB):

| | Median | Slowest |
|---|---|---|
| First opening | 99 ms | 258 ms |
| Opened again | 84 ms | 113 ms |

Starting the program with a file took 557 to 755 ms (median). Details: [docs/PERFORMANCE_BENCHMARKS.md](docs/PERFORMANCE_BENCHMARKS.md).

## Build

Needs Rust, Node.js and the Visual Studio C++ tools. In Git Bash:

```bash
cd offlinepdf
. scripts/env.sh
npm ci
npx tauri build
```

| Folder | Content |
|---|---|
| `offlinepdf/` | the app: `crates` (engine, editor, converters), `src-tauri` (Windows app), `frontend` (interface), `tests` |
| `docs/` | [architecture](docs/ARCHITECTURE.md), [security](docs/SECURITY_AUDIT.md), tests, plans |
| `lib/`, `windows/`, `macos/`, `test/` | the [earlier Flutter app](docs/FLUTTER_README.md) |

## Licence

No licence has been granted for this project yet, so all rights stay with the owner.

It uses open-source parts, among them PDFium (BSD-3-Clause, Apache-2.0), Tauri (MIT or Apache-2.0), qpdf (Apache-2.0), lopdf (MIT),
SQLite (public domain) and React (MIT). The full list is in [docs/DEPENDENCY_AND_LICENSES.md](docs/DEPENDENCY_AND_LICENSES.md), and all
notices are in the app under Settings, About.
