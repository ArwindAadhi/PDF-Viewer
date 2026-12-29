# Defect register

## Inherited requirements (defects of the old app)
Status is for the new app. "Open" means not yet covered by a test.

| # | Must not happen | Status |
|---|---|---|
| 1 | Second save writes wrong pages | PASS (`edit-a.mjs`, `document-editor` tests) |
| 2 | Extract/split ignore unsaved edits | PASS (`document-editor` tests, extract in `edit-b.mjs`) |
| 3 | Failed overwrite loses edits | PASS (`edit-b.mjs`) |
| 4 | Edited save drops the password | PASS (`edit-b.mjs`) |
| 5 | Edited save drops bookmarks | PASS (`edit-c.mjs`, `document-editor` tests) |
| 6 | Files replaced without asking | PASS (`edit-a.mjs`, `edit-b.mjs`) |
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
| 16 | Existing text in form fields was hidden behind a white box | Fixed, tested in edit-b |
| 17 | Check boxes were always reported as unticked, and dropdowns showed their code instead of their label | Fixed, tested in `document-editor` |
| 18 | Editing the contents removed web links from its entries | Fixed; no test of its own |
| 19 | A cleared check box stopped the whole document from being saved | Fixed, tested in edit-c |
| 20 | SVG drawings: joined Tamil letters were drawn on top of each other | Fixed by using the browser engine for such drawings; conversion tested, look checked by eye only |
| 21 | A crafted name tree that points at itself could hang inspecting and saving | Fixed, two Rust tests |
| 22 | Deleting repeated pages crashed the window while its dialog closed | Fixed, UI test |
| 23 | Marks in the comparison lay beside the changed words | Fixed, UI test checks the position |
