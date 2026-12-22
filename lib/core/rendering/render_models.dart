import 'dart:ui' as ui;

/// Rendering quality level used to distinguish fast first-paint previews from
/// crisp steady-state page bitmaps and sidebar thumbnails.
enum RenderQualityTier {
  thumbnail,
  lowResPreview,
  highRes,
}

/// Scheduling priority ordered from highest urgency to lowest.
enum PdfRenderPriority {
  /// Immediate first visible page preview on document open.
  criticalFirstPage,

  /// Currently visible pages that have no cached image yet.
  visibleHigh,

  /// High-resolution refinement for currently visible pages after scrolling/zooming settles.
  visibleRefine,

  /// Adjacent off-screen pages prefetched for smooth scrolling.
  prefetch,

  /// Sidebar thumbnails deferred until after first-page visibility.
  thumbnail,
}

/// Engine-agnostic request describing a single page rasterization task.
class PdfRenderRequest {
  const PdfRenderRequest({
    required this.documentId,
    required this.pageNumber,
    required this.targetWidthPx,
    required this.targetHeightPx,
    required this.qualityTier,
    this.priority = PdfRenderPriority.visibleHigh,
    this.backgroundColorArgb = 0xFFFFFFFF,
    this.renderAnnotations = true,
  }) : assert(pageNumber >= 1),
       assert(targetWidthPx > 0),
       assert(targetHeightPx > 0);

  final String documentId;
  final int pageNumber;
  final int targetWidthPx;
  final int targetHeightPx;
  final RenderQualityTier qualityTier;
  final PdfRenderPriority priority;
  final int backgroundColorArgb;
  final bool renderAnnotations;

  PageRenderKey get cacheKey => PageRenderKey(
    documentId: documentId,
    pageNumber: pageNumber,
    widthPx: targetWidthPx,
    heightPx: targetHeightPx,
    qualityTier: qualityTier,
  );
}

/// Engine-agnostic rasterized page result.
class PdfRenderResult {
  const PdfRenderResult({
    required this.pageNumber,
    required this.image,
    required this.widthPx,
    required this.heightPx,
    required this.qualityTier,
    required this.renderDuration,
  });

  final int pageNumber;
  final ui.Image? image;
  final int widthPx;
  final int heightPx;
  final RenderQualityTier qualityTier;
  final Duration renderDuration;

  bool get isValid => image != null;

  int get estimatedBytes => widthPx * heightPx * 4;
}

/// Unique value key identifying a rendered page image in [PageCache].
class PageRenderKey {
  const PageRenderKey({
    required this.documentId,
    required this.pageNumber,
    required this.widthPx,
    required this.heightPx,
    required this.qualityTier,
  });

  final String documentId;
  final int pageNumber;
  final int widthPx;
  final int heightPx;
  final RenderQualityTier qualityTier;

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is PageRenderKey &&
        other.documentId == documentId &&
        other.pageNumber == pageNumber &&
        other.widthPx == widthPx &&
        other.heightPx == heightPx &&
        other.qualityTier == qualityTier;
  }

  @override
  int get hashCode =>
      Object.hash(documentId, pageNumber, widthPx, heightPx, qualityTier);

  @override
  String toString() =>
      'PageRenderKey($documentId#$pageNumber ${widthPx}x$heightPx $qualityTier)';
}
