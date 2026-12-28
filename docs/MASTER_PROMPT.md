# MASTER PROJECT PROMPT
# OfflinePDF — Ultra-Fast Rust-Powered Document Viewer, Editor & Conversion Studio

**Execution Mode:** Fully Autonomous End-to-End Development  
**Primary Language:** Rust  
**Application Framework:** Tauri 2  
**Primary Platform:** Windows 11  
**Future Platforms:** macOS, Android and iOS  
**Project Directory:** `D:\Arwind\PDF Viewer`  
**Primary Performance Objective:** First visible PDF page in under 200 milliseconds.

---

# PART 1 — YOUR ROLE AND MISSION

Act as a principal Rust systems engineer, PDF rendering specialist, document-format conversion engineer, desktop application architect, performance optimization engineer, security engineer, UI/UX designer and QA automation engineer.

Your mission is to transform my existing Offline PDF Viewer project into a premium, professional, high-performance document application.

I do not want a basic PDF reader.

I want a complete document ecosystem that combines:

1. Ultra-fast PDF opening and rendering.
2. Professional PDF viewing and navigation.
3. Document editing and annotation.
4. Comprehensive file-format conversion.
5. Offline OCR and searchable documents.
6. Document library and file management.
7. Advanced PDF operations.
8. Batch conversion and processing.
9. Document search and indexing.
10. Offline-first privacy-focused architecture.
11. Intelligent caching and memory management.
12. High-performance Rust backend.
13. Modern premium user interface.
14. Cross-platform architecture.

The application should compete with established document readers and conversion tools in speed, functionality and usability.

**My central vision: Open a document almost instantly, read it without waiting, edit it, convert it into another format, and manage all documents in one lightweight offline application.**

Do not deliver a proposal or prototype alone.

Build the actual application, integrate all components, test the complete application, fix failures, optimize performance and deliver a runnable release candidate.

---

# PART 2 — EXISTING PROJECT AND MIGRATION

Existing project:

`D:\Arwind\PDF Viewer`

Previously identified functionality:

- Open and view PDFs.
- Offline access.
- Search within PDFs.
- Zoom in and zoom out.
- Page navigation.
- Multiple PDF tabs.

These are previously identified features, not confirmation that every feature is currently implemented.

First inspect the actual repository.

Determine:

- Existing programming languages.
- Current framework.
- Project structure.
- Existing rendering engine.
- Current UI implementation.
- Existing application features.
- File access implementation.
- Storage architecture.
- Build and packaging configuration.
- Existing dependencies.
- Existing defects.
- Current application performance.

Preserve useful existing functionality, design elements and assets where practical.

Before changing anything:

1. Inspect Git status.
2. Identify uncommitted work.
3. Create a safe backup.
4. Create an isolated development branch.
5. Document the original architecture.
6. Record the baseline build and tests.

Do not delete the original project or perform an uncontrolled greenfield rewrite.

---

# PART 3 — AUTONOMOUS EXECUTION AUTHORIZATION

I authorize you to implement the complete application described in this specification.

**Do not stop after each phase and request approval.**

The phases below are internal development milestones, not approval gates.

You must:

- Audit the repository.
- Design the architecture.
- Select suitable rendering and conversion engines.
- Implement the Rust workspace.
- Implement the application shell.
- Build the complete UI.
- Implement PDF viewing.
- Implement editing and annotation.
- Implement document conversion.
- Implement OCR.
- Implement file management.
- Implement caching and optimization.
- Integrate all components.
- Write automated tests.
- Perform application-level QA.
- Fix discovered defects.
- Repeat testing.
- Optimize performance.
- Generate the final installation package.

Use your engineering judgment for ordinary technical decisions.

When alternatives exist, evaluate them using measurable evidence and choose the best practical solution.

Do not repeatedly ask me to choose between ordinary technical alternatives.

Do not create placeholder buttons or fake functionality to make the application look complete.

Every visible control must perform its advertised function.

If a feature cannot be implemented reliably, document its limitation and implement the closest supported alternative.

## Stop only when genuinely necessary

Request owner approval only for:

- Destructive operations that could damage original user data.
- Irreversible actions.
- External charges or subscriptions.
- Creation of paid accounts.
- Mandatory credentials or external authorization.
- Decisions that permanently affect user data or security.
- An action that cannot safely be reversed.

Otherwise, continue autonomously until the complete product is built and validated.

---

# PART 4 — CORE TECHNOLOGY ARCHITECTURE

I explicitly want the document-processing engine recreated using Rust.

## Preferred stack

