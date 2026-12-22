import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:pdfrx/pdfrx.dart' as pdfrx;

import '../errors/pdf_errors.dart';
import '../rendering/render_models.dart';
import 'pdf_document_handle.dart';
import 'pdf_engine.dart';

/// [PdfCancellationToken] backed by an optional pdfrx render token.
class PdfrxCancellationToken implements PdfCancellationToken {
  bool _isCanceled = false;
  pdfrx.PdfPageRenderCancellationToken? _boundToken;

  @override
  bool get isCanceled => _isCanceled || (_boundToken?.isCanceled ?? false);

  @override
  void cancel() {
    _isCanceled = true;
    _boundToken?.cancel();
  }

  /// Attaches the page-scoped pdfrx token once the target page is resolved.
  pdfrx.PdfPageRenderCancellationToken? attachPageToken(pdfrx.PdfPage page) {
    if (_isCanceled) {
      return null;
    }
    final token = page.createCancellationToken();
    _boundToken = token;
    if (_isCanceled) {
      token.cancel();
      return null;
    }
    return token;
  }
}

/// [PdfEngine] implementation powered by `pdfrx` and native PDFium.
class PdfrxEngine implements PdfEngine {
  bool _initialized = false;
  int _nextHandleId = 1;

  @override
  String get engineName => 'pdfrx (PDFium)';

  @override
  Future<void> initialize() async {
    if (_initialized) return;
    await pdfrx.pdfrxFlutterInitialize();
    _initialized = true;
  }

  @override
  PdfCancellationToken createCancellationToken() => PdfrxCancellationToken();

  @override
  Future<PdfDocumentHandle> openFile(
    String filePath, {
    PdfOpenOptions options = const PdfOpenOptions(),
  }) async {
    await initialize();

    final file = File(filePath);
    if (!await file.exists()) {
      throw PdfFileNotFoundFailure('File not found: $filePath');
    }

    final stat = await file.stat();
    if (stat.size == 0) {
      throw const PdfInvalidFileFailure('The selected file is empty (0 bytes).');
    }

    var attemptNumber = 0;
    var passwordCancelled = false;

    try {
      final document = await pdfrx.PdfDocument.openFile(
        filePath,
        useProgressiveLoading: options.useProgressiveLoading,
        firstAttemptByEmptyPassword: true,
        passwordProvider: options.passwordCallback == null
            ? null
            : () async {
                attemptNumber += 1;
                final supplied = await options.passwordCallback!(
                  PdfPasswordAttempt(
                    filePath: filePath,
                    attemptNumber: attemptNumber,
                  ),
                );
                if (supplied == null) {
                  passwordCancelled = true;
                }
                return supplied;
              },
      );

      final handleId = 'doc_${_nextHandleId++}_${file.uri.pathSegments.last}';
      return PdfrxDocumentHandle(
        document,
        id: handleId,
        sourcePath: filePath,
        isFullyLoadedInitially: !options.useProgressiveLoading,
      );
    } on pdfrx.PdfPasswordException catch (e) {
      throw PdfPasswordRequiredFailure(
        passwordCancelled
            ? 'Password entry was cancelled.'
            : 'A valid password is required to open this PDF.',
        wasCancelled: passwordCancelled,
        cause: e,
        errorCode: e.errorCode,
      );
    } on pdfrx.PdfException catch (e) {
      throw _mapPdfException(e, filePath);
    } on FileSystemException catch (e) {
      throw PdfFileNotFoundFailure(
        'Unable to read file "$filePath": ${e.message}',
        cause: e,
      );
    } catch (e) {
      throw PdfEngineFailure(
        'Unexpected error opening "$filePath": $e',
        cause: e,
      );
    }
  }

