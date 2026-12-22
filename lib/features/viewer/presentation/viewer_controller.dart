import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../core/editor/pdf_editor.dart';
import '../../../core/editor/pdfrx_editor.dart';
import '../../../core/engine/pdf_document_handle.dart';
import '../../../core/engine/pdf_engine.dart';
import '../../../core/engine/pdfrx_engine.dart';
import '../../../core/errors/pdf_errors.dart';
import '../../../core/rendering/first_page_metrics.dart';
import '../../../core/rendering/page_cache.dart';
import '../../../core/rendering/render_models.dart';
import '../../../core/rendering/render_scheduler.dart';
import '../../../core/storage/app_preferences.dart';
import '../data/pdf_repository.dart';
import '../domain/viewer_state.dart';

final appPreferencesProvider = Provider<AppPreferences>((ref) {
  throw UnimplementedError(
    'appPreferencesProvider must be overridden with a loaded AppPreferences.',
  );
});

final pdfEngineProvider = Provider<PdfEngine>((ref) {
  final engine = PdfrxEngine();
  ref.onDispose(() {
    unawaited(engine.dispose());
  });
  return engine;
});

final pageCacheProvider = Provider<PageCache>((ref) {
  final cache = PageCache();
  ref.onDispose(cache.dispose);
  return cache;
});

final renderSchedulerProvider = Provider<PdfRenderScheduler>((ref) {
  final scheduler = PdfRenderScheduler(
    engine: ref.watch(pdfEngineProvider),
    cache: ref.watch(pageCacheProvider),
  );
  ref.onDispose(scheduler.dispose);
  return scheduler;
});

final pdfRepositoryProvider = Provider<PdfRepository>((ref) {
  return PdfRepository(
    engine: ref.watch(pdfEngineProvider),
    cache: ref.watch(pageCacheProvider),
    scheduler: ref.watch(renderSchedulerProvider),
    preferences: ref.watch(appPreferencesProvider),
  );
});

final pdfEditorProvider = Provider<PdfEditor>((ref) {
  return PdfrxEditor(engine: ref.watch(pdfEngineProvider));
});

final viewerControllerProvider =
    NotifierProvider<ViewerController, ViewerState>(ViewerController.new);

class ViewerController extends Notifier<ViewerState> {
  StreamSubscription<PdfDocumentUpdateEvent>? _docUpdateSub;
  Timer? _revisionThrottleTimer;
  Timer? _firstPageGateFallbackTimer;
  Timer? _lastPageSaveTimer;

  FirstPageMetricsTracker? _metricsTracker;
  Stopwatch? _navigationStopwatch;
  double? _lastNavigationLatencyMs;
  int _openRequestId = 0;

  @override
  ViewerState build() {
    final prefs = ref.read(appPreferencesProvider);
    ref.onDispose(_cleanupSubscriptions);
    return ViewerState(
      themeMode: prefs.getThemeMode(),
      sidebarWidth: prefs.getSidebarWidth(),
      showPerformancePanel: prefs.getShowPerformancePanel(),
      recentDocuments: prefs.getRecentDocuments(),
    );
  }

  void _cleanupSubscriptions() {
    _docUpdateSub?.cancel();
    _docUpdateSub = null;
    _revisionThrottleTimer?.cancel();
    _firstPageGateFallbackTimer?.cancel();
    _lastPageSaveTimer?.cancel();
  }