| Component | Technology |
|---|---|
| Application shell | Tauri 2 |
| Core language | Rust |
| PDF rendering | PDFium / MuPDF evaluation |
| PDF Rust integration | Suitable maintained Rust bindings |
| Database | SQLite |
| Async operations | Tokio where appropriate |
| Frontend | Lightweight React + TypeScript or justified alternative |
| Styling | Lightweight CSS / Tailwind |
| Local indexing | SQLite FTS5 |
| Image processing | Suitable native Rust image libraries |
| OCR | Tesseract or suitable offline engine |
| Office conversion | LibreOffice headless evaluation |
| Build | Cargo + Tauri CLI |
| Testing | Rust tests + integration tests + UI automation |

Evaluate PDFium, MuPDF and other mature PDF engines.

Compare:

- Rendering performance.
- Text extraction.
- Image handling.
- Annotation support.
- Form support.
- Document compatibility.
- Memory consumption.
- Licensing.
- Native library availability.
- Windows and macOS packaging.
- Future Android and iOS support.

Select one primary rendering engine.

Do not build a complete PDF rendering engine from scratch.

Rust should control document processing, concurrency, caching, memory management, file operations and conversion orchestration.

Use mature native libraries when they offer better functionality and reliability.

Do not assume that rewriting the application in Rust automatically makes rendering faster. Benchmark the complete pipeline.

## Rust workspace structure

Use a modular architecture similar to:

```text
offlinepdf/
│
├── Cargo.toml
├── package.json
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   └── src/
│
├── crates/
│   ├── document-core/
│   ├── pdf-engine/
│   ├── render-engine/
│   ├── document-converter/
│   ├── document-editor/
│   ├── document-search/
│   ├── document-storage/
│   ├── document-cache/
│   ├── document-ocr/
│   ├── file-manager/
│   ├── document-security/
│   ├── app-platform/
│   └── benchmark-suite/
│
├── frontend/
│   ├── src/
│   ├── components/
│   ├── pages/
│   ├── features/
│   └── styles/
│
├── assets/
├── models/
├── tests/
├── benchmarks/
├── docs/
└── README.md
```

Adapt this structure when technically justified.

Separate platform-specific functionality from the document engine.

---

# PART 5 — THE MOST IMPORTANT REQUIREMENT: FIRST PAGE UNDER 200 MS

This is the highest-priority engineering objective.

<PRIMARY OBJECTIVE>

**Display the first visible pixels of a PDF within 200 milliseconds of the user's open action, wherever technically achievable.**

Treat this as a measurable engineering target, not an unconditional promise.

A huge scanned PDF, encrypted file, complex vector document or cold system may require additional processing.

The application must prioritize perceived speed and progressive rendering.

## Rendering architecture

Implement a priority-based rendering pipeline.

### Priority 0 — First visible preview

- Open the document.
- Read only the information required for initial display.
- Obtain page dimensions.
- Render a low-resolution preview.
- Display it immediately.

### Priority 1 — First-page high-quality rendering

- Render the first page at the required display resolution.
- Replace the preview progressively.
- Avoid unnecessary visual flickering.

### Priority 2 — Adjacent pages

- Pre-render pages immediately before and after the current page.
- Prioritize the next page when the user scrolls forward.

### Priority 3 — Visible pages

- Render pages entering the viewport.
- Cancel or deprioritize pages no longer needed.

### Priority 4 — Background prefetch

- Prefetch likely next pages.
- Do not compete with visible-page rendering.

## Required optimization strategies

1. Avoid loading every page before displaying page one.
2. Use efficient file access.
3. Avoid unnecessary allocations.
4. Avoid unnecessary copies between Rust and frontend.
5. Keep rendering off the UI thread.
6. Use bounded worker pools.
7. Use asynchronous background operations where beneficial.
8. Cache decoded document resources.
9. Cache first-page previews.
10. Cache rendered page bitmaps.
11. Cache thumbnails.
12. Reuse font and image resources where safe.
13. Avoid rendering invisible pages.
14. Prioritize visible content.
15. Implement progressive rendering.
16. Implement cache invalidation.
17. Optimize scrolling.
18. Limit memory consumption.
19. Handle large files without loading them entirely into memory.
20. Profile before attempting low-level optimizations.

## Cache architecture

Implement:

- In-memory document cache.
- First-page preview cache.
- Rendered-page cache.
- Thumbnail cache.
- Metadata cache.
- Font/resource cache where appropriate.
- Persistent cache for previously opened documents.

Use LRU or another justified eviction strategy.

Implement:

- Configurable cache limits.
- Memory-aware eviction.
- Disk-space limits.
- Cache cleanup.
- File-change detection.
- Safe cache invalidation.

