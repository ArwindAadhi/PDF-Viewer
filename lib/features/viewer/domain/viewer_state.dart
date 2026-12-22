import 'package:material_ui/material_ui.dart';

import '../../../core/engine/pdf_document_handle.dart';
import '../../../core/engine/pdf_engine.dart';
import '../../../core/rendering/first_page_metrics.dart';
import '../../../core/rendering/render_models.dart';
import '../../../core/storage/app_preferences.dart';

enum PdfFitMode { fitWidth, fitPage, custom }

enum PdfViewMode { continuous, singlePage }

enum SidebarTab { thumbnails, outline }

/// Active text selection range on a single PDF page.
class PageTextSelection {
  const PageTextSelection({
    required this.pageNumber,
    required this.startIndex,
    required this.endIndex,
    required this.selectedText,
  });

  final int pageNumber;
  final int startIndex;
  final int endIndex;
  final String selectedText;
}

/// Immutable state driving the OfflinePDF viewer UI.
class ViewerState {
  const ViewerState({
    this.document,
    this.documentRevision = 0,
    this.currentPage = 1,
    this.pageCount = 0,
    this.zoom = 1.0,
    this.fitMode = PdfFitMode.fitWidth,
    this.viewMode = PdfViewMode.continuous,
    this.isOpening = false,
    this.openingPath,
    this.errorMessage,
    this.isSidebarOpen = true,
    this.isToolsPanelOpen = false,
    this.hasUnsavedEdits = false,
    this.sidebarTab = SidebarTab.thumbnails,
    this.sidebarWidth = 232.0,
    this.outline = const [],
    this.outlineLoaded = false,
    this.firstPageVisible = false,
    this.metrics,
    this.activeQualityTier,
    this.activeRenderWidthPx,
    this.activeRenderHeightPx,
    this.themeMode = ThemeMode.dark,
    this.showPerformancePanel = false,
    this.recentDocuments = const [],
    this.textSelection,
    this.jumpTargetPage,
    this.jumpNonce = 0,
  });

  final PdfDocumentHandle? document;
  final int documentRevision;
  final int currentPage;
  final int pageCount;
  final double zoom;
  final PdfFitMode fitMode;
  final PdfViewMode viewMode;
  final bool isOpening;
  final String? openingPath;
  final String? errorMessage;
  final bool isSidebarOpen;
  final bool isToolsPanelOpen;
  final bool hasUnsavedEdits;
  final SidebarTab sidebarTab;
  final double sidebarWidth;
  final List<PdfOutlineItem> outline;
  final bool outlineLoaded;
  final bool firstPageVisible;
  final FirstPageMetricsSnapshot? metrics;
  final RenderQualityTier? activeQualityTier;
  final int? activeRenderWidthPx;
  final int? activeRenderHeightPx;
  final ThemeMode themeMode;
  final bool showPerformancePanel;
  final List<RecentDocumentEntry> recentDocuments;
  final PageTextSelection? textSelection;

  /// One-shot target page & monotonic nonce used to command [PdfViewport]
  /// to scroll to an explicit page jump without fighting user scroll updates.
  final int? jumpTargetPage;
  final int jumpNonce;

  bool get hasDocument => document != null && !document!.isDisposed;

  String get documentTitle {
    final doc = document;
    if (doc == null) return 'OfflinePDF';
    final segments = doc.sourcePath.split(RegExp(r'[/\\]'));
    return segments.isNotEmpty && segments.last.isNotEmpty
        ? segments.last
        : doc.sourcePath;
  }

  ViewerState copyWith({
    PdfDocumentHandle? document,
    bool clearDocument = false,
    int? documentRevision,
    int? currentPage,
    int? pageCount,
    double? zoom,
    PdfFitMode? fitMode,
    PdfViewMode? viewMode,
    bool? isOpening,
    String? openingPath,
    bool clearOpeningPath = false,
    String? errorMessage,
    bool clearError = false,
    bool? isSidebarOpen,
    bool? isToolsPanelOpen,
    bool? hasUnsavedEdits,
    SidebarTab? sidebarTab,
    double? sidebarWidth,
    List<PdfOutlineItem>? outline,
    bool? outlineLoaded,
    bool? firstPageVisible,
    FirstPageMetricsSnapshot? metrics,
    bool clearMetrics = false,
    RenderQualityTier? activeQualityTier,
    int? activeRenderWidthPx,
    int? activeRenderHeightPx,
    ThemeMode? themeMode,
    bool? showPerformancePanel,
    List<RecentDocumentEntry>? recentDocuments,
    PageTextSelection? textSelection,
    bool clearTextSelection = false,
    int? jumpTargetPage,
    int? jumpNonce,
  }) {
    return ViewerState(
      document: clearDocument ? null : (document ?? this.document),
      documentRevision: documentRevision ?? this.documentRevision,
      currentPage: currentPage ?? this.currentPage,
      pageCount: pageCount ?? this.pageCount,
      zoom: zoom ?? this.zoom,
      fitMode: fitMode ?? this.fitMode,
      viewMode: viewMode ?? this.viewMode,
      isOpening: isOpening ?? this.isOpening,
      openingPath: clearOpeningPath ? null : (openingPath ?? this.openingPath),
      errorMessage: clearError ? null : (errorMessage ?? this.errorMessage),
      isSidebarOpen: isSidebarOpen ?? this.isSidebarOpen,
      isToolsPanelOpen: isToolsPanelOpen ?? this.isToolsPanelOpen,
      hasUnsavedEdits: hasUnsavedEdits ?? this.hasUnsavedEdits,
      sidebarTab: sidebarTab ?? this.sidebarTab,
      sidebarWidth: sidebarWidth ?? this.sidebarWidth,
      outline: outline ?? this.outline,
      outlineLoaded: outlineLoaded ?? this.outlineLoaded,
      firstPageVisible: firstPageVisible ?? this.firstPageVisible,
      metrics: clearMetrics ? null : (metrics ?? this.metrics),
      activeQualityTier: activeQualityTier ?? this.activeQualityTier,
      activeRenderWidthPx: activeRenderWidthPx ?? this.activeRenderWidthPx,
      activeRenderHeightPx: activeRenderHeightPx ?? this.activeRenderHeightPx,
      themeMode: themeMode ?? this.themeMode,
      showPerformancePanel: showPerformancePanel ?? this.showPerformancePanel,
      recentDocuments: recentDocuments ?? this.recentDocuments,
      textSelection: clearTextSelection
          ? null
          : (textSelection ?? this.textSelection),
      jumpTargetPage: jumpTargetPage ?? this.jumpTargetPage,
      jumpNonce: jumpNonce ?? this.jumpNonce,
    );
  }
}
