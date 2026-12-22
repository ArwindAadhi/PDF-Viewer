import 'dart:async';

import '../rendering/render_models.dart';
import 'pdf_engine.dart';

/// Document metadata/page-measurement update emitted while progressive loading
/// populates page dimensions in the background.
class PdfDocumentUpdateEvent {
  const PdfDocumentUpdateEvent({
    required this.loadedPageNumbers,
    required this.isFullyLoaded,
    this.isPageListEdit = false,
  });

  final List<int> loadedPageNumbers;
  final bool isFullyLoaded;
  final bool isPageListEdit;
}

/// Engine-agnostic handle to an open PDF document.
///
/// Implementations manage deterministic native resource lifetimes and must
/// support random-access page rendering without loading entire files into Dart
/// heap memory.
abstract interface class PdfDocumentHandle {
  /// Unique identifier for this open document session (used to scope caches).
  String get id;

  /// Original file path on disk.
  String get sourcePath;

  /// Total number of pages in the document.
  int get pageCount;

  /// Whether the PDF uses encryption.
  bool get isEncrypted;

  /// Whether [dispose] has already been called.
  bool get isDisposed;

  /// Current snapshot of page metadata.
  ///
  /// When progressive loading is active, unmeasured pages may carry estimated
  /// dimensions with [PdfPageInfo.isLoaded] == false until loaded.
  List<PdfPageInfo> get pages;

  /// Broadcast stream of progressive page measurement updates.
  Stream<PdfDocumentUpdateEvent> get updates;

  /// Ensures [pageNumber] (1-based) has accurate dimensions loaded.
  Future<PdfPageInfo> ensurePageLoaded(int pageNumber);

  /// Measures remaining unloaded pages in short non-blocking chunks starting
  /// around [startPageNumber].
  Future<void> loadPagesProgressively({
    int? startPageNumber,
    bool Function()? shouldContinue,
  });

  /// Rasterizes the requested page at [request] dimensions.
  Future<PdfRenderResult> renderPage(
    PdfRenderRequest request, {
    PdfCancellationToken? cancellationToken,
  });

  /// Loads document outline / bookmark tree when present.
  Future<List<PdfOutlineItem>> loadOutline();

  /// Loads page text and character hit-test rectangles in top-left Flutter
  /// point coordinates. Returns null if the page has no extractable text or
  /// cannot be loaded.
  Future<PdfPageTextLayout?> loadPageText(int pageNumber);

  /// Releases native document handles deterministically.
  Future<void> dispose();
}