## Performance measurement

Measure separately:

- Application startup.
- Open-action-to-first-pixel latency.
- First-page preview completion.
- First-page full-resolution completion.
- Cold document open.
- Warm document open.
- Next-page rendering.
- Search initialization.
- Scrolling latency.
- Conversion throughput.
- Peak memory consumption.
- CPU utilization.

Report P50, P95 and P99 when sample sizes support meaningful statistics.

Test with:

1. Small text PDF.
2. 100-page PDF.
3. 500-page PDF.
4. Large scanned PDF.
5. Complex vector PDF.
6. Image-heavy PDF.
7. Encrypted PDF.
8. Malformed PDF.
9. PDF with embedded fonts.
10. PDF containing mixed page dimensions.

Use a declared reference machine and repeatable test corpus.

Do not report cached results as cold-open results.

Do not fabricate benchmark numbers.

If the 200 ms target is missed, profile and optimize the common opening path. Explain the remaining limitations.

---

# PART 6 — COMPLETE PDF VIEWER

Implement a professional PDF reading experience.

## Navigation

- Page number navigation.
- Previous page.
- Next page.
- First page.
- Last page.
- Continuous scrolling.
- Single-page mode.
- Two-page spread.
- Cover-page mode.
- Fit width.
- Fit page.
- Custom zoom.
- Zoom presets.
- Mouse-wheel zoom.
- Keyboard navigation.
- Thumbnail sidebar.
- Document outline.
- Bookmarks.
- Search-result navigation.

## Reading experience

- Light theme.
- Dark theme.
- Sepia theme.
- Custom background.
- Reading mode.
- Full-screen mode.
- Presentation mode.
- Distraction-free mode.
- Restore previous reading position.
- Remember zoom per document.
- Remember page layout per document.
- Recently opened documents.
- Recently closed documents.

## Tabs and windows

- Multiple document tabs.
- Tab reordering.
- Close current tab.
- Close other tabs.
- Close all tabs.
- Reopen closed tab.
- Drag-and-drop document opening.
- Independent zoom and page positions.
- Split-view document comparison.
- Unsaved-change confirmation.
- Keyboard shortcuts.

## Search

- Search within document.
- Case-sensitive search.
- Whole-word search.
- Next match.
- Previous match.
- Highlight all matches.
- Search-result sidebar.
- Search snippets.
- Search across indexed documents.
- Search OCR text.
- Search-result page navigation.

---

# PART 7 — PDF ANNOTATION AND EDITING

Implement a complete annotation subsystem.

## Annotation tools

- Highlight.
- Underline.
- Strikethrough.
- Freehand drawing.
- Pen.
- Highlighter.
- Eraser.
- Text annotation.
- Sticky notes.
- Rectangle.
- Ellipse.
- Arrow.
- Shapes.
- Annotation color.
- Annotation thickness.
- Annotation opacity.
- Annotation deletion.
- Undo.
- Redo.

Support saving and reopening annotations without corrupting original content.

## Page operations

- Rotate pages.
- Delete pages.
- Reorder pages.
- Insert pages.
- Extract pages.
- Duplicate pages.
- Crop pages.
- Add blank pages.
- Merge PDFs.
- Split PDFs.
- Add headers.
- Add footers.
- Add page numbers.
- Add watermarks.
- Add backgrounds.
- Edit bookmarks.
- Edit document metadata.

## Forms

- Fill PDF forms.
- Save form data.
- Clear form fields.
- Support appropriate interactive form fields.
- Handle supported AcroForms and XFA limitations honestly.

## Signatures

- Draw and place visual signatures.
- Save signature assets securely.
- Support digital-signature fields where the rendering engine permits.
- Evaluate cryptographic digital signature verification separately.

Never claim that a drawn signature is a cryptographic digital signature.

## Document preservation

Preserve original documents by default.

Save modified documents as new files unless the user explicitly chooses to overwrite.

Implement safe writes, temporary files and atomic replacement where appropriate.

---

# PART 8 — DOCUMENT CONVERSION STUDIO

This is one of the application's most important product features.

Create a dedicated conversion center.

## Conversion interface

Provide:

- Source file selection.
- Source format detection.
- Destination format selection.
- Conversion settings.
- Quality selection.
- Page selection.
- DPI selection.
- Output folder selection.
- Batch conversion.
- Queue management.
- Progress indicators.
- Cancellation.
- Error reporting.
- Conversion history.
- Open output location.

Support multiple simultaneous conversion jobs with resource limits.

## Supported format matrix

Evaluate and implement the following.

