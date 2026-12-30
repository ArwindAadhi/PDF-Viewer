# Implementation log

Newest first. **Resume from "Next step".** Shell setup: `cd offlinepdf && . scripts/env.sh` (Git Bash) or `. .\scripts\env.ps1`.

## Next step
Release candidate 1.0.0-rc.3 for Windows (local commits, not pushed; Android and Mac packages are still rc.2). Open: the Android package on a real phone, more of the Mac version, and RELEASE_CHECKLIST.md.

## Log
- 2026-12-30: Text that is already in a PDF can be changed in place (TEXT_EDITING.md). Tried with about 70 PDFs of other projects and over
  2,000 changes, 6 new Rust tests that compare pages pixel by pixel, new suite `edit-text.mjs`. Defect 30 fixed. UI tests now wait until a
  page is ready (`data-ready`) instead of a fixed time. zbus and zvariant raised because of new advisories; no build of ours contains them.
- 2026-12-29: Second Mac run (`mac-build-2`, 5 minutes) passed: 8 PDFs opened and drawn, 31 unit tests.
- 2026-12-29: First Mac run on GitHub (`mac-build-1`, 4 minutes): app and dmg built, app started, no PDF opened. Cause:
  `FPDF_RenderPage` exists only in the Windows library, and the loader wants every function. The same fault was in the first
  Android package. Fixed; `scripts/check-engine.py` now checks each library while building. New suite `webkit.mjs`.
- 2026-12-29: Mac. `scripts/get-mac-engine.sh`, `tauri.macos.conf.json`, `tests/mac-launch.sh`, `.github/workflows/mac.yml` (starts only
  by hand or with a tag `mac-build-*`, one run is up to 30 minutes). Checked here with `cargo check` for `aarch64-apple-darwin`.
- 2026-12-29: Android. `src-tauri/src/phone.rs`, `gen/android/.../Phone.kt`, `frontend/src/{platform,files,phone}`, suite `phone.mjs`.
  Build: `bash scripts/android-build.sh`; tools and signing key are in `.dev/android` (`android-env.sh`, `android-key.sh`).
  Lesson: look at `git status` after building with stand-in files; an empty `libpdfium.dylib` got into a commit.
- 2026-12-29: XFA forms. `crates/xfa-form` (helper process and its AppContainer), `document-editor/src/xfa.rs` (data back into
  the file), `src-tauri/src/xfa.rs`, `reader/XfaView.tsx`, suite `xfa.mjs`, sample made by `tests/xfa/make.py`. The engine is not
  in git: run `scripts/get-xfa-engine.sh` once. Lesson: a lock taken in the head of `while let` lasts for the whole loop body.
- 2026-12-29: Signing with a certificate. `document-editor/src/sign.rs` adds the signature at the end of the file, `pdf-sign`
  talks to Windows cryptography, commands in `src-tauri/src/sign.rs`, dialog `reader/sign.tsx`, suite `sign.mjs`.
  While testing (`OFFLINEPDF_DATA` set) the app never opens the certificate store of the Windows user.
- 2026-12-29: Fast web view copies through qpdf (`conversion-core/src/linear.rs`, supervised by `tool.rs`, binaries in
  `src-tauri/native/qpdf` from the official release `qpdf-12.4.4-msvc64.zip`, SHA-256 1923ff28…cdad). Suite `web.mjs`.
- 2026-12-29: Phases 9 and 10. Suites `platform.mjs`, `installed.mjs`, scripts `netwatch.ps1`, `test-installer.ps1`, `licenses.py`,
  damaged-file run (`pdf-engine/examples/damage.rs`), installer with "Open with" entry, all documents of Part 24, FINAL_REPORT.
- 2026-12-29: Phase 8 done, see PERFORMANCE_BENCHMARKS. Leak and starved commands fixed. `tests/ui/bench.mjs start|open|use`.
  Run the library suite on its own: next to the others it overloads the PC and time-based checks fail.
- 2026-12-29: Phase 7 done: filters by folder, extension and target format; files moved by other programs keep their entry;
  missing files can be found by hand; restore of backups; paging for long lists. Suite `tests/ui/library.mjs`.
- 2026-12-29: Phase 6, second part, engine side only: `pdf-inspect` (fonts, attachments, structure, PDF/A basic checks,
  signatures), `document-core/compare.rs`, `document-editor/shrink.rs`, commands in `src-tauri/src/inspect.rs`.
  Crafted name trees that point at themselves could hang reading and saving; both fixed with tests.
  Screens in `frontend/src/reader/inspect.tsx`, suite `tests/ui/inspect.mjs`. Phase 6 is done, see ADVANCED_PDF.md.
  Lesson: `waitForFunction` with an async condition returns at once; poll from the test instead.
- 2026-12-29: Phase 6, first part: OCR (`ocr-core`), searchable PDFs, OCR options in the Conversion Studio. Tests need
  `scripts/get-tesseract.sh` once (needs 7-Zip).
- 2026-12-29: Phase 5. `conversion-core`, queue `convert.rs`, page layout `webprint.rs`, Conversion Studio screen. See
  CONVERSION_ARCHITECTURE and FORMAT_SUPPORT_MATRIX. Tests need `scripts/get-libreoffice.ps1` and `scripts/make-samples.mjs`
  once. Do not run the UI suites while the LibreOffice tests run: the PC is overloaded and checks time out.
- 2026-12-29: Phase 4. `document-editor` writes a new PDF from the original plus the edits; `src-tauri/src/save.rs` checks
  it in the engine, then replaces files atomically. Save, save as, extract, split, merge, print (`print.rs`), forms, crop,
  decorations, contents, properties, signature pictures. UI suites `edit-a`, `edit-b`, `edit-c`.
  Run any suites with `bash scripts/ui.sh edit-a viewer-b ...` (uses the fast `quick` build profile).
  Known limits: a changed file loses its digital signatures (the app asks first); XFA-only forms cannot be filled in;
  form scripts are not run; deleting pages drops the accessibility structure; header, footer and watermark become page
  content once saved; undo history starts over after saving; if another program rewrites the open file in place, edits
  can no longer be saved. Paper printing was not tested (no printer here), only "Microsoft Print to PDF".
- 2026-12-29: Phases 2-3. Tauri app with tabs, reader, search, selection, split view, page edits with undo, recovery and
  library. UI suites `node tests/ui/viewer-{a,b,c}.mjs` drive the real release build (they can run at the same time).
  Saving is not there yet, so its buttons are hidden.
- 2026-12-29: Phase 1. `crates/pdf-engine`: PDFium on one prioritised thread, pausing and cancelling renders, time-budgeted
  previews, crop, text, outline, links, info. 8 tests pass (`cargo test -p pdf-engine`).
- 2026-12-29: Phase 0. Backup verified, branch `rust-rebuild`, audit, brief saved as `MASTER_PROMPT.md`.
