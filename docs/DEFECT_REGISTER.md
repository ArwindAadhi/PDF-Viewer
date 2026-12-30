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
| 24 | Every page picture stayed in memory of the web view's main process (1.6 GB after five rounds of scrolling) | Fixed: pictures are decoded directly instead of through a blob; UI test |
| 25 | After fast scrolling through complex pages no command was answered for seconds, so documents did not close | Fixed: page details have their own threads and are skipped for pages that fly past; UI test |
| 26 | The first picture of a large scan could be an empty sheet, which also made its measured time too good | Fixed, Rust test |
| 27 | Edits sent in quick succession could in principle arrive in another order | Fixed: they are sent one after the other; found by reading, never seen happening |
| 28 | Adding 3000 files took 21 s | Fixed: index and parallel reading, 4 to 9 s alone |
| 29 | Mac and Android: the PDF engine refused to load, so no PDF could be opened (a Windows-only printing function was required) | Fixed and passed on a Mac; on Android checked in the library file only. Found by the first Mac run |
| 30 | Password-protected files whose password data is in the trailer (as MuPDF writes them) could not be saved with their password, signed or inspected | Fixed, Rust tests |