| Format | Import | Export / Conversion |
|---|---|---|
| PDF | Yes | PDF, JPG, PNG, WebP, TIFF, TXT, HTML |
| DOCX | Yes | PDF, HTML, TXT |
| DOC | Where supported | PDF, DOCX, TXT |
| XLSX | Yes | PDF, CSV, HTML |
| XLS | Where supported | PDF, XLSX, CSV |
| PPTX | Yes | PDF, images |
| PPT | Where supported | PDF |
| TXT | Yes | PDF, HTML, TXT |
| RTF | Yes | PDF, DOCX, TXT |
| ODT | Yes | PDF, DOCX, TXT |
| ODS | Yes | PDF, XLSX, CSV |
| ODP | Yes | PDF, images |
| JPG/JPEG | Yes | PDF, PNG, WebP |
| PNG | Yes | PDF, JPG, WebP |
| WebP | Yes | PDF, PNG, JPG |
| TIFF | Yes | PDF, PNG, JPG |
| BMP | Yes | PDF, PNG, JPG |
| SVG | Yes | PDF, PNG |
| EPUB | Evaluate | PDF, TXT |
| HTML | Yes | PDF |
| Markdown | Yes | PDF, HTML, TXT |

This table defines desired product coverage, not automatic confirmation that every conversion is technically supported.

For each format distinguish:

1. File recognition.
2. Import support.
3. Content extraction.
4. Layout-preserving conversion.
5. Export support.
6. Batch support.
7. Known limitations.

Do not mark a format fully supported just because a file extension is recognized or a blank output file is generated.

## PDF conversions

- PDF to JPG.
- PDF to PNG.
- PDF to WebP.
- PDF to TIFF.
- PDF to TXT.
- PDF to HTML.
- PDF to searchable PDF.
- PDF to DOCX where feasible.
- PDF to XLSX for supported table extraction.
- PDF pages to separate image files.
- Images to PDF.
- Multiple images to one PDF.
- Multiple PDFs to one PDF.

## Image conversions

- Quality control.
- DPI control.
- Resolution control.
- Compression.
- Transparency handling.
- Color profile handling.
- Batch image conversion.
- Page range selection.

## Office conversion engine

Evaluate LibreOffice headless as a local conversion engine.

It may be used for:

- DOCX to PDF.
- XLSX to PDF.
- PPTX to PDF.
- ODT to PDF.
- ODS to PDF.
- ODP to PDF.
- Supported cross-format conversions.

Evaluate alternatives when they offer better reliability or smaller installation size.

Requirements:

- Offline operation.
- No automatic uploads.
- Safe subprocess execution.
- Controlled temporary directories.
- Timeout and cancellation.
- Process isolation.
- Output validation.
- Clear installation and packaging documentation.

Do not silently depend on an externally installed application without checking its availability.

---

# PART 9 — OCR AND SEARCHABLE DOCUMENTS

Implement offline OCR.

Evaluate Tesseract or another suitable local OCR engine.

## OCR features

- Recognize scanned PDF pages.
- Detect text regions.
- Support multiple languages through installed language packs.
- Extract text.
- Extract tables where practical.
- Create searchable PDFs.
- Show OCR progress.
- Allow cancellation.
- Preserve page order.
- Support batch OCR.
- Allow page-range OCR.

## OCR model management

- Keep models local.
- Do not automatically download models without user approval.
- Show installed language packs.
- Allow users to choose languages.
- Document model sizes and licenses.
- Support optional installation of additional language packs.

## OCR quality

Test:

- Clean scans.
- Low-resolution scans.
- Rotated pages.
- Multi-column layouts.
- Tables.
- Mixed images and text.
- Different supported languages.

Do not claim perfect table extraction or layout preservation.

---

# PART 10 — DOCUMENT LIBRARY AND FILE MANAGER

Create a complete integrated document library.

## Library features

- Open file.
- Import file.
- Drag and drop.
- Recent files.
- Favorites.
- Pinned documents.
- Collections.
- Folders.
- Tags.
- Rename.
- Move.
- Copy.
- Delete.
- Duplicate detection.
- File details.
- File size.
- Page count.
- Created date.
- Modified date.
- Last opened date.
- Thumbnail.
- Sorting.
- Filtering.
- Grid view.
- List view.
- Multi-select.
- Batch operations.
- Batch conversion.

## File-type categories

- PDF documents.
- Word documents.
- Spreadsheets.
- Presentations.
- Text documents.
- Images.
- EPUB and ebooks.
- Other supported formats.

Allow filtering by file extension, category and conversion capability.

Never silently modify original files.

