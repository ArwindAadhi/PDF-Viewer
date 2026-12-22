import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../core/engine/pdf_document_handle.dart';
import '../../../core/engine/pdf_engine.dart';
import '../../../core/rendering/page_cache.dart';
import '../../../core/rendering/render_models.dart';
import '../domain/viewer_state.dart';
import 'viewer_controller.dart';

/// Displays a single PDF page with progressive low-res -> high-res rendering,
/// safe ref-counted [PageCache] leasing, and lazy text selection.
class PdfPageView extends ConsumerStatefulWidget {
  const PdfPageView({
    super.key,
    required this.document,
    required this.pageInfo,
    required this.displayWidth,
    required this.displayHeight,
    required this.devicePixelRatio,
    required this.isInitialTargetPage,
    this.documentRevision = 0,
    this.isVisible = true,
    this.enableTextSelection = true,
  });

  final PdfDocumentHandle document;
  final PdfPageInfo pageInfo;
  final double displayWidth;
  final double displayHeight;
  final double devicePixelRatio;
  final bool isInitialTargetPage;
  final int documentRevision;
  final bool isVisible;
  final bool enableTextSelection;

  @override
  ConsumerState<PdfPageView> createState() => _PdfPageViewState();
}

class _PdfPageViewState extends ConsumerState<PdfPageView> {
  CachedPageImage? _leasedImage;
  Timer? _highResDebounce;
  bool _reportedFirstPaint = false;
  PageRenderKey? _inFlightKey;

  PdfPageTextLayout? _textLayout;
  bool _loadingText = false;
  int? _selectionAnchor;

  @override
  void initState() {
    super.initState();
    _syncFromCacheAndSchedule(immediate: true);
  }

  @override
  void didUpdateWidget(covariant PdfPageView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final sizeChanged =
        (oldWidget.displayWidth - widget.displayWidth).abs() > 1.0 ||
        (oldWidget.displayHeight - widget.displayHeight).abs() > 1.0 ||
        (oldWidget.devicePixelRatio - widget.devicePixelRatio).abs() > 0.05;
    final docChanged = oldWidget.document.id != widget.document.id;
    final pageChanged =
        oldWidget.pageInfo.pageNumber != widget.pageInfo.pageNumber ||
        oldWidget.pageInfo.rotationDegrees != widget.pageInfo.rotationDegrees;
    final revisionChanged =
        oldWidget.documentRevision != widget.documentRevision;

    if (docChanged || pageChanged) {
      _reportedFirstPaint = false;
      _textLayout = null;
      _selectionAnchor = null;
      _releaseImage();
    } else if (revisionChanged) {
      // If a page edit invalidated the cache for this page, drop the stale lease.
      final cache = ref.read(pageCacheProvider);
      if (cache.getBestAvailable(widget.document.id, widget.pageInfo.pageNumber) ==
          null) {
        _textLayout = null;
        _selectionAnchor = null;
        _releaseImage();
      }
    }

    if (docChanged ||
        pageChanged ||
        sizeChanged ||
        revisionChanged ||
        oldWidget.isVisible != widget.isVisible) {
      _syncFromCacheAndSchedule(immediate: docChanged || pageChanged);
    }
  }

  @override
  void dispose() {
    _highResDebounce?.cancel();
    _releaseImage();
    super.dispose();
  }

  void _releaseImage() {
    _leasedImage?.release();
    _leasedImage = null;
  }

  void _attachImage(CachedPageImage next) {
    if (identical(_leasedImage, next)) return;
    if (!next.retain()) return;
    _leasedImage?.release();
    _leasedImage = next;
  }

  (int, int) _computeTargetPixels({
    required double scaleMultiplier,
    required int maxLongestSide,
    required int minWidth,
  }) {
    final aspect = widget.pageInfo.aspectRatio;
    var w = (widget.displayWidth * scaleMultiplier).round();
    w = w.clamp(minWidth, maxLongestSide);
    var h = (w / aspect).round().clamp(1, maxLongestSide);
    if (h == maxLongestSide && w > (h * aspect).round()) {
      w = (h * aspect).round().clamp(1, maxLongestSide);
    }
    return (w, h);
  }