  PdfFailure _mapPdfException(pdfrx.PdfException e, String filePath) {
    final code = e.errorCode;
    // PDFium error codes: 2 = FPDF_ERR_FILE, 3 = FPDF_ERR_FORMAT,
    // 4 = FPDF_ERR_PASSWORD, 5 = FPDF_ERR_SECURITY, 6 = FPDF_ERR_PAGE.
    switch (code) {
      case 2:
        return PdfFileNotFoundFailure(
          'Could not open file "$filePath".',
          cause: e,
          errorCode: code,
        );
      case 3:
        return PdfInvalidFileFailure(
          'Invalid or damaged PDF structure in "${File(filePath).uri.pathSegments.last}".',
          cause: e,
          errorCode: code,
        );
      case 4:
        return PdfPasswordRequiredFailure(
          'This PDF is password protected.',
          cause: e,
          errorCode: code,
        );
      case 5:
        return PdfSecurityFailure(
          'Unsupported PDF security handler.',
          cause: e,
          errorCode: code,
        );
      case 6:
        return PdfCorruptedFailure(
          'PDF page tree could not be loaded.',
          cause: e,
          errorCode: code,
        );
      default:
        return PdfCorruptedFailure(
          'Failed to open PDF: ${e.message}',
          cause: e,
          errorCode: code,
        );
    }
  }

  @override
  Future<void> dispose() async {
    // pdfrx manages its background worker lifecycle process-wide; individual
    // documents are closed deterministically via PdfrxDocumentHandle.dispose.
  }
}

/// [PdfDocumentHandle] implementation wrapping a [pdfrx.PdfDocument].
class PdfrxDocumentHandle implements PdfDocumentHandle {
  PdfrxDocumentHandle(
    this._document, {
    required this.id,
    required this.sourcePath,
    required bool isFullyLoadedInitially,
  }) : _isFullyLoaded = isFullyLoadedInitially {
    _eventSubscription = _document.events.listen(_onDocumentEvent);
  }

  @override
  final String id;

  @override
  final String sourcePath;

  final pdfrx.PdfDocument _document;
  final _updateController =
      StreamController<PdfDocumentUpdateEvent>.broadcast();
  late final StreamSubscription<pdfrx.PdfDocumentEvent> _eventSubscription;

  bool _isDisposed = false;
  bool _isFullyLoaded;
  bool _progressiveLoadRunning = false;
  bool _hasUnsavedPageEdits = false;

  /// Exposes the underlying [pdfrx.PdfDocument] for [PdfrxEditor] operations.
  pdfrx.PdfDocument get rawDocument {
    _ensureNotDisposed();
    return _document;
  }

  /// Whether page-level edits (rotate/delete/reorder) have been applied in
  /// memory since opening or last saving.
  bool get hasUnsavedPageEdits => !_isDisposed && _hasUnsavedPageEdits;

  /// Replaces the logical page list and broadcasts an update event so the
  /// viewer refreshes dimensions, page counts, and caches.
  void applyPageListEdit(
    List<pdfrx.PdfPage> updatedPages, {
    bool isDirty = true,
  }) {
    _ensureNotDisposed();
    _document.pages = updatedPages;
    _hasUnsavedPageEdits = isDirty;
    if (!_updateController.isClosed) {
      _updateController.add(
        PdfDocumentUpdateEvent(
          loadedPageNumbers: List<int>.generate(
            updatedPages.length,
            (i) => i + 1,
            growable: false,
          ),
          isFullyLoaded: _isFullyLoaded,
          isPageListEdit: true,
        ),
      );
    }
  }

  /// Marks in-memory page edits as persisted after a save operation.
  void markPageEditsSaved() {
    _hasUnsavedPageEdits = false;
  }

  @override
  int get pageCount => _isDisposed ? 0 : _document.pages.length;

  @override
  bool get isEncrypted => !_isDisposed && _document.isEncrypted;

  @override
  bool get isDisposed => _isDisposed;

  @override
  Stream<PdfDocumentUpdateEvent> get updates => _updateController.stream;

  @override
  List<PdfPageInfo> get pages {
    if (_isDisposed) return const [];
    return List<PdfPageInfo>.generate(
      _document.pages.length,
      (index) => _toPageInfo(_document.pages[index], displayPageNumber: index + 1),
      growable: false,
    );
  }