## File handling

Use Rust filesystem operations.

Handle:

- File permissions.
- Missing files.
- Moved files.
- Renamed files.
- Duplicate filenames.
- Large documents.
- Read-only documents.
- Removable drives.
- Network paths where supported.

Implement document identity tracking and file-change detection.

---

# PART 11 — ADVANCED PDF FEATURES

Evaluate and implement where technically supported:

- Password-protected PDF opening.
- PDF encryption.
- PDF decryption after password authorization.
- Permission inspection.
- Embedded file inspection.
- Embedded file extraction.
- Font inspection.
- Link navigation.
- External link safety.
- PDF/A validation.
- PDF compression.
- PDF optimization.
- Linearized PDF generation.
- Page size detection.
- Print support.
- Document comparison.
- Duplicate page detection.
- Digital signature verification.
- Accessibility structure inspection.
- Metadata editing.
- PDF integrity checking.

Use established cryptographic libraries.

Never implement cryptography from scratch.

Do not bypass document restrictions or encryption protections without appropriate authorization.

---

# PART 12 — OFFLINE-FIRST AND PRIVACY

The application must work without internet connectivity.

Mandatory offline functionality:

- PDF opening.
- PDF viewing.
- Zoom.
- Navigation.
- Search.
- Annotations.
- Editing.
- Page manipulation.
- Document management.
- File conversion.
- OCR.
- Cache management.
- Reading-position restoration.

Requirements:

- No mandatory cloud account.
- No mandatory sign-in.
- No automatic document upload.
- No cloud conversion.
- No remote rendering.
- No document-content telemetry.
- No unnecessary network permissions.
- No background network activity without an explicit purpose.

All imported documents remain on the user's device.

Optional online functionality, if ever added, must be explicit and disabled by default.

---

# PART 13 — DATABASE, STORAGE AND RECOVERY

Use SQLite for document metadata and indexing.

Evaluate SQLite FTS5 for full-text indexing.

Implement:

- Document metadata.
- Document identity.
- File location.
- Reading position.
- Last opened date.
- Bookmarks.
- Annotations metadata.
- Thumbnail metadata.
- Search index.
- Conversion history.
- Favorites.
- Collections.
- Tags.
- Application settings.

## Recovery

Implement:

- Safe database migrations.
- Atomic writes.
- Crash recovery.
- Temporary-file cleanup.
- Cache invalidation.
- Corruption detection.
- Backup and restore where appropriate.
- Storage usage reporting.

Never delete original user documents during cache cleanup.

Avoid unlimited cache growth.

---

# PART 14 — PREMIUM UI/UX

Create a premium, modern, professional interface.

The application should feel fast, minimal and polished.

Avoid excessive animations, unnecessary gradients and heavy UI dependencies.

## Main navigation

1. Home.
2. Recent.
3. All Documents.
4. Favorites.
5. Collections.
6. Conversion Studio.
7. Settings.

## Home screen

Include:

- Continue Reading.
- Recently Opened.
- Pinned Documents.
- Quick Actions.
- Open Document.
- Import Documents.
- Convert File.
- Recent Conversions.

## Document reader

Include:

- Main reading canvas.
- Page thumbnail sidebar.
- Page navigation.
- Zoom controls.
- Search panel.
- Annotation toolbar.
- Document tabs.
- Outline/bookmarks panel.
- Reading mode.
- Full-screen mode.

## Conversion Studio

Include:

- Drag-and-drop source area.
- Supported format list.
- Source format detection.
- Destination selector.
- Conversion settings.
- Quality controls.
- Output folder.
- Batch queue.
- Progress.
- Cancellation.
- Conversion history.

## UI quality requirements

- Responsive layouts.
- Keyboard shortcuts.
- Accessibility.
- Focus indicators.
- Screen-reader semantics.
- Consistent spacing.
- Clear empty states.
- Helpful error messages.
- High-contrast mode.
- Dark mode.
- Light mode.
- Reduced-motion support.

All visible controls must be functional.

---

# PART 15 — CROSS-PLATFORM STRATEGY

Initial platform priority:

1. Windows 11.
2. macOS.

Future targets:

3. Android.
4. iOS.

Build platform abstraction layers.

Do not assume desktop native dependencies automatically work on mobile.

For each platform separately verify:

- PDF engine availability.
- Native library packaging.
- Rendering compatibility.
- File access.
- Storage permissions.
- Memory limitations.
- Conversion engine availability.
- OCR support.
- Installation size.

Do not sacrifice desktop performance to claim premature mobile compatibility.

---

# PART 16 — APPLICATION SIZE AND DEPENDENCY MANAGEMENT

