import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:offline_pdf/core/engine/pdf_document_handle.dart';
import 'package:offline_pdf/core/engine/pdf_engine.dart';
import 'package:offline_pdf/core/rendering/page_cache.dart';
import 'package:offline_pdf/core/rendering/render_models.dart';
import 'package:offline_pdf/core/rendering/render_scheduler.dart';

class _FakeCancellationToken implements PdfCancellationToken {
  @override
  bool isCanceled = false;

  @override
  void cancel() => isCanceled = true;
}

class _FakeEngine implements PdfEngine {
  @override
  String get engineName => 'fake';

  @override
  PdfCancellationToken createCancellationToken() => _FakeCancellationToken();

  @override
  Future<void> dispose() async {}

  @override
  Future<void> initialize() async {}

  @override
  Future<PdfDocumentHandle> openFile(
    String filePath, {
    PdfOpenOptions options = const PdfOpenOptions(),
  }) {
    throw UnimplementedError();
  }
}

class _FakeDocumentHandle implements PdfDocumentHandle {
  _FakeDocumentHandle({required this.id, required this.onRender});

  final Future<ui.Image?> Function(PdfRenderRequest request) onRender;
  final _updates = StreamController<PdfDocumentUpdateEvent>.broadcast();

  @override
  final String id;

  @override
  bool isDisposed = false;

  @override
  bool get isEncrypted => false;

  @override
  int get pageCount => 5;

  @override
  List<PdfPageInfo> get pages => List.generate(
    5,
    (i) => PdfPageInfo(pageNumber: i + 1, widthPoints: 600, heightPoints: 800),
  );

  @override
  String get sourcePath => 'fake.pdf';

  @override
  Stream<PdfDocumentUpdateEvent> get updates => _updates.stream;

  @override
  Future<void> dispose() async {
    isDisposed = true;
    await _updates.close();
  }

  @override
  Future<PdfPageInfo> ensurePageLoaded(int pageNumber) async =>
      pages[pageNumber - 1];

  @override
  Future<List<PdfOutlineItem>> loadOutline() async => const [];

  @override
  Future<PdfPageTextLayout?> loadPageText(int pageNumber) async => null;

  @override
  Future<void> loadPagesProgressively({
    int? startPageNumber,
    bool Function()? shouldContinue,
  }) async {}

  @override
  Future<PdfRenderResult> renderPage(
    PdfRenderRequest request, {
    PdfCancellationToken? cancellationToken,
  }) async {
    if (cancellationToken?.isCanceled == true) {
      return PdfRenderResult(
        pageNumber: request.pageNumber,
        image: null,
        widthPx: request.targetWidthPx,
        heightPx: request.targetHeightPx,
        qualityTier: request.qualityTier,
        renderDuration: Duration.zero,
      );
    }
    final img = await onRender(request);
    return PdfRenderResult(
      pageNumber: request.pageNumber,
      image: img,
      widthPx: request.targetWidthPx,
      heightPx: request.targetHeightPx,
      qualityTier: request.qualityTier,
      renderDuration: const Duration(milliseconds: 5),
    );
  }
}

