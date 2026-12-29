# OfflinePDF

Offline document viewer, editor, converter and library for Windows 11, written in Rust with Tauri 2. The program is in
[`offlinepdf/`](offlinepdf). Start with [docs/FINAL_REPORT.md](docs/FINAL_REPORT.md): features, limits, measurements, build and start.

Everything below describes the **earlier Flutter app**, whose source is still in this folder.

---

# OfflinePDF (Flutter)

**OfflinePDF** is a lightweight, fast, strictly offline-first PDF viewer built with Flutter, Dart, and native PDFium (via `pdfrx`).

> **Core philosophy:** Performance > Reliability > Simplicity > Features.

---

## Features

### Phase 1 — Core PDF Viewer
- **Fast First-Page Display:** Opens documents progressively (`useProgressiveLoading: true`), renders a fast screen-appropriate preview (`lowResPreview`) immediately at highest scheduler priority, displays page 1, and only then upgrades to crisp high resolution (`highRes`) and starts background thumbnails, outline extraction, and lazy page-table measurement.
- **Zero Full-File Heap Loading:** Opens files directly via PDFium native random-access I/O (`FPDF_LoadDocument`) without reading entire PDFs into Dart memory.
- **Bounded LRU Page Cache:** Conservative **48 MiB** default budget with ref-counted image leasing (`retain` / `release`), automatic eviction, per-page/document invalidation, and OS memory-pressure trimming (`didHaveMemoryPressure`).
- **Desktop File Handling:**
  - Native file picker (`Ctrl+O` / `Cmd+O`).
  - Desktop drag-and-drop (`desktop_drop`, including macOS security-scoped bookmark handling).
  - OS file association launch arguments on Windows and `openFiles` handler on macOS.
  - Password prompt dialog with retry feedback for encrypted PDFs.
  - Graceful typed error handling for missing, empty, invalid, or corrupted PDFs (plus PDFium xref recovery).
- **Viewing & Navigation:**
  - Continuous vertical scrolling (O(1) page-offset jumping via `ListView.builder` + `itemExtentBuilder`) and single-page viewing mode.
  - Zoom in/out, `Ctrl + Mouse Wheel` zoom, trackpad/pinch zoom, Fit Width (`Ctrl+0`), Fit Page (`Ctrl+1`).
  - Page input jump, Previous/Next/Home/End navigation, collapsible & resizable sidebar (`Pages` thumbnails + `Outline` bookmarks).
  - Lazy text selection (`loadStructuredText` loaded only on pointer interaction) and `Ctrl+C` / context-menu copying.
  - Recent documents list and last-page-per-document restoration stored locally in `SharedPreferences`.
  - Dark and light themes.
  - Toggleable performance diagnostics overlay (`Ctrl+Shift+P`) showing doc open time, first-page render & TTFP, high-res time, page navigation latency, active resolution, cache MB/hits/misses/evictions, and process RSS.

### Phase 2 — Page Manipulation
- **Page Editing (`PdfEditor` / `PdfrxEditor`):** Rotate pages (90° CW, 90° CCW, 180°), delete pages (guarding at least 1 remaining page), and reorder pages via drag-and-drop or Up/Down controls inside the collapsible **Page Tools** panel (`Ctrl+T`).
- **Document Operations:** Merge multiple PDFs in custom order, split by page ranges (e.g., `1-3, 4-6` or `1-2, 5; 3-4`), split every *N* pages, and extract selected pages to a new PDF.
- **Safe Saving:** Streams output in 64 KiB chunks (`PdfDocumentSaving.saveTo`) through a temporary sibling file before atomic rename. **Save As New PDF** (`Ctrl+S`) preserves the original by default; **Overwrite Original** requires explicit confirmation and safely closes/replaces/reopens the active handle.

---

## Supported Platforms

| Platform | Phase | Status |
|---|---|---|
| Windows (x64 Desktop) | Phase 1 | Implemented, tested, benchmarked, release-built |
| macOS (Desktop) | Phase 1 | Implemented (runner/Info.plist/entitlements/file association); compilation & benchmarks pending macOS host |
| Android | Phase 5 | Planned |
| iOS | Phase 6 | Planned |

---

## Architecture

Viewer widgets depend strictly on engine-agnostic abstractions (`PdfEngine`, `PdfDocumentHandle`, `PdfRenderScheduler`, `PageCache`) with PDFium/pdfrx isolated behind `PdfrxEngine`.