  Future<void> openDocument(
    String filePath, {
    PdfPasswordCallback? passwordCallback,
    bool restoreLastPage = true,
  }) async {
    final requestId = ++_openRequestId;
    final repository = ref.read(pdfRepositoryProvider);
    final scheduler = ref.read(renderSchedulerProvider);

    state = state.copyWith(
      isOpening: true,
      openingPath: filePath,
      clearError: true,
      clearTextSelection: true,
    );

    // Close existing document first to free PDFium and cache resources cleanly.
    final previousDoc = state.document;
    if (previousDoc != null) {
      _cleanupSubscriptions();
      state = state.copyWith(clearDocument: true, pageCount: 0, currentPage: 1);
      await repository.closeDocument(previousDoc);
    }

    int fileSizeBytes = 0;
    try {
      final stat = await File(filePath).stat();
      fileSizeBytes = stat.size;
    } catch (_) {}

    final tracker = FirstPageMetricsTracker(
      filePath: filePath,
      fileSizeBytes: fileSizeBytes,
    );
    _metricsTracker = tracker;

    try {
      final handle = await repository.openFile(
        filePath,
        passwordCallback: passwordCallback,
        useProgressiveLoading: true,
      );

      if (requestId != _openRequestId) {
        await handle.dispose();
        return;
      }

      tracker.markDocumentOpened(pageCount: handle.pageCount);
      scheduler.beginFirstPageGate(handle.id);

      final savedPage = restoreLastPage
          ? repository.getLastPageForDocument(filePath)
          : 1;
      final initialPage = handle.pageCount == 0
          ? 1
          : savedPage.clamp(1, handle.pageCount);

      _subscribeToDocumentUpdates(handle);

      final updatedRecents = await repository.recordOpenedDocument(
        filePath,
        pageNumber: initialPage,
      );

      state = state.copyWith(
        document: handle,
        documentRevision: state.documentRevision + 1,
        currentPage: initialPage,
        pageCount: handle.pageCount,
        isOpening: false,
        clearOpeningPath: true,
        clearError: true,
        outline: const [],
        outlineLoaded: false,
        hasUnsavedEdits: false,
        firstPageVisible: false,
        metrics: tracker.snapshot(),
        recentDocuments: updatedRecents,
        jumpTargetPage: initialPage,
        jumpNonce: state.jumpNonce + 1,
      );

      // Safety fallback in case the viewport is zero-sized (e.g. headless test).
      _firstPageGateFallbackTimer?.cancel();
      _firstPageGateFallbackTimer = Timer(
        const Duration(milliseconds: 1500),
        () => _releaseFirstPageGateAndStartBackgroundWork(handle, initialPage),
      );
    } on PdfFailure catch (failure) {
      if (requestId != _openRequestId) return;
      state = state.copyWith(
        isOpening: false,
        clearOpeningPath: true,
        errorMessage: failure is PdfPasswordRequiredFailure && failure.wasCancelled
            ? null
            : failure.message,
      );
    } catch (e) {
      if (requestId != _openRequestId) return;
      state = state.copyWith(
        isOpening: false,
        clearOpeningPath: true,
        errorMessage: 'Unable to open PDF: $e',
      );
    }
  }

  void _subscribeToDocumentUpdates(PdfDocumentHandle handle) {
    _docUpdateSub?.cancel();
    _docUpdateSub = handle.updates.listen((event) {
      if (handle.isDisposed) return;
      if (event.isPageListEdit) {
        _revisionThrottleTimer?.cancel();
        _revisionThrottleTimer = null;
        ref.read(renderSchedulerProvider).cancelDocument(handle.id);
        ref.read(pageCacheProvider).invalidateDocument(handle.id);
        final nextCount = handle.pageCount;
        final nextPage = nextCount <= 0
            ? 1
            : state.currentPage.clamp(1, nextCount);
        state = state.copyWith(
          pageCount: nextCount,
          currentPage: nextPage,
          hasUnsavedEdits: ref.read(pdfEditorProvider).hasUnsavedChanges(handle),
          documentRevision: state.documentRevision + 1,
          clearTextSelection: true,
        );
        return;
      }
      if (event.isFullyLoaded) {
        _revisionThrottleTimer?.cancel();
        state = state.copyWith(documentRevision: state.documentRevision + 1);
        return;
      }
      _revisionThrottleTimer ??= Timer(
        const Duration(milliseconds: 150),
        () {
          _revisionThrottleTimer = null;
          if (!handle.isDisposed && state.document?.id == handle.id) {
            state = state.copyWith(
              documentRevision: state.documentRevision + 1,
            );
          }
        },
      );
    });
  }

  /// Called by [PdfPageView] as soon as a page bitmap finishes rendering.
  void notifyPageRendered({
    required String documentId,
    required int pageNumber,
    required int widthPx,
    required int heightPx,
    required Duration renderDuration,
    required RenderQualityTier qualityTier,
  }) {
    final doc = state.document;
    if (doc == null || doc.id != documentId) return;

    final tracker = _metricsTracker;
    if (pageNumber == state.currentPage || pageNumber == 1) {
      if (qualityTier == RenderQualityTier.lowResPreview && tracker != null) {
        tracker.markFirstPageRendered(
          widthPx: widthPx,
          heightPx: heightPx,
          renderDuration: renderDuration,
        );
      } else if (qualityTier == RenderQualityTier.highRes && tracker != null) {
        tracker.markFirstPageHighRes(widthPx: widthPx, heightPx: heightPx);
      }
    }

    if (_navigationStopwatch != null && pageNumber == state.currentPage) {
      _navigationStopwatch!.stop();
      _lastNavigationLatencyMs =
          _navigationStopwatch!.elapsedMicroseconds / 1000.0;
      _navigationStopwatch = null;
    }

    state = state.copyWith(
      activeQualityTier: qualityTier,
      activeRenderWidthPx: widthPx,
      activeRenderHeightPx: heightPx,
      metrics: tracker?.snapshot(
        lastNavigationLatencyMs: _lastNavigationLatencyMs,
      ),
    );
  }

