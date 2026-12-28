# Defect register

## Inherited requirements (defects of the old app)
Status is for the new app. "Open" means not yet covered by a test.

| # | Must not happen | Status |
|---|---|---|
| 1 | Second save writes wrong pages | Open |
| 2 | Extract/split ignore unsaved edits | Open |
| 3 | Failed overwrite loses edits | Open |
| 4 | Edited save drops the password | Open |
| 5 | Edited save drops bookmarks | Open |
| 6 | Files replaced without asking | Open |
| 7 | Zoom or panel toggle changes page | PASS (`tests/ui/viewer-a.mjs`) |
| 8 | Arrow/Home in page box turn pages | PASS (`tests/ui/viewer-a.mjs`) |
| 9 | Selection misplaced on rotated pages | PASS (`tests/ui/viewer-a.mjs`) |
| 10 | Closing with unsaved edits does not warn | PASS (`tests/ui/viewer-c.mjs`) |

## Found during this rebuild
| # | Defect | Status |
|---|---|---|
| 11 | First open of a session waited about 145 ms for Chromium's Graphite graphics backend | Fixed: `--disable-skia-graphite` |
| 12 | Leaving two-page view jumped to the right-hand page | Fixed, tested in viewer-a |
| 13 | Jumping to a page too short to fill the window reported the next page | Fixed, tested in viewer-a |
| 14 | Keys pressed in the first second or so after launch can be lost (3 of 16 fresh starts); none lost after 1.5 s | Open, minor |
| 15 | A document opened the moment the window appears takes about 220 ms to first page | Open, see PERFORMANCE_BENCHMARKS |
