# Rendering engine evaluation

**Decision: PDFium.** It is much faster on heavy vector pages, uses a third of the memory, can pause a render
part-way, is already in the project, and has a permissive licence.

## Measurement
Tool: `offlinepdf/tests/tools/engine_eval.py`, Python bindings of both engines (pypdfium2 5.16.1, PyMuPDF 2.3), one process
per engine, first page at 1.5x, median of 15 opens, files already in the OS cache. i5-9400F, 16 GB, Windows 11.
Text time covers up to 100 pages. These numbers compare the engines; they are not app latency.

| File | PDFium open / page 1 / text (ms) | MuPDF open / page 1 / text (ms) |
|---|---|---|
| 12-page text | 0.54 / 3.1 / 9.7 | 0.72 / 1.9 / 3.8 |
| 1,200 pages | 1.27 / 3.2 / 14 | 7.40 / 2.0 / 17 |
| 112 MB | 0.61 / 8.9 / 298 | 0.57 / 10.7 / 131 |
| 500 dense pages | 0.91 / 5.9 / 156 | 3.64 / 3.9 / 122 |
| Embedded fonts | 0.56 / 7.3 / 23 | 0.64 / 4.9 / 17 |
| Complex vector | 0.58 / **564** / 112 | 0.58 / **2684** / 86 |
| Image heavy | 0.58 / 211 / 2.7 | 0.58 / 191 / 4.5 |
| 300 dpi scans | 0.58 / 155 / 4.8 | 0.61 / 139 / 13 |
| Damaged xref | 0.67 / 3.2 / 1.3 | 0.72 / 1.9 / 1.4 |
| Peak process memory | 144 MB | 438 MB |

The encrypted file was not timed: the script used the wrong password. It is covered by the engine tests instead.

## Other criteria

| | PDFium | MuPDF |
|---|---|---|
| Licence | BSD-3-Clause and Apache-2.0 texts, plus bundled third-party notices | AGPL, or a paid commercial licence from Artifex |
| Selling a closed-source app | Allowed with notices | Needs the commercial licence |
| Interrupt a render | Yes, resumable (`IFSDK_PAUSE`) | Cancel through a cookie |
| Threads | One at a time per process | Per-context locking |
| Annotations, AcroForm drawing | Yes | Yes |
| XFA forms | A second build with V8, used only for these forms in a locked-in process, see ADVANCED_PDF | Yes |
| Windows DLL | 7.2 MB, already in the project | Must be built or taken from a wrapper |
| macOS, Android, iOS | Used by Chromium on macOS and Android; iOS builds exist from third parties. Not tested here | Supported by the vendor. Not tested here |

Licence sources: [MuPDF](https://mupdf.readthedocs.io/en/1.27.0/license.html), [Artifex](https://artifex.com/licensing),
[PDFium](https://pdfium.googlesource.com/pdfium/+/refs/heads/master/LICENSE). This is not legal advice.

MuPDF was 1 to 2 ms faster on simple pages, which a reader cannot notice. Other engines (Poppler: GPL; pdf.js: slower
start inside a web view; pure-Rust renderers: less complete) were ruled out on known properties and not measured.
