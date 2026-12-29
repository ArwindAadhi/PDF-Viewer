# Test results (2026-12-29, version 1.0.0-rc.1)

| Test | Result |
|---|---|
| Rust: `cargo test --workspace` | PASS, 77 of 77 |
| Interface units: `npx vitest run` | PASS, 6 of 6 |
| Types, lint, format: `tsc`, `cargo clippy`, `cargo fmt --check` | PASS, no findings |
| Running app: `scripts/ui.sh` and `convert.mjs` | PASS, 88 of 88 |
| Installed app: `scripts/test-installer.ps1` | PASS: install, install again, start, edit, save a copy, search, remove |
| Known flaws and licences: `cargo audit`, `npm audit`, `cargo deny` | PASS |

Checks per suite: edit-a 7, edit-b 11, edit-c 7, inspect 6, viewer-a 9, viewer-b 11, viewer-c 10, library 5, platform 9, convert 13.
The suites drive the real app with its own data folder. Most use the faster `quick` build of the same code; the installer test
uses the shipped program. Correction: an earlier report named 78 app checks when there were 72.

## Not tested
| What | Why |
|---|---|
| BLOCKED: printing on paper | no printer here |
| BLOCKED: macOS, phones | no such device here |
| Network physically cut | would have stopped other programs; connections were watched instead |
| Real documents of the owner | only made-up files were used, so unusual real files may show new problems |
| First start after switching the PC on, other graphics cards, touch and pen | not available or not done |
| Dropping files from Explorer, real USB drives | not automated |
| Screen reader | names of controls exist and are used by the tests; no reader program was run |
| Installing on a PC without WebView2 or for another user | not done |

## Known unsteady behaviour of the tests
Run at most four suites at the same time and the library suite alone. Eight at once overload this PC; time-based checks then fail.