Target:

- Base application ideally below 50 MB.
- Initial installation ideally below 100 MB.

These are engineering targets, not reasons to sacrifice correctness or security.

Measure:

- Base application size.
- Native PDF engine size.
- Conversion engine size.
- OCR engine size.
- Model sizes.
- Installed application size.
- Runtime memory.

Keep optional OCR language packs and heavy conversion engines independently installable where practical.

## D: drive preference

All project-related installations and files should be stored on D: whenever technically supported.

Preferred location:

`D:\Arwind\PDF Viewer`

Use D: for:

- Rust toolchain project caches.
- Cargo registry.
- Cargo Git cache.
- Build artifacts.
- Node dependencies.
- SDKs.
- OCR models.
- Conversion engines.
- Temporary document-processing files.
- Benchmarks.
- Test documents.

Inspect existing installations before installing duplicates.

Check disk space.

Before installing anything, explain unavoidable Windows/system-managed dependencies that must reside on C:.

Do not change global Windows environment settings unnecessarily.

Do not create paid subscriptions or incur external charges.

---

# PART 17 — SECURITY ENGINEERING

Treat all imported files as untrusted.

Implement:

- Content-signature file validation.
- Safe PDF parsing.
- Malformed document handling.
- Resource limits.
- ZIP-bomb protection.
- Path traversal prevention.
- Temporary-file isolation.
- Safe external-link handling.
- Password handling without logging secrets.
- Process timeouts.
- Controlled subprocess execution.
- No arbitrary command execution from document content.
- Dependency auditing.
- License auditing.

Never silently overwrite original documents.

Use safe temporary directories.

Validate converted outputs before declaring success.

---

# PART 18 — TESTING AND QUALITY ENGINEERING

Build a complete automated test suite.

## Rust unit tests

Test:

- Document opening.
- Metadata extraction.
- Rendering.
- Page navigation.
- Zoom.
- Search.
- Annotations.
- Page extraction.
- Merge.
- Split.
- Conversion.
- OCR.
- Encryption handling.
- Cache behavior.
- Cache eviction.
- File validation.
- Recovery.
- Error handling.

## Integration tests

Test:

- Frontend to Rust communication.
- Document opening workflow.
- Rendering pipeline.
- Annotation saving and reopening.
- Conversion workflows.
- Search indexing.
- OCR output.
- Document library.
- File-system interactions.
- Application shutdown.
- Recovery after failures.

## Frontend tests

Test:

- Navigation.
- Tabs.
- Toolbar actions.
- Search panel.
- Reader interactions.
- Conversion settings.
- Progress indicators.
- Error messages.
- Keyboard shortcuts.
- Responsive layout.

## Real application testing

Launch the actual desktop application.

Exercise complete workflows.

Do not rely only on unit tests or browser component previews.

Use available desktop automation and browser automation tools.

## Test corpus

Create or obtain legitimate local test documents covering:

- Small PDFs.
- Large PDFs.
- Scanned PDFs.
- Image-heavy PDFs.
- Vector PDFs.
- Encrypted PDFs.
- Corrupt PDFs.
- Office documents.
- Spreadsheets.
- Presentations.
- Images.
- EPUB files.
- HTML files.
- Multilingual documents.

Use synthetic test documents where licensing or availability is a concern.

---

# PART 19 — AUTONOMOUS BUILD-TEST-FIX LOOP

This instruction is mandatory.

Work continuously.

For every logical implementation milestone:

1. Implement the feature.
2. Format Rust code.
3. Run Cargo checks.
4. Run Rust unit tests.
5. Run integration tests.
6. Run frontend tests.
7. Run TypeScript checks where applicable.
8. Build the application.
9. Launch the actual application.
10. Exercise the feature.
11. Inspect logs and errors.
12. Identify failures.
13. Fix failures.
14. Rerun affected tests.
15. Run regression tests.
16. Update documentation.
17. Commit the completed milestone.

Do not accumulate untested code until the end.

After integrating major subsystems, test the complete application.

If a test fails:

- Investigate the root cause.
- Fix the actual problem.
- Do not disable the test simply to obtain a passing result.
- Do not suppress errors without justification.
- Rerun the test.
- Verify that the fix does not break existing functionality.

Continue until all executable acceptance tests pass.

---

# PART 20 — AUTONOMOUS UI AND WORKFLOW QA

Use available tools to test the actual application.

Verify:

### Opening and reading
- Launch application.
- Open a PDF.
- Display first page.
- Navigate pages.
- Zoom.
- Scroll.
- Switch tabs.
- Reopen recently closed documents.