  void _onDocumentEvent(pdfrx.PdfDocumentEvent event) {
    if (_isDisposed || _updateController.isClosed) return;
    if (event is pdfrx.PdfDocumentPageStatusChangedEvent) {
      _updateController.add(
        PdfDocumentUpdateEvent(
          loadedPageNumbers: event.changes.keys.toList(growable: false),
          isFullyLoaded: _isFullyLoaded,
        ),
      );
    } else if (event is pdfrx.PdfDocumentLoadCompleteEvent) {
      _isFullyLoaded = true;
      _updateController.add(
        const PdfDocumentUpdateEvent(
          loadedPageNumbers: [],
          isFullyLoaded: true,
        ),
      );
    }
  }

  PdfPageInfo _toPageInfo(pdfrx.PdfPage page, {int? displayPageNumber}) {
    return PdfPageInfo(
      pageNumber: displayPageNumber ?? page.pageNumber,
      widthPoints: page.width,
      heightPoints: page.height,
      rotationDegrees: page.rotation.index * 90,
      isLoaded: page.isLoaded,
    );
  }

  @override
  Future<PdfPageInfo> ensurePageLoaded(int pageNumber) async {
    _ensureNotDisposed();
    _validatePageNumber(pageNumber);
    final page = _document.pages[pageNumber - 1];
    if (page.isLoaded) {
      return _toPageInfo(page);
    }
    // Kick progressive loader near the requested page so ensureLoaded resolves quickly.
    unawaited(
      loadPagesProgressively(startPageNumber: pageNumber),
    );
    final loaded = await page.ensureLoaded();
    return _toPageInfo(loaded);
  }

  @override
  Future<void> loadPagesProgressively({
    int? startPageNumber,
    bool Function()? shouldContinue,
  }) async {
    if (_isDisposed || _isFullyLoaded || _progressiveLoadRunning) return;
    _progressiveLoadRunning = true;
    try {
      await _document.loadPagesProgressively<Object?>(
        startPageNumber: startPageNumber,
        loadUnitDuration: const Duration(milliseconds: 120),
        onPageLoadProgress: (loaded, total, data) {
          if (_isDisposed) return false;
          if (shouldContinue != null && !shouldContinue()) return false;
          return true;
        },
      );
      if (!_isDisposed) {
        _isFullyLoaded = _document.pages.every((p) => p.isLoaded);
      }
    } catch (e, stack) {
      if (!_isDisposed) {
        debugPrint('Progressive loading interrupted: $e\n$stack');
      }
    } finally {
      _progressiveLoadRunning = false;
    }
  }

  @override
  Future<PdfRenderResult> renderPage(
    PdfRenderRequest request, {
    PdfCancellationToken? cancellationToken,
  }) async {
    _ensureNotDisposed();
    _validatePageNumber(request.pageNumber);

    final stopwatch = Stopwatch()..start();
    final page = _document.pages[request.pageNumber - 1];

    pdfrx.PdfPageRenderCancellationToken? nativeToken;
    if (cancellationToken is PdfrxCancellationToken) {
      nativeToken = cancellationToken.attachPageToken(page);
      if (nativeToken == null) {
        stopwatch.stop();
        return PdfRenderResult(
          pageNumber: request.pageNumber,
          image: null,
          widthPx: request.targetWidthPx,
          heightPx: request.targetHeightPx,
          qualityTier: request.qualityTier,
          renderDuration: stopwatch.elapsed,
        );
      }
    }

    try {
      final image = await page.renderForDisplay(
        width: request.targetWidthPx,
        height: request.targetHeightPx,
        fullWidth: request.targetWidthPx.toDouble(),
        fullHeight: request.targetHeightPx.toDouble(),
        backgroundColor: request.backgroundColorArgb,
        annotationRenderingMode: request.renderAnnotations
            ? pdfrx.PdfAnnotationRenderingMode.annotationAndForms
            : pdfrx.PdfAnnotationRenderingMode.none,
        cancellationToken: nativeToken,
        priority: _mapPriority(request.priority),
      );
      stopwatch.stop();
      if (_isDisposed) {
        image?.dispose();
        return PdfRenderResult(
          pageNumber: request.pageNumber,
          image: null,
          widthPx: request.targetWidthPx,
          heightPx: request.targetHeightPx,
          qualityTier: request.qualityTier,
          renderDuration: stopwatch.elapsed,
        );
      }
      return PdfRenderResult(
        pageNumber: request.pageNumber,
        image: image,
        widthPx: image?.width ?? request.targetWidthPx,
        heightPx: image?.height ?? request.targetHeightPx,
        qualityTier: request.qualityTier,
        renderDuration: stopwatch.elapsed,
      );
    } catch (e) {
      stopwatch.stop();
      if (_isDisposed || (cancellationToken?.isCanceled ?? false)) {
        return PdfRenderResult(
          pageNumber: request.pageNumber,
          image: null,
          widthPx: request.targetWidthPx,
          heightPx: request.targetHeightPx,
          qualityTier: request.qualityTier,
          renderDuration: stopwatch.elapsed,
        );
      }
      throw PdfRenderFailure(
        'Failed to render page ${request.pageNumber}: $e',
        pageNumber: request.pageNumber,
        cause: e,
      );
    }
  }

