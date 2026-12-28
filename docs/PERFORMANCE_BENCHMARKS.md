# Performance benchmarks

Machine: i5-9400F, 16 GB RAM, Windows 11, WebView2 159, project on a local D: drive. Release build, real app window.
"First page" is from the open call until two frames after the page is drawn. Target: under 200 ms.

## First page, first document of a session (new profile each run, file already in the Windows cache)
| When | File | Runs | Values (ms) | Median |
|---|---|---|---|---|
| 1.5 s after the window is ready | 11_text_100p | 8 | 130 137 133 128 133 139 132 137 | 133 |
| at once when the window is ready | 11_text_100p | 8 | 139 196 226 251 220 241 192 191 | 220 (misses the target) |

Repeat: `node tests/ui/first-open.mjs 8 1500` and `node tests/ui/first-open.mjs 8 0`.

## Graphics backend (6 alternating runs each, first document of a session)
Default Graphite 260-271 ms, `--disable-skia-graphite` 115-126 ms. Later documents were the same, about 80-102 ms.

Not measured yet: files outside the Windows cache, memory, CPU, throughput, percentiles.
