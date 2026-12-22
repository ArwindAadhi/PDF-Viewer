import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:offline_pdf/core/editor/pdf_editor.dart';
import 'package:offline_pdf/core/storage/app_preferences.dart';
import 'package:offline_pdf/features/viewer/presentation/viewer_controller.dart';
import 'package:offline_pdf/main.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../benchmark/pdf_fixture_generator.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  late Directory tempDir;
  late File ordinaryPdf;
  late File multiPagePdf;
  late File encryptedPdf;
  late File invalidPdf;

  setUpAll(() async {
    tempDir = await Directory.systemTemp.createTemp('offline_pdf_it_');
    ordinaryPdf = File('${tempDir.path}${Platform.pathSeparator}ordinary.pdf');
    multiPagePdf = File('${tempDir.path}${Platform.pathSeparator}multi.pdf');
    encryptedPdf = File('${tempDir.path}${Platform.pathSeparator}encrypted.pdf');
    invalidPdf = File('${tempDir.path}${Platform.pathSeparator}invalid.pdf');

    await PdfFixtureGenerator.writeTextPdf(
      ordinaryPdf,
      pageCount: 6,
      includeOutline: true,
    );
    await PdfFixtureGenerator.writeTextPdf(
      multiPagePdf,
      pageCount: 25,
      includeOutline: true,
      outlineStride: 5,
    );
    await PdfFixtureGenerator.writeEncryptedPdf(
      encryptedPdf,
      userPassword: 'offline123',
      pageCount: 3,
    );
    await invalidPdf.writeAsString('NOT_A_PDF');
  });

  tearDownAll(() async {
    if (await tempDir.exists()) {
      await tempDir.delete(recursive: true);
    }
  });

  testWidgets('opens real PDFs, renders page 1, navigates, zooms, and handles errors', (tester) async {
    SharedPreferences.setMockInitialValues({});
    final prefs = await AppPreferences.load();

    await tester.pumpWidget(
      ProviderScope(
        overrides: [appPreferencesProvider.overrideWithValue(prefs)],
        child: OfflinePdfApp(initialFilePath: ordinaryPdf.path),
      ),
    );

    // Wait for first page render & display.
    for (var i = 0; i < 40; i++) {
      await tester.pump(const Duration(milliseconds: 50));
      if (find.text('/ 6').evaluate().isNotEmpty) {
        final ctx = tester.element(find.byType(OfflinePdfApp));
        final container = ProviderScope.containerOf(ctx);
        if (container.read(viewerControllerProvider).firstPageVisible) {
          break;
        }
      }
    }

    final ctx = tester.element(find.byType(OfflinePdfApp));
    final container = ProviderScope.containerOf(ctx);
    final state1 = container.read(viewerControllerProvider);

    expect(state1.hasDocument, isTrue);
    expect(state1.pageCount, 6);
    expect(state1.firstPageVisible, isTrue);
    expect(state1.metrics?.timeToFirstPageMs, isNotNull);

    // Navigate pages and zoom.
    container.read(viewerControllerProvider.notifier).jumpToPage(4);
    await tester.pump(const Duration(milliseconds: 200));
    expect(container.read(viewerControllerProvider).currentPage, 4);

    container.read(viewerControllerProvider.notifier).zoomIn();
    await tester.pump(const Duration(milliseconds: 200));
    expect(container.read(viewerControllerProvider).zoom, greaterThan(1.0));

    // Open a second document cleanly.
    await container
        .read(viewerControllerProvider.notifier)
        .openDocument(multiPagePdf.path);
    await tester.pump(const Duration(milliseconds: 300));
    expect(container.read(viewerControllerProvider).pageCount, 25);

    // Open invalid PDF gracefully without crashing.
    await container
        .read(viewerControllerProvider.notifier)
        .openDocument(invalidPdf.path);
    await tester.pump(const Duration(milliseconds: 100));
    expect(container.read(viewerControllerProvider).hasDocument, isFalse);
    expect(container.read(viewerControllerProvider).errorMessage, isNotNull);

    // Open encrypted PDF via password dialog.
    final openFuture = container
        .read(viewerControllerProvider.notifier)
        .openDocument(
          encryptedPdf.path,
          passwordCallback: (attempt) async => 'offline123',
        );
    await openFuture;
    await tester.pump(const Duration(milliseconds: 250));
    expect(container.read(viewerControllerProvider).hasDocument, isTrue);
    expect(container.read(viewerControllerProvider).pageCount, 3);

    // Clean up open document handle before teardown.
    await container.read(viewerControllerProvider.notifier).closeDocument();
    await tester.pump(const Duration(milliseconds: 50));
  });

  testWidgets('performs Phase 2 rotate, delete, reorder, save-as, overwrite, merge, split, and extract', (tester) async {
    SharedPreferences.setMockInitialValues({});
    final prefs = await AppPreferences.load();

    final workPdf = File('${tempDir.path}${Platform.pathSeparator}p2_work.pdf');
    await PdfFixtureGenerator.writeTextPdf(workPdf, pageCount: 5);
    final originalBytes = await workPdf.readAsBytes();

    await tester.pumpWidget(
      ProviderScope(
        overrides: [appPreferencesProvider.overrideWithValue(prefs)],
        child: OfflinePdfApp(initialFilePath: workPdf.path),
      ),
    );

    for (var i = 0; i < 40; i++) {
      await tester.pump(const Duration(milliseconds: 50));
      final ctx = tester.element(find.byType(OfflinePdfApp));
      if (ProviderScope.containerOf(ctx).read(viewerControllerProvider).firstPageVisible) {
        break;
      }
    }

    final ctx = tester.element(find.byType(OfflinePdfApp));
    final container = ProviderScope.containerOf(ctx);
    final editor = container.read(pdfEditorProvider);
    final doc = container.read(viewerControllerProvider).document!;

    await editor.rotatePages(doc, {1}, PdfRotationDelta.cw90);
    await editor.deletePages(doc, {3});
    await editor.reorderPages(doc, [4, 1, 2, 3]);
    await tester.pump(const Duration(milliseconds: 150));

    expect(container.read(viewerControllerProvider).pageCount, 4);
    expect(container.read(viewerControllerProvider).hasUnsavedEdits, isTrue);

    final saveAsOut = File('${tempDir.path}${Platform.pathSeparator}p2_saved.pdf');
    await editor.saveAs(doc, saveAsOut.path);
    expect(await saveAsOut.exists(), isTrue);
    expect(await workPdf.readAsBytes(), originalBytes);

    // Test explicit overwrite flow safely (atomic replace + reopen).
    await container
        .read(viewerControllerProvider.notifier)
        .overwriteCurrentDocument();
    await tester.pump(const Duration(milliseconds: 200));
    expect(container.read(viewerControllerProvider).pageCount, 4);
    expect(container.read(viewerControllerProvider).hasUnsavedEdits, isFalse);

    // Test merge, split, extract.
    final mergedOut = File('${tempDir.path}${Platform.pathSeparator}p2_merged.pdf');
    final mergeRes = await editor.mergeFiles(
      [ordinaryPdf.path, saveAsOut.path],
      mergedOut.path,
    );
    expect(mergeRes.totalPagesWritten, 10);

    final splitDir = Directory('${tempDir.path}${Platform.pathSeparator}p2_split');
    final splitRes = await editor.splitEveryNPages(
      mergedOut.path,
      4,
      splitDir.path,
    );
    expect(splitRes.outputFiles.length, 3);

    final extractOut = File('${tempDir.path}${Platform.pathSeparator}p2_extract.pdf');
    final extractRes = await editor.extractPages(
      mergedOut.path,
      const [1, 10],
      extractOut.path,
    );
    expect(extractRes.totalPagesWritten, 2);

    await container.read(viewerControllerProvider.notifier).closeDocument();
    await tester.pump(const Duration(milliseconds: 50));
  });
}
