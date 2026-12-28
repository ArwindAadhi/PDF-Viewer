# Implementation log

Newest first. **Resume from "Next step".** Shell setup: `cd offlinepdf && . scripts/env.sh` (Git Bash) or `. .\scripts\env.ps1`.

## Next step
Phase 2: Tauri shell with tabs, page protocol, SQLite storage and caches.

## Log
- 2026-12-29: Phase 1. `crates/pdf-engine`: PDFium on one prioritised thread, pausing and cancelling renders, time-budgeted
  previews, crop, text, outline, links, info. 8 tests pass (`cargo test -p pdf-engine`).
- 2026-12-29: Phase 0. Backup verified, branch `rust-rebuild`, audit, brief saved as `MASTER_PROMPT.md`.