  /// Called by [PdfPageView] after the first visible page frame is scheduled
  /// to paint on screen, unlocking deferred background tasks.
  void notifyFirstPagePainted(String documentId) {
    final doc = state.document;
    if (doc == null || doc.id != documentId) return;
    if (state.firstPageVisible) return;

    _metricsTracker?.markFirstPageDisplayed();
    state = state.copyWith(
      firstPageVisible: true,
      metrics: _metricsTracker?.snapshot(
        lastNavigationLatencyMs: _lastNavigationLatencyMs,
      ),
    );
    _releaseFirstPageGateAndStartBackgroundWork(doc, state.currentPage);
  }

  void _releaseFirstPageGateAndStartBackgroundWork(
    PdfDocumentHandle handle,
    int focusPage,
  ) {
    if (handle.isDisposed || state.document?.id != handle.id) return;
    _firstPageGateFallbackTimer?.cancel();
    ref.read(renderSchedulerProvider).releaseFirstPageGate(handle.id);

    if (!state.firstPageVisible) {
      state = state.copyWith(firstPageVisible: true);
    }

    // Background page dimension loading (non-blocking chunks starting near focusPage).
    unawaited(
      handle.loadPagesProgressively(
        startPageNumber: focusPage,
        shouldContinue: () => !handle.isDisposed && state.document?.id == handle.id,
      ),
    );

    // Deferred outline extraction.
    if (!state.outlineLoaded) {
      unawaited(_loadOutlineDeferred(handle));
    }
  }

  Future<void> _loadOutlineDeferred(PdfDocumentHandle handle) async {
    try {
      final outline = await handle.loadOutline();
      if (!handle.isDisposed && state.document?.id == handle.id) {
        state = state.copyWith(outline: outline, outlineLoaded: true);
      }
    } catch (_) {
      if (!handle.isDisposed && state.document?.id == handle.id) {
        state = state.copyWith(outlineLoaded: true);
      }
    }
  }

  Future<void> closeDocument() async {
    _openRequestId += 1;
    _cleanupSubscriptions();
    final doc = state.document;
    _metricsTracker = null;
    _navigationStopwatch = null;
    _lastNavigationLatencyMs = null;

    state = state.copyWith(
      clearDocument: true,
      pageCount: 0,
      currentPage: 1,
      outline: const [],
      outlineLoaded: false,
      hasUnsavedEdits: false,
      firstPageVisible: false,
      clearMetrics: true,
      clearError: true,
      clearTextSelection: true,
    );

    if (doc != null) {
      await ref.read(pdfRepositoryProvider).closeDocument(doc);
    }
  }

  void jumpToPage(int pageNumber) {
    if (!state.hasDocument || state.pageCount <= 0) return;
    final target = pageNumber.clamp(1, state.pageCount);
    _navigationStopwatch = Stopwatch()..start();
    state = state.copyWith(
      currentPage: target,
      jumpTargetPage: target,
      jumpNonce: state.jumpNonce + 1,
      clearTextSelection: true,
    );
    _scheduleSaveLastPage(target);
  }

  void updateCurrentPageFromScroll(int pageNumber) {
    if (!state.hasDocument || state.pageCount <= 0) return;
    final clamped = pageNumber.clamp(1, state.pageCount);
    if (clamped == state.currentPage) return;
    state = state.copyWith(currentPage: clamped);
    _scheduleSaveLastPage(clamped);
  }

  void nextPage() => jumpToPage(state.currentPage + 1);

  void previousPage() => jumpToPage(state.currentPage - 1);

  void firstPage() => jumpToPage(1);

  void lastPage() => jumpToPage(state.pageCount);

  void _scheduleSaveLastPage(int pageNumber) {
    final path = state.document?.sourcePath;
    if (path == null) return;
    _lastPageSaveTimer?.cancel();
    _lastPageSaveTimer = Timer(const Duration(milliseconds: 350), () {
      unawaited(
        ref.read(pdfRepositoryProvider).saveLastPageForDocument(path, pageNumber),
      );
    });
  }

  void setZoom(double newZoom) {
    final clamped = newZoom.clamp(0.25, 5.0);
    if ((clamped - state.zoom).abs() < 0.001 &&
        state.fitMode == PdfFitMode.custom) {
      return;
    }
    state = state.copyWith(zoom: clamped, fitMode: PdfFitMode.custom);
  }

  void zoomIn() => setZoom((state.zoom * 1.15).clamp(0.25, 5.0));