  pdfrx.PdfPageRenderPriority _mapPriority(PdfRenderPriority priority) {
    switch (priority) {
      case PdfRenderPriority.criticalFirstPage:
      case PdfRenderPriority.visibleHigh:
        return pdfrx.PdfPageRenderPriority.high;
      case PdfRenderPriority.visibleRefine:
        return pdfrx.PdfPageRenderPriority.normal;
      case PdfRenderPriority.prefetch:
      case PdfRenderPriority.thumbnail:
        return pdfrx.PdfPageRenderPriority.low;
    }
  }

  @override
  Future<List<PdfOutlineItem>> loadOutline() async {
    if (_isDisposed) return const [];
    final nodes = await _document.loadOutline();
    return nodes.map(_convertOutlineNode).toList(growable: false);
  }

  PdfOutlineItem _convertOutlineNode(pdfrx.PdfOutlineNode node) {
    return PdfOutlineItem(
      title: node.title,
      pageNumber: node.dest?.pageNumber,
      children: node.children.map(_convertOutlineNode).toList(growable: false),
    );
  }

  @override
  Future<PdfPageTextLayout?> loadPageText(int pageNumber) async {
    if (_isDisposed) return null;
    _validatePageNumber(pageNumber);

    await ensurePageLoaded(pageNumber);
    if (_isDisposed) return null;

    final page = _document.pages[pageNumber - 1];
    final structured = await page.loadStructuredText(ensureLoaded: true);
    if (_isDisposed || structured.fullText.isEmpty) return null;

    final pageHeight = page.height;
    final rects = List<ui.Rect>.generate(
      structured.charRects.length,
      (index) {
        final r = structured.charRects[index];
        // Convert PDF bottom-left coordinates into top-left point coordinates.
        return ui.Rect.fromLTRB(
          r.left,
          pageHeight - r.top,
          r.right,
          pageHeight - r.bottom,
        );
      },
      growable: false,
    );

    return PdfPageTextLayout(
      pageNumber: pageNumber,
      fullText: structured.fullText,
      charRects: rects,
    );
  }

  @override
  Future<void> dispose() async {
    if (_isDisposed) return;
    _isDisposed = true;
    await _eventSubscription.cancel();
    await _updateController.close();
    await _document.dispose();
  }

  void _ensureNotDisposed() {
    if (_isDisposed) {
      throw const PdfEngineFailure('Document handle has already been disposed.');
    }
  }

  void _validatePageNumber(int pageNumber) {
    if (pageNumber < 1 || pageNumber > _document.pages.length) {
      throw RangeError.range(
        pageNumber,
        1,
        _document.pages.length,
        'pageNumber',
      );
    }
  }
}