  void _syncFromCacheAndSchedule({required bool immediate}) {
    if (widget.document.isDisposed || !widget.isVisible) return;

    final cache = ref.read(pageCacheProvider);
    final (highW, highH) = _computeTargetPixels(
      scaleMultiplier: widget.devicePixelRatio,
      maxLongestSide: 2800,
      minWidth: 120,
    );
    final highKey = PageRenderKey(
      documentId: widget.document.id,
      pageNumber: widget.pageInfo.pageNumber,
      widthPx: highW,
      heightPx: highH,
      qualityTier: RenderQualityTier.highRes,
    );

    final exactHigh = cache.get(highKey);
    if (exactHigh != null) {
      _attachImage(exactHigh);
      _notifyFirstPaintIfNeeded();
      return;
    }

    // Show best cached lower-resolution preview immediately if available.
    final fallback = cache.getBestAvailable(
      widget.document.id,
      widget.pageInfo.pageNumber,
    );
    if (fallback != null) {
      _attachImage(fallback);
      _notifyFirstPaintIfNeeded();
    } else {
      // Request low-resolution preview first so the page appears quickly.
      final (lowW, lowH) = _computeTargetPixels(
        scaleMultiplier: 0.6,
        maxLongestSide: 780,
        minWidth: 280,
      );
      final lowReq = PdfRenderRequest(
        documentId: widget.document.id,
        pageNumber: widget.pageInfo.pageNumber,
        targetWidthPx: lowW,
        targetHeightPx: lowH,
        qualityTier: RenderQualityTier.lowResPreview,
        priority: widget.isInitialTargetPage
            ? PdfRenderPriority.criticalFirstPage
            : PdfRenderPriority.visibleHigh,
      );
      unawaited(_runRenderRequest(lowReq));
    }

    // Schedule crisp high-resolution refinement after zoom/scroll settles.
    _highResDebounce?.cancel();
    final delay = immediate && widget.isInitialTargetPage
        ? const Duration(milliseconds: 24)
        : const Duration(milliseconds: 110);

    _highResDebounce = Timer(delay, () {
      if (!mounted || widget.document.isDisposed || !widget.isVisible) return;
      final highReq = PdfRenderRequest(
        documentId: widget.document.id,
        pageNumber: widget.pageInfo.pageNumber,
        targetWidthPx: highW,
        targetHeightPx: highH,
        qualityTier: RenderQualityTier.highRes,
        priority: PdfRenderPriority.visibleRefine,
      );
      unawaited(_runRenderRequest(highReq));
    });
  }

  Future<void> _runRenderRequest(PdfRenderRequest request) async {
    final scheduler = ref.read(renderSchedulerProvider);
    final key = request.cacheKey;
    if (_inFlightKey == key) return;
    _inFlightKey = key;

    final sw = Stopwatch()..start();
    try {
      final cached = await scheduler.schedule(widget.document, request);
      sw.stop();
      if (!mounted || cached == null) return;

      // Never downgrade a crisp highRes image back to a lowResPreview.
      final currentTier = _leasedImage?.key.qualityTier;
      if (currentTier == RenderQualityTier.highRes &&
          cached.key.qualityTier == RenderQualityTier.lowResPreview &&
          _leasedImage!.key.widthPx >= cached.key.widthPx) {
        return;
      }

      setState(() {
        _attachImage(cached);
      });

      ref.read(viewerControllerProvider.notifier).notifyPageRendered(
        documentId: widget.document.id,
        pageNumber: widget.pageInfo.pageNumber,
        widthPx: cached.key.widthPx,
        heightPx: cached.key.heightPx,
        renderDuration: sw.elapsed,
        qualityTier: cached.key.qualityTier,
      );

      _notifyFirstPaintIfNeeded();
    } catch (_) {
      // Transient cancellation or disposal; ignore safely.
    } finally {
      if (_inFlightKey == key) {
        _inFlightKey = null;
      }
    }
  }