  void zoomOut() => setZoom((state.zoom / 1.15).clamp(0.25, 5.0));

  void setFitMode(PdfFitMode mode, {double? resolvedZoom}) {
    state = state.copyWith(
      fitMode: mode,
      zoom: resolvedZoom ?? (mode == PdfFitMode.custom ? state.zoom : 1.0),
    );
  }

  void setViewMode(PdfViewMode mode) {
    if (mode == state.viewMode) return;
    state = state.copyWith(
      viewMode: mode,
      jumpTargetPage: state.currentPage,
      jumpNonce: state.jumpNonce + 1,
    );
  }

  void toggleViewMode() {
    setViewMode(
      state.viewMode == PdfViewMode.continuous
          ? PdfViewMode.singlePage
          : PdfViewMode.continuous,
    );
  }

  void toggleSidebar() {
    state = state.copyWith(isSidebarOpen: !state.isSidebarOpen);
  }

  void toggleToolsPanel() {
    state = state.copyWith(isToolsPanelOpen: !state.isToolsPanelOpen);
  }

  void refreshUnsavedFlag() {
    final doc = state.document;
    if (doc == null) return;
    state = state.copyWith(
      hasUnsavedEdits: ref.read(pdfEditorProvider).hasUnsavedChanges(doc),
    );
  }

  /// Safely overwrites [doc.sourcePath] by writing to a sibling temp file,
  /// closing the active handle to release native file locks, replacing the
  /// target file atomically, and reopening at the preserved page number.
  Future<PdfEditOperationResult> overwriteCurrentDocument({
    PdfPasswordCallback? passwordCallback,
  }) async {
    final doc = state.document;
    if (doc == null || doc.isDisposed) {
      throw const PdfEditFailure('No document is currently open.');
    }
    final originalPath = doc.sourcePath;
    final resumePage = state.currentPage;
    final editor = ref.read(pdfEditorProvider);
    final tempPath =
        '$originalPath.offlinepdf_${DateTime.now().microsecondsSinceEpoch}.tmp.pdf';

    final result = await editor.saveAs(doc, tempPath);
    await closeDocument();

    final originalFile = File(originalPath);
    final tempFile = File(tempPath);
    try {
      if (await originalFile.exists()) {
        await originalFile.delete();
      }
      await tempFile.rename(originalPath);
    } catch (e) {
      if (await tempFile.exists()) {
        await tempFile.delete();
      }
      throw PdfEditFailure(
        'Failed to replace "$originalPath": $e',
        cause: e,
      );
    }

    await openDocument(
      originalPath,
      passwordCallback: passwordCallback,
      restoreLastPage: false,
    );
    if (state.hasDocument) {
      jumpToPage(resumePage.clamp(1, state.pageCount));
    }

    return PdfEditOperationResult(
      outputFiles: [originalPath],
      totalPagesWritten: result.totalPagesWritten,
      totalBytesWritten: result.totalBytesWritten,
    );
  }

  void setSidebarTab(SidebarTab tab) {
    state = state.copyWith(sidebarTab: tab, isSidebarOpen: true);
  }

  void updateSidebarWidth(double width) {
    final clamped = width.clamp(180.0, 420.0);
    state = state.copyWith(sidebarWidth: clamped);
    unawaited(ref.read(appPreferencesProvider).setSidebarWidth(clamped));
  }

  void toggleThemeMode() {
    final next = state.themeMode == ThemeMode.dark
        ? ThemeMode.light
        : ThemeMode.dark;
    state = state.copyWith(themeMode: next);
    unawaited(ref.read(appPreferencesProvider).setThemeMode(next));
  }

  void togglePerformancePanel() {
    final next = !state.showPerformancePanel;
    state = state.copyWith(showPerformancePanel: next);
    unawaited(ref.read(appPreferencesProvider).setShowPerformancePanel(next));
  }

  void setTextSelection(PageTextSelection? selection) {
    if (selection == null) {
      state = state.copyWith(clearTextSelection: true);
    } else {
      state = state.copyWith(textSelection: selection);
    }
  }

  Future<bool> copySelectedText() async {
    final selected = state.textSelection?.selectedText;
    if (selected == null || selected.isEmpty) return false;
    await Clipboard.setData(ClipboardData(text: selected));
    return true;
  }

  Future<void> removeRecentDocument(String path) async {
    final updated = await ref
        .read(pdfRepositoryProvider)
        .removeRecentDocument(path);
    state = state.copyWith(recentDocuments: updated);
  }

  void clearError() {
    state = state.copyWith(clearError: true);
  }

  void handleMemoryPressure() {
    ref.read(pageCacheProvider).handleMemoryPressure();
  }
}
