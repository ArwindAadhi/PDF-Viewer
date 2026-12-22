/// Immutable performance telemetry snapshot for a single document open session.
class FirstPageMetricsSnapshot {
  const FirstPageMetricsSnapshot({
    required this.filePath,
    required this.fileSizeBytes,
    required this.pageCount,
    this.documentOpenMs,
    this.firstPageRenderMs,
    this.timeToFirstPageMs,
    this.firstPageHighResMs,
    this.initialRenderWidthPx,
    this.initialRenderHeightPx,
    this.highResWidthPx,
    this.highResHeightPx,
    this.lastNavigationLatencyMs,
  });

  final String filePath;
  final int fileSizeBytes;
  final int pageCount;

  /// Time from user selecting the PDF until [PdfEngine.openFile] returned.
  final double? documentOpenMs;

  /// Time spent rendering the initial low-resolution first page bitmap.
  final double? firstPageRenderMs;

  /// Total Time To First Page (TTFP): from open start until first visible
  /// frame painted on screen.
  final double? timeToFirstPageMs;

  /// Time from open start until the full-resolution first page finished.
  final double? firstPageHighResMs;

  final int? initialRenderWidthPx;
  final int? initialRenderHeightPx;
  final int? highResWidthPx;
  final int? highResHeightPx;

  /// Most recent page-jump or navigation render latency in milliseconds.
  final double? lastNavigationLatencyMs;

  FirstPageMetricsSnapshot copyWith({
    double? documentOpenMs,
    double? firstPageRenderMs,
    double? timeToFirstPageMs,
    double? firstPageHighResMs,
    int? initialRenderWidthPx,
    int? initialRenderHeightPx,
    int? highResWidthPx,
    int? highResHeightPx,
    double? lastNavigationLatencyMs,
  }) {
    return FirstPageMetricsSnapshot(
      filePath: filePath,
      fileSizeBytes: fileSizeBytes,
      pageCount: pageCount,
      documentOpenMs: documentOpenMs ?? this.documentOpenMs,
      firstPageRenderMs: firstPageRenderMs ?? this.firstPageRenderMs,
      timeToFirstPageMs: timeToFirstPageMs ?? this.timeToFirstPageMs,
      firstPageHighResMs: firstPageHighResMs ?? this.firstPageHighResMs,
      initialRenderWidthPx: initialRenderWidthPx ?? this.initialRenderWidthPx,
      initialRenderHeightPx:
          initialRenderHeightPx ?? this.initialRenderHeightPx,
      highResWidthPx: highResWidthPx ?? this.highResWidthPx,
      highResHeightPx: highResHeightPx ?? this.highResHeightPx,
      lastNavigationLatencyMs:
          lastNavigationLatencyMs ?? this.lastNavigationLatencyMs,
    );
  }
}

/// High-resolution stopwatch tracker for measuring Time To First Page (TTFP).
class FirstPageMetricsTracker {
  FirstPageMetricsTracker({
    required this.filePath,
    required this.fileSizeBytes,
  }) : _stopwatch = Stopwatch()..start();

  final String filePath;
  final int fileSizeBytes;
  final Stopwatch _stopwatch;

  int _pageCount = 0;
  double? _documentOpenMs;
  double? _firstPageRenderMs;
  double? _timeToFirstPageMs;
  double? _firstPageHighResMs;
  int? _initialWidthPx;
  int? _initialHeightPx;
  int? _highResWidthPx;
  int? _highResHeightPx;

  void markDocumentOpened({required int pageCount}) {
    _pageCount = pageCount;
    _documentOpenMs ??= _elapsedMs();
  }

  void markFirstPageRendered({
    required int widthPx,
    required int heightPx,
    required Duration renderDuration,
  }) {
    _initialWidthPx ??= widthPx;
    _initialHeightPx ??= heightPx;
    _firstPageRenderMs ??= renderDuration.inMicroseconds / 1000.0;
  }

  /// Marks the frame when the first page actually became visible in the UI.
  void markFirstPageDisplayed() {
    _timeToFirstPageMs ??= _elapsedMs();
  }

  void markFirstPageHighRes({
    required int widthPx,
    required int heightPx,
  }) {
    _highResWidthPx ??= widthPx;
    _highResHeightPx ??= heightPx;
    _firstPageHighResMs ??= _elapsedMs();
  }

  double _elapsedMs() => _stopwatch.elapsedMicroseconds / 1000.0;

  FirstPageMetricsSnapshot snapshot({double? lastNavigationLatencyMs}) {
    return FirstPageMetricsSnapshot(
      filePath: filePath,
      fileSizeBytes: fileSizeBytes,
      pageCount: _pageCount,
      documentOpenMs: _documentOpenMs,
      firstPageRenderMs: _firstPageRenderMs,
      timeToFirstPageMs: _timeToFirstPageMs,
      firstPageHighResMs: _firstPageHighResMs,
      initialRenderWidthPx: _initialWidthPx,
      initialRenderHeightPx: _initialHeightPx,
      highResWidthPx: _highResWidthPx,
      highResHeightPx: _highResHeightPx,
      lastNavigationLatencyMs: lastNavigationLatencyMs,
    );
  }
}
