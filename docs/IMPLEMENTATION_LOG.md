# Implementation log

Newest first. **Resume from "Next step".** Shell setup: `cd offlinepdf && . scripts/env.sh` (Git Bash) or `. .\scripts\env.ps1`.

## Next step
Phase 4: crate `document-editor` that writes a new PDF from the original plus the edit state (pages, annotations, forms,
metadata, outline, decor, password). Then save, save as, extract, split, merge and print on top of it.

## Log
- 2026-12-29: Phases 2-3. Tauri app with tabs, reader, search, selection, split view, page edits with undo, recovery and
  library. UI suites `node tests/ui/viewer-{a,b,c}.mjs` drive the real release build (they can run at the same time).
  Saving is not there yet, so its buttons are hidden.
- 2026-12-29: Phase 1. `crates/pdf-engine`: PDFium on one prioritised thread, pausing and cancelling renders, time-budgeted
  previews, crop, text, outline, links, info. 8 tests pass (`cargo test -p pdf-engine`).
- 2026-12-29: Phase 0. Backup verified, branch `rust-rebuild`, audit, brief saved as `MASTER_PROMPT.md`.
