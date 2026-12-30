# Architecture

Tauri 2 desktop app: Rust does the work, React 19 with TypeScript draws the interface in WebView2 (part of Windows 11).

| Part | Task |
|---|---|
| `crates/pdf-engine` | PDFium, loaded at run time. One thread owns it; a queue with priorities lets visible pages pause everything else. Drawing can be cancelled and has a time budget for previews |
| `crates/document-core` | Document state, edits with undo, page ranges, search, comparison, file kinds. No I/O |
| `crates/document-editor` | Writes a new PDF from the original plus the edits (lopdf): changed text (TEXT_EDITING.md), pages, annotations, forms, text layer, passwords, smaller copies |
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

## Other systems
The same Rust core and the same interface serve every system. What differs sits behind `cfg` in Rust and behind
`frontend/src/platform.ts`; a function that cannot work on a system is not shown there.

| | macOS (Apple chips) | Android (64-bit ARM, version 7 and later) | iOS |
|---|---|---|---|
| State | built and started on GitHub; opens and draws PDFs. Editing, saving, printing and conversion not tried on a Mac | app package built; not run on a phone yet | not built |
| PDFium | `libpdfium.dylib` in the app, from `scripts/get-mac-engine.sh` | `libpdfium.so` in the package | must be linked statically; loading at run time is not allowed for shipped apps |
| Files | paths, as on Windows | the system's picker; see below | the same way as Android, with document pickers |
| Page pictures | `createImageBitmap` where `ImageDecoder` is missing | as on Windows | as macOS |
| Printing | a flattened copy opens in Preview | a flattened copy goes to Android's print window | missing |
| Conversions | native ones, and those of LibreOffice if installed; no page layout of HTML, Markdown and e-books | none | none |
| Text recognition | Tesseract if installed | none | none |
| Checking signatures, signing, XFA forms, fast web view | missing | missing | missing |

### Files on Android (`phone.rs`, `Phone.kt`, `files.ts`, `phone.tsx`)
Android gives an app no paths to other people's files. The picker, "Open with" and "Share" therefore hand over copies, which
are kept in the app's private folder; from there on everything works with paths as on Windows. The file on the phone is never
changed. Results leave the app through "Share", "Save to phone" and "Print". The same file opened again continues the earlier
copy as long as that was not changed. Names from other apps are cleaned, addresses of the app itself are refused, and only
documents and temporary files can be handed out, never the library. Android backups of the app are switched off.

### Touch
One finger scrolls, two fingers zoom, a long press selects a word and can be drawn further. With a drawing tool one finger
draws and two still zoom. Menus open from the bottom, the side panel lies over the page, "back" closes one thing at a time.

### iOS
Nothing in the shared code stands against it, but building needs a Mac with Xcode and an Apple developer account. Left to do:
PDFium as a static library behind the same functions, a Swift counterpart of `Phone.kt`, and tests on a device.
