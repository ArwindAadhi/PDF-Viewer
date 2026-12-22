# OfflinePDF — Phase 1 Benchmark Methodology & Results

## Reference Hardware & Environment

- **Operating System:** Windows 10/11 Home Single Language 10.0 (Build 26300)
- **CPU:** Intel(R) Core(TM) i5-9400F CPU @ 2.90GHz (6 cores / 6 logical processors)
- **System RAM:** 15.95 GB
- **Storage:** Local SSD (`D:\`)
- **Flutter / Dart:** Flutter 3.50.2 (stable) / Dart 3.14.2
- **PDF Engine:** `pdfrx` 3.5.0 (`pdfrx_engine` 0.10.5) with native PDFium
- **Build Mode:** Windows x64 Release (`flutter build windows --release -t benchmark/benchmark_app.dart`)

## Methodology

1. **Fixtures:** Deterministic local PDFs generated via [pdf_fixture_generator.dart](../benchmark/pdf_fixture_generator.dart) covering all 8 required document profiles (ordinary, 1,200-page, 112.53 MB, scanned image-only, linearized, non-linearized, RC4-40 encrypted, and damaged cross-reference table).
2. **Cold Trials (5 per fixture):** Before every trial, `PageCache.clear()` is invoked and the PDF is freshly opened from disk with `useProgressiveLoading: true`, rendered at a fast initial preview (`600 px` wide, `criticalFirstPage` priority), presented to a Flutter `SchedulerBinding` frame to measure real **Time To First Page (TTFP)**, upgraded to high-resolution (`1224 px` wide), and jumped to the midpoint page to measure navigation latency.
3. **Warm Trials (5 per fixture):** Document remains open with `PageCache` populated; measures cache-hit retrieval for page 1 and the midpoint page.
4. **Statistics:** Reports median and p95 across 5 trials per fixture, plus process Resident Set Size (`ProcessInfo.currentRss`) and `PageCache` utilization.

## Recorded Windows Release Results (`2026-12-06`)

Engine one-time initialization (`PdfrxEngine.initialize`): **4.22 ms**.

| Fixture | File | Size (MB) | Pages | Cold Open (med / p95 ms) | Cold TTFP (med / p95 ms) | Cold High-Res (med / p95 ms) | Cold Page Jump (med / p95 ms) | Warm TTFP (med ms) | Warm Nav (med ms) | Process RSS (MB) | Cache Used (MB) |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Ordinary | `01_ordinary.pdf` | 0.008 | 12 | 1.03 / 1.75 | 35.63 / 224.73 | 58.45 / 243.48 | 22.37 / 93.93 | 0.001 | 0.000 | 116.85 | 3.55 |
| 1,000+ Pages | `02_large_1200p.pdf` | 0.587 | 1,200 | 1.92 / 2.05 | 24.33 / 48.15 | 32.93 / 175.88 | 58.49 / 78.69 | 0.000 | 0.032 | 128.75 | 3.55 |
| >100 MB | `03_huge_110mb.pdf` | 112.53 | 60 | 1.89 / 3.76 | 15.26 / 28.37 | 29.04 / 48.26 | 52.35 / 62.67 | 0.000 | 0.003 | 135.73 | 3.55 |
| Scanned Image-Only | `04_scanned_image_only.pdf` | 0.036 | 20 | 0.76 / 0.92 | 24.98 / 25.76 | 44.14 / 45.69 | 15.52 / 16.50 | 0.000 | 0.004 | 149.26 | 3.89 |
| Linearized | `05_linearized.pdf` | 0.020 | 40 | 1.03 / 1.18 | 7.49 / 13.15 | 15.56 / 20.74 | 4.10 / 4.27 | 0.000 | 0.001 | 147.17 | 3.55 |
| Non-Linearized | `06_non_linearized.pdf` | 0.019 | 40 | 0.99 / 1.03 | 8.61 / 10.51 | 15.78 / 17.59 | 3.90 / 4.31 | 0.000 | 0.002 | 148.36 | 3.55 |
| Password-Protected | `07_password_protected.pdf` | 0.003 | 5 | 1.26 / 1.95 | 10.03 / 11.96 | 17.03 / 19.09 | 2.59 / 2.67 | 0.000 | 0.001 | 149.60 | 3.55 |
| Damaged Xref | `08_damaged_xref.pdf` | 0.004 | 8 | 1.09 / 1.13 | 9.87 / 13.26 | 16.90 / 20.73 | 2.70 / 2.86 | 0.000 | 0.000 | 150.71 | 3.55 |

All 8 fixtures comfortably pass the **<= 1,000 ms** desktop TTFP target (median cold TTFP ranged from **7.49 ms** to **35.63 ms**; 95th percentile ranged from **10.51 ms** to **224.73 ms**). Even for the **112.53 MB** PDF, cold open took **1.89 ms** median and cold TTFP took **15.26 ms** median with **135.73 MB** total process RSS, confirming PDFium reads pages on demand without buffering the entire file in Dart heap memory.

## macOS Benchmark Status

- **Not executed:** macOS hardware and Xcode were unavailable on the Windows build host.
- Reproduce on macOS with:
  ```bash
  flutter build macos --release -t benchmark/benchmark_app.dart
  open -W build/macos/Build/Products/Release/OfflinePDF.app --args "$(pwd)/benchmark/results_macos.json"
  ```
