import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:offline_pdf/core/editor/pdf_editor.dart';
import 'package:offline_pdf/core/engine/pdf_document_handle.dart';
import 'package:offline_pdf/core/engine/pdf_engine.dart';
import 'package:offline_pdf/core/rendering/render_models.dart';
import 'package:offline_pdf/core/storage/app_preferences.dart';
import 'package:offline_pdf/features/tools/presentation/merge_split_dialogs.dart';
import 'package:offline_pdf/features/viewer/presentation/viewer_controller.dart';
import 'package:offline_pdf/ui/desktop/desktop_shell.dart';
import 'package:offline_pdf/ui/theme/app_theme.dart';
import 'package:shared_preferences/shared_preferences.dart';

class _FakeCancel implements PdfCancellationToken {
  @override
  bool isCanceled = false;
  @override
  void cancel() => isCanceled = true;
}

class _FakeEditableDoc implements PdfDocumentHandle {
  _FakeEditableDoc(this.id, this.sourcePath, this.img)
    : _pages = List.generate(
        4,
        (i) => PdfPageInfo(
          pageNumber: i + 1,
          widthPoints: 600,
          heightPoints: 800,
        ),
      );

  final ui.Image img;
  final _updates = StreamController<PdfDocumentUpdateEvent>.broadcast();
  List<PdfPageInfo> _pages;
  bool dirty = false;

  @override
  final String id;
  @override
  final String sourcePath;
  @override
  bool isDisposed = false;
  @override
  bool get isEncrypted => false;
  @override
  int get pageCount => _pages.length;
  @override
  List<PdfPageInfo> get pages => List.unmodifiable(_pages);
  @override
  Stream<PdfDocumentUpdateEvent> get updates => _updates.stream;

  void mutate(List<PdfPageInfo> next) {
    _pages = List.generate(
      next.length,
      (i) => PdfPageInfo(
        pageNumber: i + 1,
        widthPoints: next[i].widthPoints,
        heightPoints: next[i].heightPoints,
        rotationDegrees: next[i].rotationDegrees,
      ),
    );
    dirty = true;
    _updates.add(
      PdfDocumentUpdateEvent(
        loadedPageNumbers: List.generate(_pages.length, (i) => i + 1),
        isFullyLoaded: true,
        isPageListEdit: true,
      ),
    );
  }

  @override
  Future<void> dispose() async {
    isDisposed = true;
    await _updates.close();
  }

  @override
  Future<PdfPageInfo> ensurePageLoaded(int pageNumber) async =>
      _pages[pageNumber - 1];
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
  }) async => PdfRenderResult(
    pageNumber: request.pageNumber,
    image: img.clone(),
    widthPx: request.targetWidthPx,
    heightPx: request.targetHeightPx,
    qualityTier: request.qualityTier,
    renderDuration: const Duration(milliseconds: 1),
  );
}

class _FakeEngine implements PdfEngine {
  _FakeEngine(this.img);
  final ui.Image img;

  @override
  String get engineName => 'fake';
  @override
  PdfCancellationToken createCancellationToken() => _FakeCancel();
  @override
  Future<void> dispose() async {}
  @override
  Future<void> initialize() async {}
  @override
  Future<PdfDocumentHandle> openFile(
    String filePath, {
    PdfOpenOptions options = const PdfOpenOptions(),
  }) async => _FakeEditableDoc('fake_doc', filePath, img);
}

class _FakeEditor implements PdfEditor {
  @override
  bool hasUnsavedChanges(PdfDocumentHandle document) =>
      document is _FakeEditableDoc && document.dirty;

  @override
  Future<void> rotatePages(
    PdfDocumentHandle document,
    Set<int> pageNumbers,
    PdfRotationDelta delta,
  ) async {
    final doc = document as _FakeEditableDoc;
    final next = [
      for (final p in doc.pages)
        if (pageNumbers.contains(p.pageNumber))
          PdfPageInfo(
            pageNumber: p.pageNumber,
            widthPoints: delta == PdfRotationDelta.deg180
                ? p.widthPoints
                : p.heightPoints,
            heightPoints: delta == PdfRotationDelta.deg180
                ? p.heightPoints
                : p.widthPoints,
            rotationDegrees: (p.rotationDegrees + 90) % 360,
          )
        else
          p,
    ];
    doc.mutate(next);
  }

  @override
  Future<void> deletePages(
    PdfDocumentHandle document,
    Set<int> pageNumbers,
  ) async {
    final doc = document as _FakeEditableDoc;
    doc.mutate([
      for (final p in doc.pages)
        if (!pageNumbers.contains(p.pageNumber)) p,
    ]);
  }

  @override
  Future<void> reorderPages(
    PdfDocumentHandle document,
    List<int> newOrderOneBased,
  ) async {
    final doc = document as _FakeEditableDoc;
    doc.mutate([for (final i in newOrderOneBased) doc.pages[i - 1]]);
  }

  @override
  Future<PdfEditOperationResult> extractPages(
    String inputPath,
    List<int> pageNumbers,
    String outputPath, {
    PdfPasswordCallback? passwordCallback,
  }) async => PdfEditOperationResult(
    outputFiles: [outputPath],
    totalPagesWritten: pageNumbers.length,
    totalBytesWritten: 512,
  );