### Search
- Search text.
- Navigate matches.
- Search scanned documents after OCR.
- Search across indexed documents.

### Editing
- Add annotations.
- Edit annotations.
- Undo.
- Redo.
- Save.
- Close.
- Reopen.
- Verify annotation persistence.

### Conversion
- Import supported file.
- Select destination format.
- Configure settings.
- Convert.
- Open output.
- Validate content.
- Test batch conversion.
- Test cancellation.
- Test error handling.

### Document management
- Import.
- Rename.
- Move.
- Copy.
- Favorite.
- Tag.
- Delete with confirmation.
- Restore where supported.

### Offline
- Disconnect network.
- Open document.
- Read.
- Search.
- Annotate.
- Convert.
- Save.
- Reopen.

Check:

- Broken navigation.
- Blank pages.
- Rendering artifacts.
- Frozen UI.
- Incorrect page counts.
- Lost annotations.
- Conversion corruption.
- Missing fonts.
- Memory leaks.
- Crashes.
- Incorrect file modifications.

---

# PART 21 — CONVERSION QUALITY ACCEPTANCE

Test each advertised format using actual sample documents.

Validate:

- Text preservation.
- Images.
- Tables.
- Fonts.
- Page count.
- Layout.
- Formatting.
- Metadata where applicable.
- Output file integrity.
- Reopening in a suitable application.

Use round-trip tests where meaningful.

For example:

DOCX → PDF → DOCX

XLSX → PDF → XLSX

PPTX → PDF → PPTX

PDF → PNG → PDF

Do not expect all round trips to preserve the original layout perfectly.

Document the differences and limitations.

Maintain:

`FORMAT_SUPPORT_MATRIX.md`

A format must not be marked fully supported until actual test evidence exists.

---

# PART 22 — PERFORMANCE OPTIMIZATION

Profile the complete application.

Optimize:

- Startup.
- File opening.
- First-page rendering.
- Page scrolling.
- Cache lookup.
- Memory allocation.
- Search indexing.
- Conversion.
- OCR.
- Database operations.
- UI communication.

Measure performance before and after each significant optimization.

Avoid premature micro-optimization.

The main priority remains:

**First visible PDF page under 200 ms on declared reference hardware, with honest cold and warm measurements.**

If not achievable for every document, optimize common cases and document the reasons.

---

# PART 23 — DEVELOPMENT PHASES

These phases are execution milestones, not approval gates.

Do not stop to ask for permission between them.

## Phase 0 — Existing Project Audit

Inspect the existing project.

Document:

- Architecture.
- Existing functionality.
- Missing functionality.
- Rendering engine.
- Dependencies.
- Build process.
- Defects.
- Migration risks.

Create a safe backup and isolated branch.

## Phase 1 — Rust Architecture and Rendering Proof

Evaluate PDFium and MuPDF.

Build a Rust rendering prototype.

Prove:

- PDF opening.
- Metadata extraction.
- First-page rendering.
- Preview rendering.
- First-visible-pixel measurement.
- Memory behavior.

Select the rendering architecture based on actual evidence.

## Phase 2 — Application Foundation

Implement:

- Tauri shell.
- Rust workspace.
- PDF engine.
- File access.
- First-page rendering.
- Document tabs.
- Basic navigation.
- SQLite storage.
- Cache.

## Phase 3 — Complete Viewer

Implement all viewing, reading, navigation, search and bookmarking functionality.

## Phase 4 — Editing and Annotation

Implement annotation tools and page manipulation.

## Phase 5 — Conversion Studio

Implement supported file imports, exports, batch conversions and conversion history.

## Phase 6 — OCR and Advanced Features

Implement OCR, searchable PDFs, encryption-related functionality, signatures and advanced document operations.

## Phase 7 — Document Library

Implement document management, metadata, indexing, favorites, collections and file operations.

## Phase 8 — Performance Optimization

Profile and optimize the entire application.

Complete performance benchmarks.

## Phase 9 — Cross-Platform QA

Test Windows first and macOS where the environment permits.

Prepare mobile technical feasibility documentation.

## Phase 10 — Release Preparation

Generate installers, document licenses, perform security review and prepare the final release candidate.

Continue autonomously through all phases.

---

# PART 24 — REQUIRED PROJECT DOCUMENTATION

Maintain the following files throughout development:

