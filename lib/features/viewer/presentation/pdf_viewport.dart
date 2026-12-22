import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../core/engine/pdf_document_handle.dart';
import '../../../core/engine/pdf_engine.dart';
import '../../../core/rendering/render_models.dart';
import '../domain/viewer_state.dart';
import 'pdf_page_view.dart';
import 'viewer_controller.dart';

/// Main PDF reading surface supporting continuous vertical scroll and
/// single-page viewing, fit-width/fit-page modes, Ctrl+wheel zoom, pinch zoom,
/// and bounded nearby-page prefetching.
class PdfViewport extends ConsumerStatefulWidget {
  const PdfViewport({
    super.key,
    required this.document,
    this.onShowContextMenu,
  });

  final PdfDocumentHandle document;
  final void Function(Offset globalPosition)? onShowContextMenu;

  @override
  ConsumerState<PdfViewport> createState() => _PdfViewportState();
}

class _PdfViewportState extends ConsumerState<PdfViewport> {
  static const double _pageGap = 16.0;
  static const double _viewportPadding = 24.0;

  final ScrollController _verticalController = ScrollController();
  final ScrollController _horizontalController = ScrollController();

  int _handledJumpNonce = -1;
  String? _lastDocId;
  double _pinchBaseZoom = 1.0;
  Timer? _prefetchTimer;

  @override
  void dispose() {
    _prefetchTimer?.cancel();
    _verticalController.dispose();
    _horizontalController.dispose();
    super.dispose();
  }

  double _resolveEffectiveZoom({
    required ViewerState state,
    required PdfPageInfo referencePage,
    required BoxConstraints constraints,
  }) {
    final availW = math.max(120.0, constraints.maxWidth - _viewportPadding * 2);
    final availH = math.max(120.0, constraints.maxHeight - _viewportPadding * 2);

    switch (state.fitMode) {
      case PdfFitMode.fitWidth:
        return (availW / math.max(1.0, referencePage.widthPoints))
            .clamp(0.25, 5.0);
      case PdfFitMode.fitPage:
        final zx = availW / math.max(1.0, referencePage.widthPoints);
        final zy = availH / math.max(1.0, referencePage.heightPoints);
        return math.min(zx, zy).clamp(0.25, 5.0);
      case PdfFitMode.custom:
        return state.zoom.clamp(0.25, 5.0);
    }
  }

  double _pageDisplayHeight(PdfPageInfo info, double scale) {
    return math.max(60.0, info.heightPoints * scale);
  }

  double _pageDisplayWidth(PdfPageInfo info, double scale) {
    return math.max(60.0, info.widthPoints * scale);
  }

  double _offsetForPage(List<PdfPageInfo> pages, int pageNumber, double scale) {
    var offset = _viewportPadding;
    final limit = math.min(pageNumber - 1, pages.length);
    for (var i = 0; i < limit; i++) {
      offset += _pageDisplayHeight(pages[i], scale) + _pageGap;
    }
    return offset;
  }

  int _pageAtOffset(List<PdfPageInfo> pages, double scrollOffset, double scale) {
    if (pages.isEmpty) return 1;
    var cursor = _viewportPadding;
    for (var i = 0; i < pages.length; i++) {
      final h = _pageDisplayHeight(pages[i], scale) + _pageGap;
      if (scrollOffset < cursor + h * 0.65) {
        return i + 1;
      }
      cursor += h;
    }
    return pages.length;
  }

