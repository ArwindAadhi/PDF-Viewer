# Features

PASS: used in the running app by an automated check, or tested in Rust where noted. PARTIAL: works with limits.
BLOCKED: could not be tested here. Conversions: FORMAT_SUPPORT_MATRIX. PDF extras: ADVANCED_PDF.

| Area | Feature | Status |
|---|---|---|
| Reading | Page box, first, last, next, previous, keyboard; continuous, single page, two pages, cover | PASS |
| | Fit width and page, zoom steps, own zoom; position, zoom and layout remembered per file | PASS |
| | Thumbnails, contents, bookmarks, links | PASS |
| | Light, dark, sepia, own background; reading mode, presentation, full screen | PASS |
| | Tabs: move, close, close others, reopen closed, restored after a restart | PASS |
| | Two documents side by side, turning together | PASS |
| | Dropping files onto the window | PARTIAL: built, but a real drop from Explorer was not tested |
| Search | In the document: case, whole word, all matches marked, list with text around the match | PASS |
| | In all indexed documents of the library, also in recognised scans | PASS; index is started by the user |
| Notes | Highlight, underline, strike out, pen, marker, eraser, text, note, rectangle, ellipse, line, arrow; color, width, opacity | PASS |
| | Undo, redo, edit saved notes again, recover unsaved edits after a crash | PASS |
| Text of the PDF | Change, add and delete words in place, in the font, size, colour and direction of the PDF; paragraphs wrap again | PASS on Windows, see TEXT_EDITING.md for limits |
| | Letters the PDF's font lacks: same font from Windows, otherwise the closest one with a note | PASS |
| | Text from right to left, vertical text, scans | refused with a message |
| Pages | Rotate, delete, move, duplicate, blank page, insert, extract, crop, merge, split | PASS |
| | Header, footer, page numbers, watermark, background | PASS |
| | Edit contents and document properties | PASS |
| Forms | Fill in, clear, save | PASS; form scripts are not run |
| | XFA forms | PASS for filling in, calculations, added rows, saving and reopening with synthetic forms and PDFium samples; official forms and Adobe Reader NOT TESTED. Sending and printing from the form do nothing |
| Signatures | Draw, import, place, reuse a picture of a signature | PASS |
| | Check digital signatures | PASS; without the internet, so withdrawn certificates are not noticed |
| | Sign with a certificate | PASS with synthetic certificates; smart cards, USB tokens, the real Windows store and Adobe Reader NOT TESTED |
| Protection | Open, set, change and remove passwords (AES-256), limits | PASS |
| Conversion | Queue, several files, stop, try again, history | PASS |
| Text recognition | Windows (languages installed in Windows, here English); Tesseract if installed | PASS on synthetic scans; handwriting and photos not tested |
| Library | Recent, favorites, pinned, collections, tags, folders; sort, filter, grid and list; rename, move, copy, Recycle Bin; duplicates | PASS |
| | Moved, renamed, missing and read-only files; network path | PASS |
| | Removable drives | PARTIAL: built, not tested with a real drive |
| Storage | Migrations, damage check, backup, restore, cache limits, usage | PASS |
| Printing | Printer, range, copies, edits | PASS to a PDF printer; BLOCKED on paper (no printer here) |
| Offline | Everything above without the internet | PASS by watching connections; the network was not cut |
| Fast web view (linearized) copy | | PASS |
| PDF/A and accessibility | | PARTIAL: signs only, no certification |
| Android | Open, share, save to the phone, read, search, notes, page editing, touch | PARTIAL: package built and signed; its screens pass 11 checks in the Windows app with touch and a phone-sized window, with the phone's own functions simulated |
| | On a real phone | BLOCKED: no phone connected, no emulator possible here |
| | Conversion, text recognition, certificate signing, checking signatures, XFA, fast web view | NOT IMPLEMENTED on the phone and not shown there |
| macOS | | PARTIAL: on a Mac at GitHub it opened 8 test PDFs, one of them the way Finder does, and drew their pages. Editing, saving, printing and conversion were not tried on a Mac |
| iPhone | | NOT IMPLEMENTED; see ARCHITECTURE |
