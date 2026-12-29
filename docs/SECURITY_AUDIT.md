# Security review (2026-12-29)

Own review of the code with automated checks; not an outside audit.

| Topic | Finding | Evidence |
|---|---|---|
| Known flaws in libraries | none in 614 Rust and all npm packages; 6 packages are no longer maintained (paste, rustybuzz, ttf-parser; zbus_names, zvariant and zvariant_derive are not in the Windows build) | `cargo audit`, `npm audit` |
| Network | no network library in the app; no endpoint beyond this PC in 264 looks at 60 processes during reading, editing, converting and recognition | `scripts/netwatch.ps1`. The network was not physically cut |
| Damaged PDFs | 20,357 randomly damaged files, no crash, slowest 53 ms | `cargo run --example damage` in `pdf-engine`. Small files; not a substitute for long fuzzing |
| Programs started | only Explorer, and LibreOffice and Tesseract if the user has them; fixed arguments, no shell, time limits, ended with the app | `commands.rs`, `office.rs`, `tesseract.rs` |
| Scripts in documents | never run, except in XFA forms, where they run in a process without access to files, network or programs (`xfa-form`); PDF launch actions are only counted; HTML layout has scripts and loading blocked | tests in `inspect.mjs`, `convert.mjs` |
| Links | only http, https and mailto, after a question | `open_link` |
| Commands | accepted from the main window only; content policy without remote sources | test in `convert.mjs` |
| Paths from files | attachment names are cleaned; picture keys must be 32 hex digits; zipped parts are never unpacked to disk by name | `pdf-inspect`, `edit.rs` |
| Oversized content | limits for picture size, zip parts (256 MB each, 1 GB together), table cells, files (2 GB for conversion) | constants `MAX_*` |
| Passwords | kept in memory while a document or job is open, never stored or logged; AES-256 from a library | code review |
| Overwriting | saving replaces a file only after a choice; read-only files are refused; failed saves leave the old file | `edit-a`, `edit-b`, `platform` |

## Remaining risks
- PDFium runs inside the app process without a sandbox. A flaw in it could affect the app with the user's rights. It has to be
  updated with every release.
- LibreOffice is limited in time and memory but not sandboxed, and its own network access is not blocked.
- The installer is not signed, so Windows SmartScreen will warn. A certificate costs money and was not bought.
- The library, the text index and previews are stored unencrypted in the user's profile. Pages of password-protected files get
  no stored previews.
- The Android version asks for the network permission, because the web view may need it for the app's own internal addresses.
  Whether it can be dropped has to be tried on a phone. Unencrypted connections are switched off, and the app has no network code.
- The Android package is signed with a key made here (`.dev/android/key`, not in git). Whoever has it can publish updates; if it is
  lost, a new version can only be installed after removing the old one.
- The Mac version is not signed by Apple, so macOS will warn.
- Withdrawn certificates are not noticed, because that would need the internet.
