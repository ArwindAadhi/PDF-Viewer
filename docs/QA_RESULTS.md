# Test results (2026-12-30, version 1.0.0-rc.3 for Windows)

| Test | Result |
|---|---|
| Rust: `cargo test --workspace` | PASS, 109 of 109 |
| Interface units: `npx vitest run` | PASS, 6 of 6 |
| Types, lint, format: `tsc`, `cargo clippy`, `cargo fmt --check` | PASS, no findings |
| Running app: `scripts/ui.sh` and `convert.mjs` | PASS, 117 of 117, and 11 of 11 for the phone screens |
| Installed app: `scripts/test-installer.ps1` | PASS: install, install again, start, edit, save a copy, search, remove |
| Known flaws and licences: `cargo audit`, `npm audit`, `cargo deny` | PASS |

Checks per suite: edit-a 7, edit-b 11, edit-c 7, inspect 6, viewer-a 9, viewer-b 11, viewer-c 10, library 5, platform 9, convert 13, sign 6, web 3, xfa 4, edit-text 16;
phone 11 (the Windows app with a phone-sized window, real touch events and simulated answers of the Android functions).
The Android package itself was checked for signature, content, 16 KB alignment and all engine functions, not started.
On a Mac with macOS 15 at GitHub (`mac-build-2`): PASS for signature of the package, 8 of 8 PDFs opened (one through Finder's way),
pages drawn (also seen in two screenshots), and 31 unit tests. The first run (`mac-build-1`) had failed: no PDF opened, see DEFECT_REGISTER.
The interface in WebKit, the browser engine of Macs (`webkit.mjs`): 4 of 4, with the Windows app answering in the background.
The suites drive the real app with its own data folder. Most use the faster `quick` build of the same code; the installer test
uses the shipped program. Correction: an earlier report named 78 app checks when there were 72.

## Not tested
| What | Why |
|---|---|
| BLOCKED: printing on paper | no printer here |
| BLOCKED: the Android package on a phone | no phone connected; an emulator needs virtualization, which is off |
| macOS beyond opening and drawing | only what `mac.yml` checks was run, see below |
| Smart cards, the real Windows certificate store, Adobe Reader, official XFA forms | not available, or the owner's own |
| Network physically cut | would have stopped other programs; connections were watched instead |
| Real documents of the owner | only made-up files were used, so unusual real files may show new problems |
| First start after switching the PC on, other graphics cards, touch and pen | not available or not done |
| Dropping files from Explorer, real USB drives | not automated |
| Screen reader | names of controls exist and are used by the tests; no reader program was run |
| Installing on a PC without WebView2 or for another user | not done |

## Known unsteady behaviour of the tests
Run at most four suites at the same time and the library suite alone. Eight at once overload this PC; time-based checks then fail.
