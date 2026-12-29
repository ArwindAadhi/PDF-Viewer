# Final report, OfflinePDF 1.0.0-rc.1

1. **Architecture:** Rust and Tauri 2, React interface in WebView2. See ARCHITECTURE.md.
2. **Rust workspace:** `pdf-engine`, `document-core`, `document-editor`, `document-storage`, `conversion-core`, `ocr-core`, `pdf-inspect`, app in `src-tauri`; about 15,800 lines of Rust and 3,900 of TypeScript.
3. **Implemented features:** FEATURE_MATRIX.md.
4. **Not supported:** signing with a certificate, XFA forms, linearized output, form scripts, macOS and phones. PDF/A and accessibility checks are partial.
5. **Formats:** FORMAT_SUPPORT_MATRIX.md. PDF to Word and Excel are PARTIAL. DOC, ODT, RTF, PPT and PPTX need LibreOffice.
6. **PDF engine:** PDFium; reasons and measurements against MuPDF in RENDERING_ENGINE_EVALUATION.md.
7. **Conversion engine:** own converters, WebView2 for layout, optional LibreOffice; CONVERSION_ARCHITECTURE.md.
8. **Text recognition:** Windows engine, optional Tesseract; OCR_IMPLEMENTATION.md.
9. **Automated tests:** PASS, 77 Rust and 6 interface tests.
10. **Integration tests:** PASS, part of the 77 (conversion, saving, recognition) and of the 88 below.
11. **Tests in the real app:** PASS, 88 checks, and 3 in the installed app; QA_RESULTS.md lists what was not tested.
12. **Speed:** PERFORMANCE_BENCHMARKS.md. Target of 200 ms: PARTIAL.
13. **Cold and warm:** over 11 kinds of file, 5 runs each: cold P50 100 ms, slowest 269 ms; warm P50 86 ms, slowest 109 ms.
14. **First page:** 9 of 11 kinds under 200 ms cold. FAIL for a 300 dpi colour scan (263 ms) and an image-heavy file (210 ms). FAIL for starting the program with a file (608 to 718 ms).
15. **Memory and processor:** nothing open 6 MB, with web view 153 MB; five heavy documents 467 MB, with web view 1287 MB; idle 0.02 s of processor time in 10 s.
16. **Size:** installer 10.5 MB, installed 36.2 MB.
17. **Dependencies and licences:** PASS; DEPENDENCY_AND_LICENSES.md.
18. **Security:** no known flaws in dependencies; remaining risks in SECURITY_AUDIT.md.
19. **Known defects and limits:** DEFECT_REGISTER.md; no known critical defect.
20. **Git:** branch `rust-rebuild`, local only, not pushed; `main` is unchanged at dd0f19a. Commits in MASTER_PLAN.md.
21. **Files:** installer `release/OfflinePDF_1.0.0-rc.1_x64-setup.exe`; program `.dev/target/release/offlinepdf.exe` (keep `pdfium.dll` from `offlinepdf/src-tauri/native` beside it).
22. **Build** (Git Bash; needs Rust, Node.js and the Visual Studio C++ tools):
    `cd "/d/Arwind/PDF Viewer/offlinepdf" && . scripts/env.sh && npm ci && npx tauri build`
23. **Start:** run the installer, then "OfflinePDF" in the Start menu, or a PDF with "Open with". For development: `npx tauri dev`.
