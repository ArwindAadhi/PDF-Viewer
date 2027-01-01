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
| Not available | iPhone, Mac with Intel chip, Linux |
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

## Download and install

| Platform | File | Version | Needs | Tested | Missing |
|---|---|---|---|---|---|
| Windows | [`OfflinePDF_1.0.0-rc.3_x64-setup.exe`](https://github.com/ArwindAadhi/PDF-Viewer/releases/download/v1.0.0-rc.3/OfflinePDF_1.0.0-rc.3_x64-setup.exe) | 1.0.0-rc.3 | Windows 11, 64-bit | 117 checks in the running app | see [known limits](https://github.com/ArwindAadhi/PDF-Viewer/blob/main/README.md#known-limits) |
| Mac, early version | [`OfflinePDF_1.0.0-rc.2_mac-arm64.dmg`](https://github.com/ArwindAadhi/PDF-Viewer/releases/download/v1.0.0-rc.3/OfflinePDF_1.0.0-rc.2_mac-arm64.dmg) | 1.0.0-rc.2 | Apple chip (M1 or later), macOS 12 or later | only opening and drawing PDFs, on a Mac with macOS 15 | PDF text editing, certificate signing, XFA forms, fast web view |
| Android, early version | [`OfflinePDF_1.0.0-rc.2_android-arm64.apk`](https://github.com/ArwindAadhi/PDF-Viewer/releases/download/v1.0.0-rc.3/OfflinePDF_1.0.0-rc.2_android-arm64.apk) | 1.0.0-rc.2 | Android 7 or later, 64-bit ARM (arm64) | only its screens, with simulated touches on a PC; never on a real phone | PDF text editing, certificate signing and checking, XFA forms, fast web view, conversion, text recognition |

Not available: iPhone, Mac with Intel chip, Linux. Keep a copy of important files.

**Windows:** run the installer. It is not signed, so Windows may warn about an unknown publisher.

**Mac:** open the .dmg and drag OfflinePDF to Applications. Apple has not checked the app, so macOS blocks the first start. Try to open it once,
then go to System Settings > Privacy & Security, scroll to Security, click **Open Anyway** (shown for about an hour after the try) and confirm
with your password. Do this only if the checksum matches. [Apple's guide](https://support.apple.com/en-us/102445)

**Android:** open the .apk on the phone and allow your browser or file app to install unknown apps when Android asks. Google is introducing
developer verification, and this app is not registered for it. If your phone blocks the app for that reason, Google's "advanced flow" in the
developer options allows it after a wait of one day. [Google's explanation](https://developer.android.com/developer-verification/guides/faq)

SHA-256:

```
e8bb6f0363185a75d96cab7f435b86de13c5561e0bba78f31ec36276e5f1bcdb  OfflinePDF_1.0.0-rc.3_x64-setup.exe
5f6633b9b2d732c18e779369ff53f8d13932919d2cabbc85396264397f15bd8b  OfflinePDF_1.0.0-rc.2_mac-arm64.dmg
11964462447e357e65c1e66f02dd422d84c9a99f028a3e1a362ecd8b787eae01  OfflinePDF_1.0.0-rc.2_android-arm64.apk
```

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
