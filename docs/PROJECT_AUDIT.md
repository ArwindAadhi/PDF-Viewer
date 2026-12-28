# Project audit (2026-12-29)

## What was here

| Item | Finding |
|---|---|
| App | "OfflinePDF" 1.0.0, Flutter 3.50.2 / Dart 3.14.2, Riverpod |
| PDF engine | PDFium 158.0.8125.0 through `pdfrx` 3.5.0 |
| Platforms | Windows (built), macOS (source only, never compiled here) |
| Storage | `SharedPreferences`: 15 recent files, last page, theme, sidebar width |
| Tests | 24 unit/widget and 2 integration tests, by its README; not re-run (Flutter is not installed on this PC) |
| Git | one commit `dd0f19a` on `main`, clean tree, remote `ArwindAadhi/PDF-Viewer` |
| Size | 34.6 MB release folder, by its README |

Layers: `lib/core` (engine, editor, rendering, storage), `lib/features` (viewer, tools), `lib/ui`.

## Working features
Continuous and single-page viewing, thumbnails, outline, zoom and fit, password prompt, text selection and copy,
recent files, light/dark, rotate, delete, reorder, merge, split, extract, save as, overwrite.

## Missing although listed in the brief as earlier features
Text search and multiple tabs.

## Defects in the old app (from the review that preceded this work)
Each is a requirement for the new app; tests are tracked in `DEFECT_REGISTER.md`.

1. A second save after page edits writes the wrong pages.
2. Extract and split read the file on disk, not the edited view.
3. A failed overwrite closes the document and loses the edits without a message.
4. Saving an edited encrypted PDF silently drops the password.
5. Saving an edited PDF drops its bookmarks.
6. Save and merge replace existing files without asking.
7. Zooming or opening a side panel jumps to another page.
8. Arrow and Home keys in the page box turn pages.
9. Text selection is misplaced on rotated pages.
10. Closing the window with unsaved edits does not warn (from reading the code only).

## Migration risks
- The two apps share no code; only PDFium, the test fixtures and the design intent carry over.
- PDFium is single-threaded, so responsiveness depends on job priorities and pausing.
- Settings in the old app's `SharedPreferences` are not imported.

## Safety
- Backup: `D:\Arwind\PDF-Viewer-Backup-2026-12-29` (`repo.bundle`, a full `working-tree` copy, and `restore-test`,
  a clone made from the bundle whose HEAD matches `dd0f19a`).
- Work happens on branch `rust-rebuild`; `main` and the Flutter sources are untouched.
- Caches, build output and temp files live in `.dev/` on D: (git-ignored). Already on C: and reused:
  Rust 1.100.1, Node 26, VS 2019 Build Tools, Windows SDK, WebView2 runtime.