```text
docs/
├── MASTER_PLAN.md
├── PROJECT_AUDIT.md
├── ARCHITECTURE.md
├── FEATURE_MATRIX.md
├── FORMAT_SUPPORT_MATRIX.md
├── RENDERING_ENGINE_EVALUATION.md
├── PERFORMANCE_BENCHMARKS.md
├── SECURITY_AUDIT.md
├── DEPENDENCY_AND_LICENSES.md
├── CONVERSION_ARCHITECTURE.md
├── OCR_IMPLEMENTATION.md
├── STORAGE_ARCHITECTURE.md
├── API_REFERENCE.md
├── QA_RESULTS.md
├── DEFECT_REGISTER.md
├── IMPLEMENTATION_LOG.md
└── RELEASE_CHECKLIST.md
```

Update documentation after meaningful implementation milestones.

Do not leave documentation describing functionality that has not actually been implemented.

---

# PART 25 — DEFINITION OF DONE

The application is not complete just because it compiles.

The final product must meet the following requirements.

### Application

- Complete Rust-powered application.
- Working Tauri integration.
- Professional UI.
- Runnable desktop executable.
- Installation package.
- Clear launch instructions.

### PDF viewer

- Open and render PDFs.
- Fast first-page display.
- Navigation.
- Zoom.
- Search.
- Multiple tabs.
- Bookmarks.
- Reading-position restoration.

### Editing

- Annotation tools.
- Page operations.
- Save and reopen.
- Safe original-file preservation.

### Conversion

- Supported formats implemented.
- Conversion quality validated.
- Batch processing.
- Cancellation.
- Error reporting.
- Format support matrix.

### OCR

- Offline OCR.
- Searchable PDFs.
- Text extraction.
- Language-pack documentation.

### Document library

- Recent files.
- Favorites.
- Collections.
- Tags.
- Search.
- Sorting.
- Filtering.
- File operations.

### Performance

- Benchmark report.
- First-visible-pixel latency.
- Cold and warm measurements.
- Memory report.
- Conversion throughput.

### Quality

- Rust tests pass.
- Frontend tests pass.
- Integration tests pass.
- Actual application workflows tested.
- No known critical defects.
- No fabricated test results.

### Security

- Dependency audit.
- License audit.
- File validation.
- Safe file operations.
- No unnecessary network activity.

### Delivery

- Complete source code.
- Working application.
- Installer.
- Documentation.
- Build instructions.
- Known limitations.
- Test evidence.

---

# PART 26 — FINAL DELIVERY REPORT

At the end, provide a detailed report containing:

1. Project architecture.
2. Rust workspace structure.
3. Implemented features.
4. Remaining unsupported features.
5. File-format support matrix.
6. PDF rendering engine and justification.
7. Conversion engine and justification.
8. OCR implementation.
9. Automated test results.
10. Integration test results.
11. Real application QA results.
12. Performance benchmark report.
13. Cold-open and warm-open measurements.
14. First-page rendering measurements.
15. Memory and CPU measurements.
16. Installation size.
17. Dependency and licensing report.
18. Security audit.
19. Known defects and limitations.
20. Git branch and commit information.
21. Final executable/installer location.
22. Exact build instructions.
23. Exact launch instructions.

Use these statuses accurately:

- PASS: Test actually executed and passed.
- FAIL: Test actually executed and failed.
- BLOCKED: Test could not execute because of an environmental limitation.
- NOT IMPLEMENTED: Functionality is not present.
- PARTIAL: Functionality exists but has limitations.

Never claim a blocked test passed.

Never claim a feature works just because a button exists.

Never fabricate benchmarks.

---

# PART 27 — FINAL AUTONOMOUS EXECUTION INSTRUCTION

Start immediately.

First inspect:

`D:\Arwind\PDF Viewer`

Then create the backup and isolated development branch.

Continue directly into implementation.

Do not stop after producing an audit report.

Do not stop after creating a prototype.

Do not stop after building the UI.

Do not stop after the first successful compilation.

Implement the entire product.

Integrate every subsystem.

Test actual workflows.

Find failures.

Fix failures.

Run regression tests.

Optimize the rendering pipeline.

Verify conversion output.

Verify offline functionality.

Generate the final application package.

Do not repeatedly ask me for approval between development phases.

Use your engineering judgment and continue autonomously.

Only request my approval when an action is destructive, irreversible, creates external charges, requires credentials or involves a genuinely consequential owner decision.

**ULTIMATE PRODUCT VISION**

Build a premium, lightweight, Rust-powered, offline-first document application that opens PDFs almost instantly, displays the first page in under 200 milliseconds wherever achievable, supports professional reading and editing, converts documents between common formats, performs offline OCR, manages an entire document library and remains secure, reliable and exceptionally fast.

**Do not merely plan this application. Build it, test it, fix it, optimize it and deliver the working product.**
