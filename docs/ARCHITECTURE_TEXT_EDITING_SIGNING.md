# Architecture Specification: Text Editing, Annotations, and PDF Signing (Phase 4)

This document defines the offline architecture for **Basic Text Editing** and **Visual PDF Signing**, scheduled for **Phase 4** of the OfflinePDF roadmap. All editing and signing services remain strictly decoupled from the Phase 1 viewing pipeline (`PdfEngine`, `PdfRenderScheduler`, `PageCache`) so PDF opening speed (TTFP) and idle memory are unaffected.

---

## 1. Engine Feasibility Findings (`pdfrx` 3.5.0 & `pdfium_dart` 0.4.4)

Inspection of the already-bundled `pdfrx_engine` (`0.10.5`) and `pdfium_dart` (`0.4.4`) bindings confirms that **all required MVP text overlay, annotation, and visual signature operations can be implemented directly on top of PDFium without adding Rust or any third-party/GPL PDF library**:

- **Safe Document Mutation Boundary:**
  - `PdfDocument.useNativeDocumentHandle` suspends `pdfrx`'s background worker during native PDFium page mutations and passes the `FPDF_DOCUMENT` handle safely.
  - `PdfDocument.reloadPages` refreshes page proxies and invalidates affected `PageCache` entries after edits.
  - `PdfDocumentSaving.saveTo` streams the encoded PDF to a temporary file in 64 KiB chunks before atomic rename, writing a new PDF by default and preserving the original file.
- **Text Overlays & FreeText Annotations:**
  - `FPDFPageObj_NewTextObj` / `FPDFPageObj_CreateTextObj`, `FPDFText_LoadStandardFont` (Helvetica, Bold, Oblique, BoldOblique), `FPDFText_LoadFont` (embedded TTF/OTF), `FPDFText_SetText`, `FPDFPageObj_SetFillColor`, `FPDFPageObj_Transform`, `FPDFPage_InsertObject`, `FPDFPage_RemoveObject`, and `FPDFPage_GenerateContent`.
  - Standard annotations via `FPDFPage_CreateAnnot`, `FPDFAnnot_SetRect`, `FPDFAnnot_SetStringValue`, `FPDFAnnot_AppendObject`, and `FPDFAnnot_SetAP`.
- **Visible Signatures:**
  - `FPDFBitmap_Create` + `FPDFPageObj_NewImageObj` + `FPDFImageObj_SetBitmap` + `FPDFImageObj_SetMatrix` + `FPDFPage_InsertObject` + `FPDFPage_GenerateContent` (or Stamp annotation with appearance stream) embeds transparent RGBA signatures cleanly across all compliant PDF readers.

### Impact on Binary Size
Because `pdfium.dll` (`7.24 MB`) is already included in Phase 1, implementing `PdfTextEditor`, `PdfSignatureService`, and `PdfAnnotationService` via `pdfrx` + `pdfium_dart` adds **zero new native binaries**, keeping the Windows release bundle near the measured **34.23 MB** (well under the 50 MB preferred limit).

---

## 2. Basic Text Editing Design

### A. Text Overlays (Required)
- **Capabilities:** Insert text anywhere on a page; edit user-inserted text; move, resize, and reposition; adjust font size, color, bold, italic, and text alignment (left/center/right); delete; undo/redo command stack (`EditCommand` history per session); permanently commit into the PDF via `PdfTextEditor`; preserve original file via Save As by default.
- **PDF Representation:**
  - Interactive editing happens in an in-memory overlay model (`TextOverlayDraft`) rendered in Flutter on top of `PdfPageView`—zero PDFium calls until commit/save.
  - On save, `PdfTextEditor` either writes standard PDF FreeText annotations with explicit `/AP` appearance streams (when editable annotation semantics are desired) or flattens `FPDF_PAGEOBJECT` text runs into the page content stream (`FPDFPage_GenerateContent`) for universal reader rendering.

