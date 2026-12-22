import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:offline_pdf/core/rendering/page_cache.dart';
import 'package:offline_pdf/core/rendering/render_models.dart';

Future<ui.Image> _createTestImage({int width = 10, int height = 10}) async {
  final recorder = ui.PictureRecorder();
  final canvas = ui.Canvas(recorder);
  canvas.drawRect(
    ui.Rect.fromLTWH(0, 0, width.toDouble(), height.toDouble()),
    ui.Paint()..color = const ui.Color(0xFFFFFFFF),
  );
  final picture = recorder.endRecording();
  final image = await picture.toImage(width, height);
  picture.dispose();
  return image;
}

PageRenderKey _key(
  int page, {
  String doc = 'doc1',
  int width = 100,
  RenderQualityTier tier = RenderQualityTier.highRes,
}) {
  return PageRenderKey(
    documentId: doc,
    pageNumber: page,
    widthPx: width,
    heightPx: width,
    qualityTier: tier,
  );
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('PageCache', () {
    test('evicts least-recently-used entries when budget is exceeded', () async {
      // Budget fits exactly 2 entries of 1000 bytes each.
      final cache = PageCache(maxBytes: 2000);
      addTearDown(cache.dispose);

      final img1 = await _createTestImage();
      final img2 = await _createTestImage();
      final img3 = await _createTestImage();

      cache.put(_key(1), img1, byteSizeOverride: 1000);
      cache.put(_key(2), img2, byteSizeOverride: 1000);
      expect(cache.entryCount, 2);
      expect(cache.currentBytes, 2000);

      // Touch key 1 so key 2 becomes LRU.
      expect(cache.get(_key(1)), isNotNull);
      expect(cache.hits, 1);

      cache.put(_key(3), img3, byteSizeOverride: 1000);

      expect(cache.entryCount, 2);
      expect(cache.currentBytes, 2000);
      expect(cache.evictions, 1);
      expect(cache.get(_key(1)), isNotNull);
      expect(cache.get(_key(3)), isNotNull);
      expect(cache.get(_key(2)), isNull);
      expect(img2.debugDisposed, isTrue);
      expect(img1.debugDisposed, isFalse);
    });

    test('defers ui.Image disposal until active lease is released', () async {
      final cache = PageCache(maxBytes: 1000);
      addTearDown(cache.dispose);

      final img1 = await _createTestImage();
      final img2 = await _createTestImage();

      final leased1 = cache.put(_key(1), img1, byteSizeOverride: 1000);
      expect(leased1.retain(), isTrue);

      // Evicting key 1 while leased must NOT dispose img1 yet.
      cache.put(_key(2), img2, byteSizeOverride: 1000);
      expect(leased1.isEvicted, isTrue);
      expect(img1.debugDisposed, isFalse);

      // Once released, disposal happens deterministically.
      leased1.release();
      expect(img1.debugDisposed, isTrue);
    });

    test('getBestAvailable returns lower-tier fallback before high-res', () async {
      final cache = PageCache(maxBytes: 10000);
      addTearDown(cache.dispose);

      final thumb = await _createTestImage();
      final low = await _createTestImage();
      cache.put(
        _key(4, width: 120, tier: RenderQualityTier.thumbnail),
        thumb,
        byteSizeOverride: 500,
      );
      cache.put(
        _key(4, width: 500, tier: RenderQualityTier.lowResPreview),
        low,
        byteSizeOverride: 1000,
      );

      final best = cache.getBestAvailable('doc1', 4);
      expect(best, isNotNull);
      expect(best!.key.qualityTier, RenderQualityTier.lowResPreview);
    });

    test('invalidatePage and invalidateDocument remove matching entries', () async {
      final cache = PageCache(maxBytes: 10000);
      addTearDown(cache.dispose);

      final i1 = await _createTestImage();
      final i2 = await _createTestImage();
      final i3 = await _createTestImage();

      cache.put(_key(1, doc: 'a'), i1, byteSizeOverride: 1000);
      cache.put(_key(2, doc: 'a'), i2, byteSizeOverride: 1000);
      cache.put(_key(1, doc: 'b'), i3, byteSizeOverride: 1000);

      cache.invalidatePage('a', 1);
      expect(cache.get(_key(1, doc: 'a')), isNull);
      expect(i1.debugDisposed, isTrue);
      expect(cache.entryCount, 2);

      cache.invalidateDocument('a');
      expect(cache.get(_key(2, doc: 'a')), isNull);
      expect(i2.debugDisposed, isTrue);
      expect(cache.entryCount, 1);
      expect(cache.get(_key(1, doc: 'b')), isNotNull);
    });

    test('handleMemoryPressure trims cache to at most 25% of budget', () async {
      final cache = PageCache(maxBytes: 4000);
      addTearDown(cache.dispose);

      for (var p = 1; p <= 4; p++) {
        cache.put(
          _key(p),
          await _createTestImage(),
          byteSizeOverride: 1000,
        );
      }
      expect(cache.currentBytes, 4000);

      cache.handleMemoryPressure();
      expect(cache.currentBytes, lessThanOrEqualTo(1000));
    });
  });
}