Future<ui.Image> _solidImage() async {
  final recorder = ui.PictureRecorder();
  final canvas = ui.Canvas(recorder);
  canvas.drawRect(
    const ui.Rect.fromLTWH(0, 0, 8, 8),
    ui.Paint()..color = const ui.Color(0xFFFFFFFF),
  );
  final pic = recorder.endRecording();
  final img = await pic.toImage(8, 8);
  pic.dispose();
  return img;
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('PdfRenderScheduler', () {
    test('defers thumbnail & prefetch while first-page gate is active', () async {
      final cache = PageCache(maxBytes: 1024 * 1024);
      final scheduler = PdfRenderScheduler(
        engine: _FakeEngine(),
        cache: cache,
        maxConcurrentRenders: 1,
      );
      addTearDown(() {
        scheduler.dispose();
        cache.dispose();
      });

      final renderedOrder = <String>[];
      final handle = _FakeDocumentHandle(
        id: 'doc1',
        onRender: (req) async {
          renderedOrder.add('${req.pageNumber}:${req.priority.name}');
          return _solidImage();
        },
      );
      addTearDown(handle.dispose);

      scheduler.beginFirstPageGate('doc1');

      final thumbFuture = scheduler.schedule(
        handle,
        const PdfRenderRequest(
          documentId: 'doc1',
          pageNumber: 2,
          targetWidthPx: 120,
          targetHeightPx: 160,
          qualityTier: RenderQualityTier.thumbnail,
          priority: PdfRenderPriority.thumbnail,
        ),
      );
      final prefetchFuture = scheduler.schedule(
        handle,
        const PdfRenderRequest(
          documentId: 'doc1',
          pageNumber: 3,
          targetWidthPx: 400,
          targetHeightPx: 533,
          qualityTier: RenderQualityTier.lowResPreview,
          priority: PdfRenderPriority.prefetch,
        ),
      );

      // Give microtasks a chance to run; gated jobs must stay queued.
      await Future<void>.delayed(const Duration(milliseconds: 20));
      expect(renderedOrder, isEmpty);

      final firstPage = await scheduler.schedule(
        handle,
        const PdfRenderRequest(
          documentId: 'doc1',
          pageNumber: 1,
          targetWidthPx: 500,
          targetHeightPx: 667,
          qualityTier: RenderQualityTier.lowResPreview,
          priority: PdfRenderPriority.criticalFirstPage,
        ),
      );
      expect(firstPage, isNotNull);
      expect(renderedOrder, ['1:criticalFirstPage']);

      // Releasing the gate wakes prefetch before thumbnail.
      scheduler.releaseFirstPageGate('doc1');
      await Future.wait([thumbFuture, prefetchFuture]);

      expect(renderedOrder, [
        '1:criticalFirstPage',
        '3:prefetch',
        '2:thumbnail',
      ]);
    });

    test('coalesces duplicate concurrent render requests', () async {
      final cache = PageCache(maxBytes: 1024 * 1024);
      final scheduler = PdfRenderScheduler(
        engine: _FakeEngine(),
        cache: cache,
      );
      addTearDown(() {
        scheduler.dispose();
        cache.dispose();
      });

      var renderCount = 0;
      final gate = Completer<void>();
      final handle = _FakeDocumentHandle(
        id: 'doc_dup',
        onRender: (_) async {
          renderCount += 1;
          await gate.future;
          return _solidImage();
        },
      );
      addTearDown(handle.dispose);

      const request = PdfRenderRequest(
        documentId: 'doc_dup',
        pageNumber: 1,
        targetWidthPx: 600,
        targetHeightPx: 800,
        qualityTier: RenderQualityTier.highRes,
      );

      final f1 = scheduler.schedule(handle, request);
      final f2 = scheduler.schedule(handle, request);
      gate.complete();

      final results = await Future.wait([f1, f2]);
      expect(renderCount, 1);
      expect(identical(results[0], results[1]), isTrue);
    });

    test('cancelLowPriority cancels queued prefetch without dropping visible jobs', () async {
      final cache = PageCache(maxBytes: 1024 * 1024);
      final scheduler = PdfRenderScheduler(
        engine: _FakeEngine(),
        cache: cache,
        maxConcurrentRenders: 1,
      );
      addTearDown(() {
        scheduler.dispose();
        cache.dispose();
      });

      final activeBlocker = Completer<void>();
      final rendered = <int>[];
      final handle = _FakeDocumentHandle(
        id: 'doc_cancel',
        onRender: (req) async {
          if (req.pageNumber == 1) {
            await activeBlocker.future;
          }
          rendered.add(req.pageNumber);
          return _solidImage();
        },
      );
      addTearDown(handle.dispose);

      final visible = scheduler.schedule(
        handle,
        const PdfRenderRequest(
          documentId: 'doc_cancel',
          pageNumber: 1,
          targetWidthPx: 600,
          targetHeightPx: 800,
          qualityTier: RenderQualityTier.lowResPreview,
          priority: PdfRenderPriority.visibleHigh,
        ),
      );
      final prefetch = scheduler.schedule(
        handle,
        const PdfRenderRequest(
          documentId: 'doc_cancel',
          pageNumber: 2,
          targetWidthPx: 400,
          targetHeightPx: 533,
          qualityTier: RenderQualityTier.lowResPreview,
          priority: PdfRenderPriority.prefetch,
        ),
      );

      scheduler.cancelLowPriority('doc_cancel');
      activeBlocker.complete();

      expect(await visible, isNotNull);
      expect(await prefetch, isNull);
      expect(rendered, [1]);
    });
  });
}
