# Implementation log

Newest first. **Resume from "Next step".** Shell setup: `cd offlinepdf && . scripts/env.sh` (Git Bash) or `. .\scripts\env.ps1`.

## Next step
Phase 5: conversion studio (Part 8 and 21 of the brief). Crate `conversion-core`, queue in `src-tauri`, screen `Convert`.

## Log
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
