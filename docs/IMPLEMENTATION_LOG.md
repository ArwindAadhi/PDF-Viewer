# Implementation log

Newest first. **Resume from "Next step".** Shell setup: `cd offlinepdf && . scripts/env.sh` (Git Bash) or `. .\scripts\env.ps1`.

## Next step
Phase 9: offline proof, Windows checks (long paths, read-only, removable), CROSS_PLATFORM feasibility in ARCHITECTURE.md.
Then phase 10: NSIS installer, licences, security audit, remaining documents of Part 24, final report.

## Log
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
