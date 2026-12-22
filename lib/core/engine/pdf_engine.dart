import 'dart:ui' as ui;

import 'pdf_document_handle.dart';

/// Engine-agnostic metadata for a single PDF page.
class PdfPageInfo {
  const PdfPageInfo({
    required this.pageNumber,
    required this.widthPoints,
    required this.heightPoints,
    this.rotationDegrees = 0,
    this.isLoaded = true,
  });

  /// 1-based page number.
  final int pageNumber;

  /// Width in PDF points (1/72 inch), already accounting for page rotation.
  final double widthPoints;

  /// Height in PDF points (1/72 inch), already accounting for page rotation.
  final double heightPoints;

  /// Clockwise rotation in degrees (0, 90, 180, 270).
  final int rotationDegrees;

  /// Whether the page dictionary has been measured by the engine.
  final bool isLoaded;

  double get aspectRatio =>
      heightPoints <= 0 ? 1.0 : widthPoints / heightPoints;
}

/// Engine-agnostic outline / bookmark tree node.
class PdfOutlineItem {
  const PdfOutlineItem({
    required this.title,
    this.pageNumber,
    this.children = const [],
  });

  final String title;
  final int? pageNumber;
  final List<PdfOutlineItem> children;
}

/// Engine-agnostic text layout for a single page in top-left point coordinates
/// matching [PdfPageInfo.widthPoints] x [PdfPageInfo.heightPoints].
class PdfPageTextLayout {
  const PdfPageTextLayout({
    required this.pageNumber,
    required this.fullText,
    required this.charRects,
  });

  final int pageNumber;
  final String fullText;
  final List<ui.Rect> charRects;

  bool get isEmpty => fullText.isEmpty || charRects.isEmpty;
}

/// Information passed to [PdfPasswordCallback] when opening an encrypted PDF.
class PdfPasswordAttempt {
  const PdfPasswordAttempt({
    required this.filePath,
    required this.attemptNumber,
  });

  final String filePath;

  /// 1 on the first prompt, >1 on retries after an incorrect password.
  final int attemptNumber;

  bool get isRetry => attemptNumber > 1;
}

typedef PdfPasswordCallback =
    Future<String?> Function(PdfPasswordAttempt attempt);

/// Options controlling how a PDF file is opened.
class PdfOpenOptions {
  const PdfOpenOptions({
    this.useProgressiveLoading = true,
    this.passwordCallback,
  });

  /// Defers full-document page table measurement so page 1 opens quickly.
  final bool useProgressiveLoading;

  /// Optional callback invoked when the PDF requires a user/open password.
  final PdfPasswordCallback? passwordCallback;
}

/// Cooperative cancellation token for in-flight page render requests.
abstract interface class PdfCancellationToken {
  bool get isCanceled;
  void cancel();
}

/// Engine-agnostic abstraction over native PDF rendering backends.
///
/// Viewer widgets and schedulers depend strictly on [PdfEngine] and
/// [PdfDocumentHandle], keeping PDFium/pdfrx implementation details isolated.
abstract interface class PdfEngine {
  String get engineName;

  /// Performs one-time backend initialization.
  Future<void> initialize();

  /// Opens a local PDF file without buffering the whole file in Dart memory.
  Future<PdfDocumentHandle> openFile(
    String filePath, {
    PdfOpenOptions options = const PdfOpenOptions(),
  });

  /// Creates an engine-compatible cancellation token.
  PdfCancellationToken createCancellationToken();

  /// Tears down backend resources when the application shuts down.
  Future<void> dispose();
}
