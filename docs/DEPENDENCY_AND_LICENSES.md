# Dependencies and licences

The app contains 392 open-source packages plus PDFium. All licences allow use in a closed or commercial product; the notices they
ask for are in the app under Settings, About, "Open-source licences" (made by `scripts/licenses.py`, run it after changes).
`cargo deny check licenses` (rules in `deny.toml`) passes. This is a technical check, not legal advice.

| Main part | Licence | Task |
|---|---|---|
| PDFium | BSD-3-Clause, Apache-2.0 | reading and drawing PDF |
| Tauri, wry, tao | MIT or Apache-2.0 | window and installer |
| lopdf | MIT | writing PDF |
| SQLite through rusqlite | public domain, MIT | library |
| image, usvg, resvg, svg2pdf | MIT or Apache-2.0 | pictures and drawings |
| React, lucide | MIT, ISC | interface |

Licences that occur in the Rust packages (a package with a choice counts for each):
MIT 316, Apache-2.0 249, Unicode-3.0 21, Zlib 14, BSD-3-Clause 13, Unlicense 7, MPL-2.0 5, BSD-2-Clause 3, CC0-1.0 3, MIT-0 2, 0BSD 1, Apache-2.0 WITH LLVM-exception 1, BSL-1.0 1, ISC 1

MPL-2.0 packages are used unchanged; their source is at the address given in the notices:
cssparser, cssparser-macros, dtoa-short, option-ext, selectors.

## Not part of the app
LibreOffice (MPL-2.0) and Tesseract (Apache-2.0) are optional programs that the user installs. WebView2 and Windows text
recognition belong to Windows. Without WebView2 the installer would fetch it from Microsoft; Windows 11 always has it.

## Sizes
Installer 10.5 MB; installed 36.2 MB (program 30.3, PDFium 7.6, in decimal MB). Optional: LibreOffice several hundred MB,
Tesseract about 90 MB plus 4 to 15 MB per language.