```text
lib/
  core/
    editor/
      pdf_editor.dart            # PdfEditor abstraction, PageRangeParser, PdfRotationDelta
      pdfrx_editor.dart          # PdfrxEditor (merge, split, rotate, delete, reorder, extract, safe save)
    engine/
      pdf_engine.dart            # PdfEngine, PdfPageInfo, PdfOutlineItem, PdfPageTextLayout
      pdf_document_handle.dart   # PdfDocumentHandle abstraction
      pdfrx_engine.dart          # PdfrxEngine & PdfrxDocumentHandle (PDFium backend)
    errors/
      pdf_errors.dart            # Typed PdfFailure hierarchy (including PdfEditFailure)
    rendering/
      render_models.dart         # PdfRenderRequest, PdfRenderResult, PageRenderKey, tiers/priorities
      page_cache.dart            # Bounded 48 MiB LRU PageCache with ref-counted CachedPageImage
      render_scheduler.dart      # Priority queue, request coalescing, first-page gate, cancellation
      first_page_metrics.dart    # Stopwatch-based TTFP & navigation latency tracker
    storage/
      app_preferences.dart       # Offline SharedPreferences (recents, last page, theme, sidebar width)
  features/
    tools/
      domain/page_tools_state.dart
      presentation/
        page_tools_controller.dart
        page_tools_panel.dart    # Right-side Page Tools panel (selection, rotate, delete, reorder, save)
        merge_split_dialogs.dart # Merge, Split, Save As destination, and Overwrite confirmation dialogs
    viewer/
      data/pdf_repository.dart
      domain/viewer_state.dart
      presentation/
        viewer_controller.dart   # Riverpod Notifier managing lifecycle & progressive rendering
        pdf_page_view.dart       # Progressive low-res -> high-res page canvas + text selection
        pdf_viewport.dart        # Continuous & single-page viewport, zoom, prefetching
  ui/
    desktop/desktop_shell.dart   # Drag-and-drop, keyboard shortcuts, resizable sidebar, context menu
    theme/app_theme.dart
    widgets/
      toolbar.dart
      sidebar_panel.dart
      password_dialog.dart
      performance_panel.dart
      empty_state_view.dart
  main.dart
```

---

## Dependencies & Licensing

All direct dependencies use permissive OSI-approved licenses. No GPL/AGPL, MuPDF, or proprietary SDKs are used.

| Package | Version | Purpose | License |
|---|---|---|---|
| `material_ui` | `1.13.0` | Material Design UI widgets | BSD-3-Clause |
| `pdfrx` | `3.5.0` | PDF rendering engine (`pdfrx_engine` + PDFium) | MIT |
| `flutter_riverpod` | `3.5.0` | State management | MIT |
| `file_picker` | `13.6.0` | Native OS file selection | MIT |
| `path_provider` | `2.1.6` | Platform cache directory lookup | BSD-3-Clause |
| `shared_preferences` | `2.5.6` | Offline local preferences & recent files | BSD-3-Clause |
| `desktop_drop` | `0.8.4` | Desktop drag-and-drop file handling | Apache-2.0 |

*(Note: `pdfrx` bundles prebuilt Google/Chromium PDFium binaries, BSD-3-Clause.)*

---

## Offline Guarantees

- **Zero network requests at runtime:** Document opening uses `PdfDocument.openFile` exclusively (`openUri` is never used).
- **No analytics, telemetry, ads, accounts, or crash reporting services.**
- **macOS App Sandbox:** `DebugProfile.entitlements` and `Release.entitlements` omit `com.apple.security.network.client` and enable `com.apple.security.files.user-selected.read-only`.
- **Preferences & recents:** Stored strictly on local disk via `SharedPreferences`.

---

## Development Setup & Build Instructions

### Prerequisites
- Flutter `3.50.2` (Dart `3.14.2`) or compatible stable release
- **Windows:** Visual Studio 2019/2022 Build Tools with Desktop C++ workload and Windows 10/11 SDK
- **macOS:** Xcode + CocoaPods (must be built on macOS)

### Run Locally
```bash
flutter pub get
flutter run -d windows
# or on macOS:
flutter run -d macos
```

### Release Builds
```bash
# Windows x64 Release (with symbol splitting & obfuscation)
flutter build windows --release --split-debug-info=build/debug_info --obfuscate

# macOS Release (run on macOS host)
flutter build macos --release --split-debug-info=build/debug_info --obfuscate
```

---

## Testing

```bash
# Static analysis
flutter analyze

# Unit + Widget tests (includes real native PDFium engine tests on Windows)
flutter test -r expanded

# Windows Desktop Integration tests
flutter test -d windows -r expanded integration_test/pdf_viewer_integration_test.dart
```

**Executed on Windows (all passing):**
- `flutter analyze`: 0 issues.
- `flutter test`: 24/24 unit & widget tests passed (`app_preferences_and_errors_test.dart`, `page_cache_test.dart`, `render_scheduler_test.dart`, `pdfrx_engine_real_test.dart`, `pdfrx_editor_test.dart`, `viewer_ui_test.dart`, `page_tools_ui_test.dart`).
- `flutter test -d windows integration_test/pdf_viewer_integration_test.dart`: 2/2 end-to-end integration tests passed (Phase 1 viewing/TTFP/error/encryption + Phase 2 rotate/delete/reorder/save-as/overwrite/merge/split/extract).
- **Not executed:** macOS integration tests (no macOS/Xcode host available).

---

## Measured Release Build Sizes

### Windows x64 (`build\windows\x64\runner\Release`)