  void _notifyFirstPaintIfNeeded() {
    if (!widget.isInitialTargetPage || _reportedFirstPaint) return;
    _reportedFirstPaint = true;
    SchedulerBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      ref
          .read(viewerControllerProvider.notifier)
          .notifyFirstPagePainted(widget.document.id);
    });
  }

  Future<void> _ensureTextLayoutLoaded() async {
    if (_textLayout != null || _loadingText || widget.document.isDisposed) {
      return;
    }
    _loadingText = true;
    try {
      final layout = await widget.document.loadPageText(widget.pageInfo.pageNumber);
      if (mounted) {
        setState(() {
          _textLayout = layout;
        });
      }
    } catch (_) {
    } finally {
      _loadingText = false;
    }
  }

  int? _hitTestCharIndex(Offset localPos) {
    final layout = _textLayout;
    if (layout == null || layout.isEmpty) return null;
    final scaleX = widget.pageInfo.widthPoints / widget.displayWidth;
    final scaleY = widget.pageInfo.heightPoints / widget.displayHeight;
    final pt = Offset(localPos.dx * scaleX, localPos.dy * scaleY);

    var bestIdx = -1;
    var bestDistSq = double.infinity;

    for (var i = 0; i < layout.charRects.length; i++) {
      final r = layout.charRects[i];
      if (r.isEmpty) continue;
      if (r.contains(pt)) return i;
      final cx = pt.dx.clamp(r.left, r.right);
      final cy = pt.dy.clamp(r.top, r.bottom);
      final dx = pt.dx - cx;
      final dy = pt.dy - cy;
      final d2 = dx * dx + dy * dy;
      if (d2 < bestDistSq) {
        bestDistSq = d2;
        bestIdx = i;
      }
    }
    // Only snap within 18 PDF points of a glyph.
    return bestDistSq <= 18.0 * 18.0 && bestIdx >= 0 ? bestIdx : null;
  }

  void _updateSelection(int? anchor, int? focus) {
    _selectionAnchor = anchor;
    final layout = _textLayout;
    if (anchor == null || focus == null || layout == null) {
      ref.read(viewerControllerProvider.notifier).setTextSelection(null);
      return;
    }
    final start = math.min(anchor, focus);
    final end = math.max(anchor, focus);
    if (start < 0 || end >= layout.fullText.length) return;
    final selected = layout.fullText.substring(start, end + 1);
    ref.read(viewerControllerProvider.notifier).setTextSelection(
      PageTextSelection(
        pageNumber: widget.pageInfo.pageNumber,
        startIndex: start,
        endIndex: end,
        selectedText: selected,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final activeSelection = ref.watch(
      viewerControllerProvider.select((s) => s.textSelection),
    );
    final pageSelection =
        activeSelection?.pageNumber == widget.pageInfo.pageNumber
        ? activeSelection
        : null;

    final image = _leasedImage;
    final isDark = Theme.of(context).brightness == Brightness.dark;

    return Container(
      width: widget.displayWidth,
      height: widget.displayHeight,
      decoration: BoxDecoration(
        color: Colors.white,
        boxShadow: [
          BoxShadow(
            color: Colors.black.withValues(alpha: isDark ? 0.45 : 0.14),
            blurRadius: 10,
            offset: const Offset(0, 3),
          ),
        ],
      ),
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (image != null && !image.isDisposed)
            RawImage(
              image: image.image,
              fit: BoxFit.fill,
              filterQuality: image.key.qualityTier == RenderQualityTier.highRes
                  ? FilterQuality.medium
                  : FilterQuality.low,
            )
          else
            ColoredBox(
              color: Colors.white,
              child: Center(
                child: Text(
                  'Page ${widget.pageInfo.pageNumber}',
                  style: const TextStyle(
                    color: Color(0xFF9E9E9E),
                    fontSize: 12,
                  ),
                ),
              ),
            ),
          if (pageSelection != null && _textLayout != null)
            CustomPaint(
              painter: _SelectionHighlightPainter(
                layout: _textLayout!,
                startIndex: pageSelection.startIndex,
                endIndex: pageSelection.endIndex,
                scaleX: widget.displayWidth / widget.pageInfo.widthPoints,
                scaleY: widget.displayHeight / widget.pageInfo.heightPoints,
              ),
            ),
          if (widget.enableTextSelection)
            MouseRegion(
              cursor: SystemMouseCursors.text,
              child: GestureDetector(
                behavior: HitTestBehavior.translucent,
                onTapDown: (_) {
                  if (pageSelection != null) {
                    _updateSelection(null, null);
                  }
                  unawaited(_ensureTextLayoutLoaded());
                },
                onPanStart: (details) async {
                  await _ensureTextLayoutLoaded();
                  if (!mounted) return;
                  final idx = _hitTestCharIndex(details.localPosition);
                  if (idx != null) {
                    _updateSelection(idx, idx);
                  }
                },
                onPanUpdate: (details) {
                  final anchor = _selectionAnchor;
                  if (anchor == null) return;
                  final idx = _hitTestCharIndex(details.localPosition);
                  if (idx != null) {
                    _updateSelection(anchor, idx);
                  }
                },
              ),
            ),
        ],
      ),
    );
  }
}

class _SelectionHighlightPainter extends CustomPainter {
  _SelectionHighlightPainter({
    required this.layout,
    required this.startIndex,
    required this.endIndex,
    required this.scaleX,
    required this.scaleY,
  });

  final PdfPageTextLayout layout;
  final int startIndex;
  final int endIndex;
  final double scaleX;
  final double scaleY;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = const Color(0x553B82F6)
      ..style = PaintingStyle.fill;

    final maxIdx = math.min(endIndex, layout.charRects.length - 1);
    for (var i = math.max(0, startIndex); i <= maxIdx; i++) {
      final r = layout.charRects[i];
      if (r.isEmpty) continue;
      canvas.drawRect(
        Rect.fromLTRB(
          r.left * scaleX,
          r.top * scaleY,
          r.right * scaleX,
          r.bottom * scaleY,
        ),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _SelectionHighlightPainter oldDelegate) {
    return oldDelegate.startIndex != startIndex ||
        oldDelegate.endIndex != endIndex ||
        oldDelegate.scaleX != scaleX ||
        oldDelegate.scaleY != scaleY ||
        !identical(oldDelegate.layout, layout);
  }
}
