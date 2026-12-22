import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:offline_pdf/core/editor/pdf_editor.dart';
import 'package:offline_pdf/core/editor/pdfrx_editor.dart';
import 'package:offline_pdf/core/engine/pdf_engine.dart';
import 'package:offline_pdf/core/engine/pdfrx_engine.dart';
import 'package:pdfrx/pdfrx.dart' as pdfrx;

import '../../benchmark/pdf_fixture_generator.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  late Directory tempDir;
  late PdfrxEngine engine;
  late PdfrxEditor editor;

  setUpAll(() async {
    tempDir = await Directory.systemTemp.createTemp('offline_pdf_editor_test_');
    pdfrx.Pdfrx.cacheDirectoryPath = tempDir.path;
    engine = PdfrxEngine();
    await engine.initialize();
    editor = PdfrxEditor(engine: engine);
  });

  tearDownAll(() async {
    await engine.dispose();
    await pdfrx.PdfrxEntryFunctions.instance.stopBackgroundWorker();
    if (await tempDir.exists()) {
      await tempDir.delete(recursive: true);
    }
  });

  group('PageRangeParser', () {
    test('parses single pages, ranges, and deduplicates in order', () {
      expect(
        PageRangeParser.parsePageList('1-3, 5, 2, 7-8', maxPage: 10),
        [1, 2, 3, 5, 7, 8],
      );
      expect(
        PageRangeParser.parseSplitGroups('1-2, 4-6', maxPage: 6),
        [
          [1, 2],
          [4, 5, 6],
        ],
      );
      expect(
        PageRangeParser.parseSplitGroups('1-2, 5; 3-4', maxPage: 6),
        [
          [1, 2, 5],
          [3, 4],
        ],
      );
    });

    test('rejects out-of-bounds, reversed, and empty inputs', () {
      expect(
        () => PageRangeParser.parsePageList('', maxPage: 5),
        throwsA(isA<PdfEditFailure>()),
      );
      expect(
        () => PageRangeParser.parsePageList('4-2', maxPage: 5),
        throwsA(isA<PdfEditFailure>()),
      );
      expect(
        () => PageRangeParser.parsePageList('1, 9', maxPage: 5),
        throwsA(isA<PdfEditFailure>()),
      );
    });
  });

  group('PdfrxEditor (real PDFium)', () {
    test('rotates, deletes, reorders, and saves as new PDF preserving original', () async {
      final srcFile = File('${tempDir.path}${Platform.pathSeparator}edit_src.pdf');
      final outFile = File('${tempDir.path}${Platform.pathSeparator}edit_out.pdf');
      await PdfFixtureGenerator.writeTextPdf(srcFile, pageCount: 5);
      final origBytesBefore = await srcFile.readAsBytes();

      final doc = await engine.openFile(
        srcFile.path,
        options: const PdfOpenOptions(useProgressiveLoading: false),
      );
      addTearDown(doc.dispose);

      expect(editor.hasUnsavedChanges(doc), isFalse);

      // Rotate page 1 CW90 -> swaps 612x792 to 792x612.
      await editor.rotatePages(doc, {1}, PdfRotationDelta.cw90);
      expect(editor.hasUnsavedChanges(doc), isTrue);
      expect(doc.pages.first.widthPoints, closeTo(792, 0.5));
      expect(doc.pages.first.heightPoints, closeTo(612, 0.5));

      // Delete pages 2 and 4 -> 3 pages remain (orig 1, 3, 5).
      await editor.deletePages(doc, {2, 4});
      expect(doc.pageCount, 3);

      // Reorder [3, 1, 2] -> orig 5, orig 1 (rotated), orig 3.
      await editor.reorderPages(doc, [3, 1, 2]);

      // Refuses direct overwrite via saveAs.
      await expectLater(
        editor.saveAs(doc, srcFile.path),
        throwsA(isA<PdfEditFailure>()),
      );

      // Save as new file.
      final res = await editor.saveAs(doc, outFile.path);
      expect(res.outputFiles, [outFile.path]);
      expect(res.totalPagesWritten, 3);
      expect(editor.hasUnsavedChanges(doc), isFalse);

      // Original file remains untouched.
      expect(await srcFile.readAsBytes(), origBytesBefore);

      // Verify persisted output via fresh open.
      final saved = await engine.openFile(
        outFile.path,
        options: const PdfOpenOptions(useProgressiveLoading: false),
      );
      addTearDown(saved.dispose);
      expect(saved.pageCount, 3);
      expect((await saved.loadPageText(1))?.fullText, contains('Page 5 of 5'));
      expect((await saved.loadPageText(2))?.fullText, contains('Page 1 of 5'));
      expect(saved.pages[1].widthPoints, closeTo(792, 0.5));
      expect((await saved.loadPageText(3))?.fullText, contains('Page 3 of 5'));
    });

    test('prevents deleting all pages or invalid reorder permutations', () async {
      final srcFile = File('${tempDir.path}${Platform.pathSeparator}guard.pdf');
      await PdfFixtureGenerator.writeTextPdf(srcFile, pageCount: 2);
      final doc = await engine.openFile(
        srcFile.path,
        options: const PdfOpenOptions(useProgressiveLoading: false),
      );
      addTearDown(doc.dispose);

      await expectLater(
        editor.deletePages(doc, {1, 2}),
        throwsA(isA<PdfEditFailure>()),
      );
      await expectLater(
        editor.reorderPages(doc, [1, 1]),
        throwsA(isA<PdfEditFailure>()),
      );
    });

    test('merges multiple PDFs into a new PDF', () async {
      final a = File('${tempDir.path}${Platform.pathSeparator}merge_a.pdf');
      final b = File('${tempDir.path}${Platform.pathSeparator}merge_b.pdf');
      final mergedOut = File('${tempDir.path}${Platform.pathSeparator}merged.pdf');
      await PdfFixtureGenerator.writeTextPdf(a, pageCount: 3);
      await PdfFixtureGenerator.writeTextPdf(b, pageCount: 2);

      final res = await editor.mergeFiles([a.path, b.path], mergedOut.path);
      expect(res.totalPagesWritten, 5);
      expect(await mergedOut.exists(), isTrue);

      final opened = await engine.openFile(
        mergedOut.path,
        options: const PdfOpenOptions(useProgressiveLoading: false),
      );
      addTearDown(opened.dispose);
      expect(opened.pageCount, 5);
      expect((await opened.loadPageText(1))?.fullText, contains('Page 1 of 3'));
      expect((await opened.loadPageText(4))?.fullText, contains('Page 1 of 2'));
    });

    test('splits by ranges, splits every N pages, and extracts selected pages', () async {
      final src = File('${tempDir.path}${Platform.pathSeparator}split_src.pdf');
      await PdfFixtureGenerator.writeTextPdf(src, pageCount: 7);

      final rangeDir = Directory('${tempDir.path}${Platform.pathSeparator}split_ranges');
      final rangeRes = await editor.splitByRanges(
        src.path,
        const [
          [1, 2],
          [5, 6, 7],
        ],
        rangeDir.path,
        baseName: 'ranges',
      );
      expect(rangeRes.outputFiles.length, 2);
      expect(rangeRes.totalPagesWritten, 5);

      final everyDir = Directory('${tempDir.path}${Platform.pathSeparator}split_every');
      final everyRes = await editor.splitEveryNPages(
        src.path,
        3,
        everyDir.path,
        baseName: 'chunk',
      );
      expect(everyRes.outputFiles.length, 3);
      expect(everyRes.totalPagesWritten, 7);

      final part3 = await engine.openFile(everyRes.outputFiles.last);
      addTearDown(part3.dispose);
      expect(part3.pageCount, 1);
      expect((await part3.loadPageText(1))?.fullText, contains('Page 7 of 7'));

      final extractedOut = File('${tempDir.path}${Platform.pathSeparator}extracted.pdf');
      final extractRes = await editor.extractPages(
        src.path,
        const [2, 6],
        extractedOut.path,
      );
      expect(extractRes.totalPagesWritten, 2);

      final extractedDoc = await engine.openFile(extractedOut.path);
      addTearDown(extractedDoc.dispose);
      expect(extractedDoc.pageCount, 2);
      expect((await extractedDoc.loadPageText(1))?.fullText, contains('Page 2 of 7'));
      expect((await extractedDoc.loadPageText(2))?.fullText, contains('Page 6 of 7'));
    });
  });
}