  @override
  Future<PdfEditOperationResult> mergeFiles(
    List<String> inputPaths,
    String outputPath, {
    PdfPasswordCallback? passwordCallback,
  }) async => PdfEditOperationResult(
    outputFiles: [outputPath],
    totalPagesWritten: inputPaths.length * 2,
    totalBytesWritten: 1024,
  );

  @override
  Future<PdfEditOperationResult> saveAs(
    PdfDocumentHandle document,
    String outputPath, {
    bool removeSecurity = false,
  }) async {
    (document as _FakeEditableDoc).dirty = false;
    return PdfEditOperationResult(
      outputFiles: [outputPath],
      totalPagesWritten: document.pageCount,
      totalBytesWritten: 1024,
    );
  }

  @override
  Future<PdfEditOperationResult> splitByRanges(
    String inputPath,
    List<List<int>> pageGroups,
    String outputDirectory, {
    String? baseName,
    PdfPasswordCallback? passwordCallback,
  }) async => PdfEditOperationResult(
    outputFiles: [for (var i = 0; i < pageGroups.length; i++) 'part_$i.pdf'],
    totalPagesWritten: pageGroups.fold(0, (s, g) => s + g.length),
    totalBytesWritten: 1024,
  );

  @override
  Future<PdfEditOperationResult> splitEveryNPages(
    String inputPath,
    int pagesPerChunk,
    String outputDirectory, {
    String? baseName,
    PdfPasswordCallback? passwordCallback,
  }) async => const PdfEditOperationResult(
    outputFiles: ['part_1.pdf', 'part_2.pdf'],
    totalPagesWritten: 4,
    totalBytesWritten: 1024,
  );
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  late ui.Image img;
  late AppPreferences prefs;
  late Directory tempDir;

  setUpAll(() async {
    SharedPreferences.setMockInitialValues({});
    prefs = await AppPreferences.load();
    tempDir = await Directory.systemTemp.createTemp('page_tools_ui_');
    final rec = ui.PictureRecorder();
    final canvas = ui.Canvas(rec);
    canvas.drawRect(
      const ui.Rect.fromLTWH(0, 0, 12, 12),
      ui.Paint()..color = const ui.Color(0xFFFFFFFF),
    );
    final pic = rec.endRecording();
    img = await pic.toImage(12, 12);
    pic.dispose();
  });

  tearDownAll(() async {
    img.dispose();
    if (await tempDir.exists()) {
      await tempDir.delete(recursive: true);
    }
  });

  testWidgets('opens Page Tools panel, selects range, rotates, deletes, and shows Unsaved state', (tester) async {
    tester.view.physicalSize = const Size(1400, 860);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);

    final samplePath = '${tempDir.path}${Platform.pathSeparator}tools.pdf';
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          appPreferencesProvider.overrideWithValue(prefs),
          pdfEngineProvider.overrideWithValue(_FakeEngine(img)),
          pdfEditorProvider.overrideWithValue(_FakeEditor()),
        ],
        child: MaterialApp(
          theme: AppTheme.dark(),
          home: DesktopShell(
            enableDesktopDrop: false,
            filePickerOverride: () async => samplePath,
          ),
        ),
      ),
    );
    await tester.pump();

    await tester.tap(find.text('Open PDF'));
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 50)),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));

    expect(find.text('/ 4'), findsOneWidget);

    await tester.tap(find.byTooltip('Toggle Page Tools (Ctrl+T)'));
    await tester.pump(const Duration(milliseconds: 100));

    expect(find.text('Page Tools'), findsOneWidget);
    expect(find.text('Save As New PDF...'), findsOneWidget);

    // Select range 1-2 and rotate CW 90°.
    await tester.enterText(find.widgetWithText(TextField, ''), '1-2');
    // Tap Select button specifically.
    await tester.tap(find.text('Select'));
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.text('Selected: 2 page(s)'), findsOneWidget);

    await tester.tap(find.text('Right 90°'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('Unsaved'), findsOneWidget);
    expect(find.text('Page 1 (90°)'), findsOneWidget);

    // Delete selected 2 pages -> 2 pages remain.
    await tester.tap(find.text('Delete (2)'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('/ 2'), findsOneWidget);
  });

  testWidgets('overwrite confirm dialog and split dialog return expected values', (tester) async {
    bool? overwriteConfirmed;
    SplitDialogResult? splitRes;

    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => Column(
            children: [
              ElevatedButton(
                onPressed: () async {
                  overwriteConfirmed = await showOverwriteConfirmDialog(
                    context,
                    r'C:\docs\orig.pdf',
                  );
                },
                child: const Text('OverwritePrompt'),
              ),
              ElevatedButton(
                onPressed: () async {
                  splitRes = await showSplitPdfDialog(
                    context,
                    sourcePath: '${tempDir.path}${Platform.pathSeparator}doc.pdf',
                    pageCount: 10,
                  );
                },
                child: const Text('SplitPrompt'),
              ),
            ],
          ),
        ),
      ),
    );

    await tester.tap(find.text('OverwritePrompt'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(find.text('Overwrite'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(overwriteConfirmed, isTrue);

    await tester.tap(find.text('SplitPrompt'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(find.text('By Page Ranges'));
    await tester.pump(const Duration(milliseconds: 50));
    await tester.tap(find.text('Split'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(splitRes, isNotNull);
    expect(splitRes!.mode, SplitDialogMode.byRanges);
  });
}
