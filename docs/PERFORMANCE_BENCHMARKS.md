# Performance benchmarks

Machine: i5-9400F (6 cores), 16 GB RAM, SATA SSD, Windows 11, WebView2 159. Release build, real app window. Measured 2026-12-29.
"First picture" is from the open call until two frames after something of the page is on screen; "complete page" until the page
is fully drawn. Target: first picture under 200 ms. With five runs, P95 is simply the slowest run; P99 would mean nothing.

## Opening a document in a running app (`node tests/ui/bench.mjs open 5`)
Cold: the app has never seen the file and it was taken out of the Windows file cache (`scripts/evict.py`; checked: reading the
110 MB file takes 247 ms instead of 44 ms). Warm: the same file opened again.

| File | Cold: first picture P50 / P95 | Cold: complete P50 | Warm: first picture P50 / P95 | Under 200 ms cold |
|---|---|---|---|---|
| small text | 97 / 99 ms | 97 ms | 90 / 101 ms | yes |
| 100 pages | 95 / 111 ms | 95 ms | 99 / 109 ms | yes |
| 500 pages | 100 / 102 ms | 100 ms | 94 / 104 ms | yes |
| large scan 300 dpi | 263 / 269 ms | 263 ms | 43 / 52 ms | **no** |
| 110 MB | 111 / 132 ms | 111 ms | 102 / 107 ms | yes |
| complex vector | 183 / 184 ms | 664 ms | 45 / 74 ms | yes |
| image-heavy | 210 / 211 ms | 470 ms | 49 / 54 ms | **no** |
| encrypted | 78 / 109 ms | 75 ms | 77 / 84 ms | yes |
| damaged table | 85 / 104 ms | 85 ms | 86 / 98 ms | yes |
| embedded fonts | 99 / 105 ms | 99 ms | 103 / 105 ms | yes |
| mixed sizes | 69 / 85 ms | 69 ms | 68 / 74 ms | yes |

Why two kinds miss when cold: PDFium has to unpack whole pictures before anything can be shown. The scan is one 2480 x 3509
colour JPEG; the engine alone needs about 160 ms for it. Another JPEG decoder was tried and would save about 25 ms.
When opened again they show a stored preview. The vector file first shows a partly drawn page.
Encrypted files are timed from pressing Enter in the password box.

**Correction:** before 2026-12-29 an empty sheet could count as the first picture of large scans (198 to 209 ms in early runs).
The engine now never returns an empty preview, so these numbers are about real content.

## Starting the program with a file (6 runs each)
| | P50 | Slowest |
|---|---|---|
| New profile, until the first page | 718 ms | 789 ms |
| Used profile, until the first page | 608 ms | 700 ms |

This misses 200 ms by far: about 340 to 450 ms pass before WebView2 runs the first line of the interface. The file is already
opened and drawn in that time (`App::open_early`). For the text file this made no measurable difference; for the vector file the
first page came about 100 ms sooner and for the scan about 80 ms (5 runs each). Other browser switches gave no clear gain.
Not measured: the first start after switching the PC on.

First document of a session, 11_text_100p, 8 runs: 140 ms median 1.5 s after start; 214 ms median (133 to 256) at the very moment
the window is ready, which misses the target.

## Version 1.0.0-rc.2 compared
Same runs with the release build of rc.2, 5 rounds: first picture over all files cold P50 103 ms (rc.1: 100), slowest 272 ms (269);
warm P50 90 ms (86), slowest 142 ms (109). Scan cold 263 ms, image-heavy 202 ms; these two still miss 200 ms. Start with a file:
761 ms with a new profile, 632 ms with a used one (718 and 608). The differences are within what these runs vary.
The tables above and the memory numbers below are from rc.1. The Android and Mac versions were not measured.

## Use
| | Result |
|---|---|
| Next page, already prepared | under one frame (40 pages) |
| Scrolling 500 pages for 6 s | 601 frames, P50 10 ms, slowest 20 ms, none over 33 ms |
| Search through 500 pages | 0.9 s (one run) |
| Idle CPU over 10 s | 0.02 s |
| Library with 3000 files | added in 4.0 and 8.8 s (two runs), list 0.9 s, search 0.05 to 0.09 s |
| Text recognition, 2 pages | 1.3 s (one run) |

## Memory (private bytes)
| | App | With web view |
|---|---|---|
| Nothing open | 6 MB | 153 MB |
| 500 pages open | 18 MB | 240 MB |
| After scrolling for 6 s | 183 MB | 953 MB |
| Five heavy documents, 12 pages each looked at | 467 MB | 1287 MB |

The app part is bounded by the picture cache (256 MB, setting) plus the engine, and falls to about 16 MB when all is closed.
The web view keeps freed memory for a while: in eight rounds through five heavy documents its page process rose from 330 to
about 670 MB and its graphics process stayed near 500 MB.

## Found and fixed while measuring
| Problem | Before | After |
|---|---|---|
| Every page picture stayed in the web view's main process (`Response.blob()`) | 1.6 GB after five rounds, never freed | 30 MB |
| Commands waited behind page details after fast scrolling; closing a document did nothing for seconds | no answer in 4 s | under 300 ms with 60 requests waiting |
| Adding 3000 files | 20.9 s | 4.0 to 8.8 s |
| Packing the stored preview delayed the page | scan 299 ms | 263 ms |

Not measured: conversion throughput as a series, percentiles for scrolling on other graphics cards.

## Version 1.0.0-rc.3 compared
Release build, 3 rounds: first picture over all files cold P50 99 ms, slowest 258 ms; warm P50 84 ms, slowest 113 ms. Start with a file, 4
runs: P50 755 ms with a new profile, 557 ms with a used one. No slower than rc.2. Changing text: a page is read in 1 to 80 ms, a change takes
1 to 200 ms; the list of installed fonts (about 1.6 s) is made in the background when the tool is chosen.