### B. Existing PDF Text Editing (Technical Assessment & Limitation)
- **Investigation:** PDFium exposes `FPDFPage_CountObjects`, `FPDFPage_GetObject`, `FPDFTextObj_GetText`, `FPDFTextObj_GetFont`, `FPDFTextObj_GetFontSize`, and `FPDFText_SetText`.
- **Why arbitrary in-place PDF text editing is unreliable:**
  1. **Subsetted Embedded Fonts:** Most PDFs embed subsetted fonts containing only the glyphs originally used on that page. Replacing a word with characters outside that subset cannot be rendered using the original font object.
  2. **Fixed Glyph Positioning (No Reflow):** PDF content streams store positioned glyph runs (`Tj` / `TJ` operators), not flowing paragraphs. Longer or shorter replacement strings collide with adjacent words or leave gaps.
  3. **Custom Encodings:** Legacy/custom encodings often fail round-trip Unicode-to-glyph mapping.
- **Design Decision:** Never claim text overlays are equivalent to arbitrary PDF text reflow. Retain **Text Overlays** as the primary reliable editing mode. If optional existing-text replacement is exposed in Phase 4, restrict in-place replacement to cases where the font supports all target glyphs (or explicitly present a cover-box + matched-font overlay fallback) and surface clear user feedback when an embedded subset font prevents exact matching.

---

## 3. Offline Visual PDF Signing Design

### Signature Creation
- **Draw:** Smooth pressure/velocity-friendly stroke capture via mouse, touch, or stylus (`CustomPainter` path -> vector + high-DPI transparent PNG raster).
- **Type:** Render user text using a bundled permissive handwriting font (e.g., SIL OFL-licensed script TTF) into a transparent PNG.
- **Import:** Load a user-selected transparent PNG from local disk (downscaled safely if oversized, preserving alpha).
- **Preview:** Live preview before placing or saving.

### Signature Placement & Editing
- Place anywhere on a page; drag to move, corner-handle resize, rotation handle, delete, and "Apply to multiple pages" (e.g., all pages, odd/even, or custom page list).
- Non-destructive draft layer until the user chooses **Save As** (default, preserving original PDF).

### Local-Only Signature Storage
- Saved signatures stored strictly inside the app's local application-support directory (`path_provider`, e.g., `<AppSupport>/OfflinePDF/signatures/<uuid>.png` + local metadata JSON).
- Users can rename or delete saved signatures at any time.
- **Zero network transmission:** Signatures and documents never leave the device.

### Cryptographic Boundary & Disclaimer
- Visual signatures (drawn, typed, or PNG) are **visual appearances only**, NOT cryptographic digital signatures, and carry no PKI/tamper-evidence guarantee. The UI must state this clearly when creating/applying a signature.
- **Future Extension Point:** `PdfSignatureService` separates `VisualSignatureProvider` from a future `CryptographicSignatureProvider` interface (`Pkcs12Signer`, `ByteRange` digest, `/Type /Sig` AcroForm widget, certificate-chain & revocation verification) without changing viewer widgets.

---

## 4. Core Phase 4 Abstractions

```dart
/// Manages non-destructive text overlay drafts, undo/redo history, and
/// permanent PDF commitment via the active PDF engine.
abstract interface class PdfTextEditor {
  bool get canUndo;
  bool get canRedo;
  void addOverlay(TextOverlayItem item);
  void updateOverlay(TextOverlayItem updated);
  void removeOverlay(String overlayId);
  void undo();
  void redo();
  Future<void> commitToDocument(PdfDocumentHandle document);
}

/// Manages local visual signature creation, device-only storage, placement,
/// and embedding into PDFs (with extension hook for future PKCS#12 signing).
abstract interface class PdfSignatureService {
  Future<List<SavedSignature>> listSavedSignatures();
  Future<SavedSignature> saveSignature(SignatureDraft draft);
  Future<void> deleteSignature(String signatureId);
  Future<void> embedVisualSignatures(
    PdfDocumentHandle document,
    List<PlacedSignature> placements,
  );
}

/// Manages standard PDF annotations (highlight, underline, ink, text notes)
/// and appearance streams independently of viewing.
abstract interface class PdfAnnotationService {
  Future<List<PdfPageAnnotation>> loadAnnotations(
    PdfDocumentHandle document,
    int pageNumber,
  );
  Future<void> applyAnnotations(
    PdfDocumentHandle document,
    List<AnnotationEdit> edits,
  );
}
```