  void _syncJumpIfNeeded(
    ViewerState state,
    List<PdfPageInfo> pages,
    double scale,
  ) {
    if (state.viewMode != PdfViewMode.continuous) {
      _handledJumpNonce = state.jumpNonce;
      return;
    }
    if (state.jumpNonce == _handledJumpNonce && _lastDocId == widget.document.id) {
      return;
    }
    _handledJumpNonce = state.jumpNonce;
    _lastDocId = widget.document.id;

    final target = (state.jumpTargetPage ?? state.currentPage).clamp(1, pages.length);
    final offset = _offsetForPage(pages, target, scale) - _viewportPadding * 0.5;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_verticalController.hasClients) return;
      final clamped = offset.clamp(
        0.0,
        _verticalController.position.maxScrollExtent,
      );
      _verticalController.jumpTo(clamped);
    });
  }

  void _scheduleNearbyPrefetch({
    required ViewerState state,
    required List<PdfPageInfo> pages,
    required double scale,
    required double dpr,
  }) {
    if (!state.firstPageVisible || widget.document.isDisposed) return;

    _prefetchTimer?.cancel();
    _prefetchTimer = Timer(const Duration(milliseconds: 90), () {
      if (!mounted || widget.document.isDisposed) return;
      final scheduler = ref.read(renderSchedulerProvider);
      final current = state.currentPage;

      // Prefetch a small window around the visible page (+2, -1) at lowResPreview.
      final candidates = <int>[
        current + 1,
        current + 2,
        current - 1,
      ].where((p) => p >= 1 && p <= pages.length);

      for (final pageNum in candidates) {
        final info = pages[pageNum - 1];
        final w = (_pageDisplayWidth(info, scale) * 0.6).round().clamp(280, 760);
        final h = (w / info.aspectRatio).round().clamp(1, 760);
        scheduler.schedule(
          widget.document,
          PdfRenderRequest(
            documentId: widget.document.id,
            pageNumber: pageNum,
            targetWidthPx: w,
            targetHeightPx: h,
            qualityTier: RenderQualityTier.lowResPreview,
            priority: PdfRenderPriority.prefetch,
          ),
        );
      }

      // Ensure active page highRes stays prioritized when zooming/scrolling settles.
      if (current >= 1 && current <= pages.length) {
        final curInfo = pages[current - 1];
        final hw = (_pageDisplayWidth(curInfo, scale) * dpr).round().clamp(120, 2800);
        final hh = (hw / curInfo.aspectRatio).round().clamp(1, 2800);
        scheduler.schedule(
          widget.document,
          PdfRenderRequest(
            documentId: widget.document.id,
            pageNumber: current,
            targetWidthPx: hw,
            targetHeightPx: hh,
            qualityTier: RenderQualityTier.highRes,
            priority: PdfRenderPriority.visibleRefine,
          ),
        );
      }
    });
  }

  void _handlePointerSignal(PointerSignalEvent event, double effectiveZoom) {
    if (event is PointerScrollEvent) {
      final keys = HardwareKeyboard.instance;
      final isZoomModifier = keys.isControlPressed || keys.isMetaPressed;
      if (isZoomModifier) {
        final factor = event.scrollDelta.dy < 0 ? 1.12 : 1 / 1.12;
        ref
            .read(viewerControllerProvider.notifier)
            .setZoom((effectiveZoom * factor).clamp(0.25, 5.0));
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(viewerControllerProvider);
    final pages = widget.document.pages;
    if (pages.isEmpty) {
      return const Center(child: Text('This document contains no pages.'));
    }

    final dpr = MediaQuery.devicePixelRatioOf(context);

    return LayoutBuilder(
      builder: (context, constraints) {
        final refIndex = (state.currentPage - 1).clamp(0, pages.length - 1);
        final scale = _resolveEffectiveZoom(
          state: state,
          referencePage: pages[refIndex],
          constraints: constraints,
        );

        _syncJumpIfNeeded(state, pages, scale);
        _scheduleNearbyPrefetch(
          state: state,
          pages: pages,
          scale: scale,
          dpr: dpr,
        );

        final maxPageWidth = pages.fold<double>(
          0.0,
          (maxW, p) => math.max(maxW, _pageDisplayWidth(p, scale)),
        );
        final contentWidth = math.max(
          constraints.maxWidth,
          maxPageWidth + _viewportPadding * 2,
        );

        return Listener(
          onPointerSignal: (event) => _handlePointerSignal(event, scale),
          onPointerDown: (event) {
            if (event.buttons == kSecondaryMouseButton &&
                widget.onShowContextMenu != null) {
              widget.onShowContextMenu!(event.position);
            }
          },
          child: GestureDetector(
            onScaleStart: (_) {
              _pinchBaseZoom = scale;
            },
            onScaleUpdate: (details) {
              if ((details.scale - 1.0).abs() > 0.03) {
                ref
                    .read(viewerControllerProvider.notifier)
                    .setZoom((_pinchBaseZoom * details.scale).clamp(0.25, 5.0));
              }
            },
            child: state.viewMode == PdfViewMode.singlePage
                ? _buildSinglePageView(
                    state: state,
                    pages: pages,
                    scale: scale,
                    dpr: dpr,
                    constraints: constraints,
                  )
                : _buildContinuousView(
                    state: state,
                    pages: pages,
                    scale: scale,
                    dpr: dpr,
                    viewportWidth: constraints.maxWidth,
                    contentWidth: contentWidth,
                  ),
          ),
        );
      },
    );
  }

  Widget _buildContinuousView({
    required ViewerState state,
    required List<PdfPageInfo> pages,
    required double scale,
    required double dpr,
    required double viewportWidth,
    required double contentWidth,
  }) {
    final needsHorizontalScroll = contentWidth > viewportWidth + 1.0;

    final listView = NotificationListener<ScrollNotification>(
      onNotification: (notification) {
        if (notification is ScrollUpdateNotification &&
            notification.metrics.axis == Axis.vertical) {
          final visiblePage = _pageAtOffset(
            pages,
            notification.metrics.pixels +
                notification.metrics.viewportDimension * 0.25,
            scale,
          );
          ref
              .read(viewerControllerProvider.notifier)
              .updateCurrentPageFromScroll(visiblePage);
        }
        return false;
      },
      child: Scrollbar(
        controller: _verticalController,
        thumbVisibility: true,
        child: ListView.builder(
          controller: _verticalController,
          padding: const EdgeInsets.symmetric(vertical: _viewportPadding),
          itemCount: pages.length,
          itemExtentBuilder: (index, _) {
            final h = _pageDisplayHeight(pages[index], scale);
            return index == pages.length - 1 ? h : h + _pageGap;
          },
          itemBuilder: (context, index) {
            final info = pages[index];
            final w = _pageDisplayWidth(info, scale);
            final h = _pageDisplayHeight(info, scale);
            final isLast = index == pages.length - 1;
            return Align(
              alignment: Alignment.topCenter,
              child: Padding(
                padding: EdgeInsets.only(bottom: isLast ? 0.0 : _pageGap),
                child: PdfPageView(
                  key: ValueKey('${widget.document.id}_${info.pageNumber}'),
                  document: widget.document,
                  pageInfo: info,
                  displayWidth: w,
                  displayHeight: h,
                  devicePixelRatio: dpr,
                  documentRevision: state.documentRevision,
                  isInitialTargetPage:
                      !state.firstPageVisible &&
                      info.pageNumber == state.currentPage,
                ),
              ),
            );
          },
        ),
      ),
    );

    if (!needsHorizontalScroll) {
      return listView;
    }

    return Scrollbar(
      controller: _horizontalController,
      thumbVisibility: true,
      notificationPredicate: (n) => n.metrics.axis == Axis.horizontal,
      child: SingleChildScrollView(
        controller: _horizontalController,
        scrollDirection: Axis.horizontal,
        child: SizedBox(
          width: contentWidth,
          child: listView,
        ),
      ),
    );
  }

  Widget _buildSinglePageView({
    required ViewerState state,
    required List<PdfPageInfo> pages,
    required double scale,
    required double dpr,
    required BoxConstraints constraints,
  }) {
    final pageIndex = (state.currentPage - 1).clamp(0, pages.length - 1);
    final info = pages[pageIndex];
    final w = _pageDisplayWidth(info, scale);
    final h = _pageDisplayHeight(info, scale);

    return InteractiveViewer(
      minScale: 1.0,
      maxScale: 3.0,
      panEnabled: true,
      scaleEnabled: true,
      child: SingleChildScrollView(
        scrollDirection: Axis.vertical,
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minWidth: constraints.maxWidth,
              minHeight: constraints.maxHeight,
            ),
            child: Center(
              child: Padding(
                padding: const EdgeInsets.all(_viewportPadding),
                child: PdfPageView(
                  key: ValueKey('single_${widget.document.id}_${info.pageNumber}'),
                  document: widget.document,
                  pageInfo: info,
                  displayWidth: w,
                  displayHeight: h,
                  devicePixelRatio: dpr,
                  documentRevision: state.documentRevision,
                  isInitialTargetPage:
                      !state.firstPageVisible &&
                      info.pageNumber == state.currentPage,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