- **Phase 2 total distributable folder size:** **34.62 MB** (`36,298,100 bytes`) — `+0.39 MB` over Phase 1 (`34.23 MB` / `35,892,320 bytes`), within the 50 MB preferred maximum (zero new native DLLs; Flutter Windows runtime + PDFium account for ~27.6 MB).
- Largest components:
  - `flutter_windows.dll`: `20.35 MB` (`21,332,992 bytes`)
  - `pdfium.dll`: `7.24 MB` (`7,586,816 bytes`)
  - `data\app.so` (AOT compiled Dart): `5.33 MB` (`5,587,928 bytes`)
  - `data\icudtl.dat`: `0.82 MB` (`864,880 bytes`)
  - `data\flutter_assets\NOTICES.Z`: `0.11 MB` (`111,251 bytes`)
  - Plugins (`pdfrx_pdfium_gate.dll`, `url_launcher_windows_plugin.dll`, `desktop_drop_plugin.dll`): `0.25 MB` combined
  - `offline_pdf.exe`: `0.08 MB` (`80,896 bytes`)
  - Tree-shaken `MaterialIcons-Regular.otf`: `0.004 MB` (`3,836 bytes`)

### macOS
- **Not measured:** Requires a macOS host with Xcode (`flutter build macos --release`).

---

## Measured Benchmark Results (Windows x64 Release)

Reference hardware: **Intel Core i5-9400F @ 2.90GHz (6 cores), 15.95 GB RAM, Windows 10/11 Build 26300, local SSD**.
Full methodology and p95 breakdown in [docs/BENCHMARKS.md](docs/BENCHMARKS.md).

| Document Profile | Size (MB) | Pages | Cold Open (med ms) | Cold TTFP (med ms) | Cold High-Res (med ms) | Cold Page Jump (med ms) | Warm TTFP (med ms) | RSS (MB) | Target (<= 1,000 ms) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| Ordinary (`01_ordinary.pdf`) | 0.008 | 12 | 1.03 | 35.63 | 58.45 | 22.37 | 0.001 | 116.85 | Pass |
| 1,000+ Pages (`02_large_1200p.pdf`) | 0.587 | 1,200 | 1.92 | 24.33 | 32.93 | 58.49 | 0.000 | 128.75 | Pass |
| >100 MB (`03_huge_110mb.pdf`) | 112.53 | 60 | 1.89 | 15.26 | 29.04 | 52.35 | 0.000 | 135.73 | Pass |
| Scanned Image-Only (`04_scanned_image_only.pdf`) | 0.036 | 20 | 0.76 | 24.98 | 44.14 | 15.52 | 0.000 | 149.26 | Pass |
| Linearized (`05_linearized.pdf`) | 0.020 | 40 | 1.03 | 7.49 | 15.56 | 4.10 | 0.000 | 147.17 | Pass |
| Non-Linearized (`06_non_linearized.pdf`) | 0.019 | 40 | 0.99 | 8.61 | 15.78 | 3.90 | 0.000 | 148.36 | Pass |
| Password-Protected (`07_password_protected.pdf`) | 0.003 | 5 | 1.26 | 10.03 | 17.03 | 2.59 | 0.000 | 149.60 | Pass |
| Damaged Xref (`08_damaged_xref.pdf`) | 0.004 | 8 | 1.09 | 9.87 | 16.90 | 2.70 | 0.000 | 150.71 | Pass |

*Note: Targets (e.g., 500 ms ordinary / 1,000 ms large desktop TTFP) are distinct from measured results reported above.*

---

## Known Limitations (Phase 1)

- macOS binary compilation, signing/notarization, and macOS benchmarks could not be executed on the Windows host.
- Windows `.pdf` registry file-association installer (NSIS/MSIX) is not packaged yet; launching `offline_pdf.exe <path.pdf>` from Explorer "Open With" or CLI works directly.
- Text selection operates per page (`loadStructuredText`) without cross-page drag selection or search highlighting yet (scheduled for Phase 3).
- `desktop_drop` `0.8.4` is pinned (instead of `0.9.2`) due to `cross_file ^0.3.5+4` constraint shared with `file_picker 13.6.0`.

---

## Roadmap

- **Phase 1:** Desktop PDF viewer and first-page performance *(completed for Windows; macOS build pending macOS host)*.
- **Phase 2:** Basic page manipulation *(completed for Windows; macOS build pending macOS host)*.
- **Phase 2:** Basic page manipulation (merge, split, rotate, delete, reorder, extract, safe Save As).
- **Phase 3:** Search, thumbnails and navigation (full-text search, highlighted results, polish for dark mode & preferences).
- **Phase 4:** Text editing, annotations and signing (text overlays with undo/redo, annotations, offline drawn/typed/PNG visual signing; see [docs/ARCHITECTURE_TEXT_EDITING_SIGNING.md](docs/ARCHITECTURE_TEXT_EDITING_SIGNING.md)).
- **Phase 5:** Image conversion, compression and password tools (JPG/PNG <-> PDF, password add/remove, downsampling/optimization).
- **Phase 6:** Android (SAF, share intents, per-ABI APKs, AAB, no `INTERNET` permission).
- **Phase 7:** iOS (Files app, share sheet, PDFium vs CoreGraphics evaluation).
