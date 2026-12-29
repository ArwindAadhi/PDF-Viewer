# Architecture

Tauri 2 desktop app: Rust does the work, React 19 with TypeScript draws the interface in WebView2 (part of Windows 11).

| Part | Task |
|---|---|
| `crates/pdf-engine` | PDFium, loaded at run time. One thread owns it; a queue with priorities lets visible pages pause everything else. Drawing can be cancelled and has a time budget for previews |
| `crates/document-core` | Document state, edits with undo, page ranges, search, comparison, file kinds. No I/O |
| `crates/document-editor` | Writes a new PDF from the original plus the edits (lopdf): pages, annotations, forms, text layer, passwords, smaller copies |
| `crates/document-storage` | SQLite library, full text, backup and recovery |
| `crates/conversion-core` | Converters and result checks |
| `crates/ocr-core` | Text recognition through Windows or Tesseract |
| `crates/pdf-inspect` | Fonts, attachments, signatures, PDF/A and accessibility signs |
| `src-tauri` | Commands, caches, conversion queue, printing, page layout window |
| `frontend/src` | `reader`, `home` (library, settings), `convert`, `ui`; own small store, plain CSS |

## Showing a page
1. `open_document` opens the file through a reader that never loads it whole, and reads the first page sizes.
2. The page asks `http://doc.localhost/page/...`, a protocol inside the app. Pixels go as raw pictures, not as JSON.
3. Order: memory, stored preview, engine with 70 ms budget (never an empty sheet), then the complete page.
4. Neighbouring pages follow with lower priority; requests of pages that left the screen are cancelled.
5. A file given at program start is opened and drawn while the window still loads.

## Saving
Edits live in memory and in a recovery entry. Saving builds the new file, opens and checks it with PDFium, writes it beside the
target and renames it. The original is replaced only after the user chose that. See STORAGE_ARCHITECTURE and CONVERSION_ARCHITECTURE.

## Threads
Engine thread; 16 command threads; separate threads for page pictures and page details; 2 conversion workers.

## Other systems (nothing of this was run: no Mac and no phone here)
| | macOS | Android | iOS |
|---|---|---|---|
| Interface (Tauri 2) | supported, WebKit | supported, WebView | supported, WebKit |
| PDFium library | prebuilt files exist | prebuilt files exist | static linking needed; loading at run time as done now is not allowed for shipped apps |
| File access | paths work; `read_at` for Unix is written | content addresses instead of paths: open, save and library need a new layer | same, with document pickers |
| Page pictures | `ImageDecoder` depends on the WebKit version and needs a fallback | likely works | as macOS |
| Printing | missing (Windows only) | missing | missing |
| HTML, Markdown, EPUB to PDF | missing (uses WebView2 printing) | missing | missing |
| Text recognition | Tesseract as a program, or Apple Vision (new code) | no separate programs; ML Kit or a linked Tesseract (new code) | Apple Vision (new code) |
| LibreOffice | works as a program, limits per process need new code | not possible | not possible |
| Signature check | missing (Windows CryptoAPI) | missing | missing |
| Memory | as Windows | caches must shrink to about 64 MB | same |

Windows-only code sits behind `cfg(windows)` in `print.rs`, `webprint.rs`, `office.rs`, `winocr.rs`, `signature.rs`.
Judgement: macOS is a port of medium size (printing, page layout, signatures, signing the app). Phones are feasible as a reader
with notes and page editing; they need their own layout and file layer, and most conversions would be missing.
