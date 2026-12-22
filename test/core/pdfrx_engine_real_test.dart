import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:offline_pdf/core/engine/pdf_engine.dart';
import 'package:offline_pdf/core/engine/pdfrx_engine.dart';
import 'package:offline_pdf/core/errors/pdf_errors.dart';
import 'package:offline_pdf/core/rendering/render_models.dart';
import 'package:pdfrx/pdfrx.dart' as pdfrx;

import '../../benchmark/pdf_fixture_generator.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  late Directory tempDir;
  late PdfrxEngine engine;

  setUpAll(() async {
    tempDir = await Directory.systemTemp.createTemp('offline_pdf_engine_test_');
    pdfrx.Pdfrx.cacheDirectoryPath = tempDir.path;
    engine = PdfrxEngine();
    await engine.initialize();
  });

  tearDownAll(() async {
    await engine.dispose();
    await pdfrx.PdfrxEntryFunctions.instance.stopBackgroundWorker();
    if (await tempDir.exists()) {
      await tempDir.delete(recursive: true);
    }
  });

  test('opens valid PDF, renders page 1, extracts outline and text', () async {
    final pdfFile = File('${tempDir.path}${Platform.pathSeparator}sample.pdf');
    await PdfFixtureGenerator.writeTextPdf(
      pdfFile,
      pageCount: 6,
      includeOutline: true,
      outlineStride: 2,
    );

    final doc = await engine.openFile(
      pdfFile.path,
      options: const PdfOpenOptions(useProgressiveLoading: true),
    );
    addTearDown(doc.dispose);

    expect(doc.pageCount, 6);
    expect(doc.isEncrypted, isFalse);
    expect(doc.pages.first.isLoaded, isTrue);

    final rendered = await doc.renderPage(
      PdfRenderRequest(
        documentId: doc.id,
        pageNumber: 1,
        targetWidthPx: 400,
        targetHeightPx: 518,
        qualityTier: RenderQualityTier.lowResPreview,
      ),
    );
    expect(rendered.isValid, isTrue);
    expect(rendered.image!.width, 400);
    rendered.image!.dispose();

    final outline = await doc.loadOutline();
    expect(outline.length, 3);
    expect(outline.first.title, contains('Section Page 1'));
    expect(outline.first.pageNumber, 1);

    final text = await doc.loadPageText(1);
    expect(text, isNotNull);
    expect(text!.fullText, contains('OfflinePDF Benchmark Page 1'));
  });

  test('handles non-existent, empty, and corrupt files with typed failures', () async {
    await expectLater(
      engine.openFile('${tempDir.path}${Platform.pathSeparator}missing.pdf'),
      throwsA(isA<PdfFileNotFoundFailure>()),
    );

    final emptyFile = File('${tempDir.path}${Platform.pathSeparator}empty.pdf');
    await emptyFile.writeAsBytes(const <int>[]);
    await expectLater(
      engine.openFile(emptyFile.path),
      throwsA(isA<PdfInvalidFileFailure>()),
    );

    final garbage = File('${tempDir.path}${Platform.pathSeparator}garbage.pdf');
    await garbage.writeAsString('not a valid pdf header or structure');
    await expectLater(
      engine.openFile(garbage.path),
      throwsA(isA<PdfFailure>()),
    );
  });

  test('prompts and unlocks password-protected PDF, and rejects cancellation', () async {
    final encFile = File('${tempDir.path}${Platform.pathSeparator}locked.pdf');
    await PdfFixtureGenerator.writeEncryptedPdf(
      encFile,
      userPassword: 'secret42',
      pageCount: 3,
    );

    await expectLater(
      engine.openFile(
        encFile.path,
        options: PdfOpenOptions(passwordCallback: (_) async => null),
      ),
      throwsA(
        isA<PdfPasswordRequiredFailure>().having(
          (e) => e.wasCancelled,
          'wasCancelled',
          isTrue,
        ),
      ),
    );

    final attempts = <int>[];
    final doc = await engine.openFile(
      encFile.path,
      options: PdfOpenOptions(
        passwordCallback: (attempt) async {
          attempts.add(attempt.attemptNumber);
          return attempt.attemptNumber == 1 ? 'wrong' : 'secret42';
        },
      ),
    );
    addTearDown(doc.dispose);

    expect(attempts, [1, 2]);
    expect(doc.isEncrypted, isTrue);
    expect(doc.pageCount, 3);

    final result = await doc.renderPage(
      PdfRenderRequest(
        documentId: doc.id,
        pageNumber: 1,
        targetWidthPx: 300,
        targetHeightPx: 388,
        qualityTier: RenderQualityTier.lowResPreview,
      ),
    );
    expect(result.isValid, isTrue);
    result.image!.dispose();
  });

  test('recovers PDF with damaged xref via PDFium recovery path', () async {
    final damaged = File('${tempDir.path}${Platform.pathSeparator}damaged.pdf');
    await PdfFixtureGenerator.writeDamagedXrefPdf(damaged, pageCount: 4);

    final doc = await engine.openFile(damaged.path);
    addTearDown(doc.dispose);

    expect(doc.pageCount, 4);
    final res = await doc.renderPage(
      PdfRenderRequest(
        documentId: doc.id,
        pageNumber: 1,
        targetWidthPx: 320,
        targetHeightPx: 414,
        qualityTier: RenderQualityTier.lowResPreview,
      ),
    );
    expect(res.isValid, isTrue);
    res.image!.dispose();
  });
}
