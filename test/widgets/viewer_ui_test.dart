import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:offline_pdf/core/engine/pdf_document_handle.dart';
import 'package:offline_pdf/core/engine/pdf_engine.dart';
import 'package:offline_pdf/core/errors/pdf_errors.dart';
import 'package:offline_pdf/core/rendering/render_models.dart';
import 'package:offline_pdf/core/storage/app_preferences.dart';
import 'package:offline_pdf/features/viewer/presentation/viewer_controller.dart';
import 'package:offline_pdf/ui/desktop/desktop_shell.dart';
import 'package:offline_pdf/ui/theme/app_theme.dart';
import 'package:offline_pdf/ui/widgets/password_dialog.dart';
import 'package:shared_preferences/shared_preferences.dart';

class _StubCancellationToken implements PdfCancellationToken {
  @override
  bool isCanceled = false;
  @override
  void cancel() => isCanceled = true;
}

class _StubHandle implements PdfDocumentHandle {
  _StubHandle({
    required this.id,
    required this.sourcePath,
    required this.templateImage,
  });

  final ui.Image templateImage;
  final _updates = StreamController<PdfDocumentUpdateEvent>.broadcast();

  @override
  final String id;
  @override
  final String sourcePath;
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
  Future<List<PdfOutlineItem>> loadOutline() async => const [
    PdfOutlineItem(title: 'Chapter 1', pageNumber: 1),
    PdfOutlineItem(title: 'Chapter 2', pageNumber: 3),
  ];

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
    return PdfRenderResult(
      pageNumber: request.pageNumber,
      image: templateImage.clone(),
      widthPx: request.targetWidthPx,
      heightPx: request.targetHeightPx,
      qualityTier: request.qualityTier,
      renderDuration: const Duration(milliseconds: 2),
    );
  }
}

class _StubEngine implements PdfEngine {
  _StubEngine(this.templateImage);

  final ui.Image templateImage;
  bool requirePassword = false;

  @override
  String get engineName => 'stub';

  @override
  PdfCancellationToken createCancellationToken() => _StubCancellationToken();

  @override
  Future<void> dispose() async {}

  @override
  Future<void> initialize() async {}

  @override
  Future<PdfDocumentHandle> openFile(
    String filePath, {
    PdfOpenOptions options = const PdfOpenOptions(),
  }) async {
    if (requirePassword) {
      final pw = await options.passwordCallback?.call(
        PdfPasswordAttempt(filePath: filePath, attemptNumber: 1),
      );
      if (pw == null) {
        throw const PdfPasswordRequiredFailure('Cancelled', wasCancelled: true);
      }
      if (pw != 'open') {
        throw const PdfPasswordRequiredFailure('Wrong password');
      }
    }
    return _StubHandle(
      id: 'stub_doc',
      sourcePath: filePath,
      templateImage: templateImage,
    );
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  late ui.Image templateImage;
  late AppPreferences prefs;
  late Directory tempDir;

  setUpAll(() async {
    SharedPreferences.setMockInitialValues({});
    prefs = await AppPreferences.load();
    tempDir = await Directory.systemTemp.createTemp('widget_test_');
    final rec = ui.PictureRecorder();
    final canvas = ui.Canvas(rec);
    canvas.drawRect(
      const ui.Rect.fromLTWH(0, 0, 16, 16),
      ui.Paint()..color = const ui.Color(0xFFFFFFFF),
    );
    final pic = rec.endRecording();
    templateImage = await pic.toImage(16, 16);
    pic.dispose();
  });

  tearDownAll(() async {
    templateImage.dispose();
    if (await tempDir.exists()) {
      await tempDir.delete(recursive: true);
    }
  });

  Future<Widget> buildTestHarness({
    required AppPreferences prefs,
    required _StubEngine engine,
    String? pickedFilePath,
  }) async {
    return ProviderScope(
      overrides: [
        appPreferencesProvider.overrideWithValue(prefs),
        pdfEngineProvider.overrideWithValue(engine),
      ],
      child: Consumer(
        builder: (context, ref, _) {
          final themeMode = ref.watch(
            viewerControllerProvider.select((s) => s.themeMode),
          );
          return MaterialApp(
            themeMode: themeMode,
            theme: AppTheme.light(),
            darkTheme: AppTheme.dark(),
            home: DesktopShell(
              enableDesktopDrop: false,
              filePickerOverride: () async => pickedFilePath,
            ),
          );
        },
      ),
    );
  }

  testWidgets('displays empty state, opens document, navigates, zooms, and toggles panels', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);

    final engine = _StubEngine(templateImage);
    final samplePath = '${tempDir.path}${Platform.pathSeparator}demo.pdf';

    await tester.pumpWidget(
      await buildTestHarness(
        prefs: prefs,
        engine: engine,
        pickedFilePath: samplePath,
      ),
    );
    await tester.pump();

    expect(find.text('OfflinePDF'), findsWidgets);
    expect(find.text('Open PDF'), findsOneWidget);

    await tester.tap(find.text('Open PDF'));
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 60)),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 250));

    expect(find.text('demo.pdf'), findsOneWidget);
    expect(find.text('/ 5'), findsOneWidget);

    // Navigate to next page via toolbar button.
    await tester.tap(find.byTooltip('Next Page (Right)'));
    await tester.pump(const Duration(milliseconds: 50));

    final field = tester.widget<TextField>(find.byType(TextField));
    expect(field.controller?.text, '2');

    // Jump to page 4 via page input.
    await tester.enterText(find.byType(TextField), '4');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pump(const Duration(milliseconds: 50));
    expect(tester.widget<TextField>(find.byType(TextField)).controller?.text, '4');

    // Switch to Outline tab and jump to Chapter 2 (page 3).
    await tester.tap(find.text('Outline'));
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.text('Chapter 2'), findsOneWidget);
    await tester.tap(find.text('Chapter 2'));
    await tester.pump(const Duration(milliseconds: 50));
    expect(tester.widget<TextField>(find.byType(TextField)).controller?.text, '3');

    // Zoom in updates indicator to percentage.
    await tester.tap(find.byTooltip('Zoom In (Ctrl++)'));
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.text('115%'), findsOneWidget);

    // Toggle Fit Page.
    await tester.tap(find.byTooltip('Fit Page (Ctrl+1)'));
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.text('Page'), findsOneWidget);

    // Toggle Performance Panel.
    await tester.tap(find.byTooltip('Toggle Performance Metrics (Ctrl+Shift+P)'));
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.text('PERFORMANCE'), findsOneWidget);

    // Toggle Sidebar off & back on.
    await tester.tap(find.byTooltip('Toggle Sidebar (Ctrl+B)'));
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.text('Outline'), findsNothing);

    // Close document cleanly.
    await tester.tap(find.byTooltip('Close Document (Ctrl+W)'));
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.text('Recent Documents'), findsOneWidget);
  });

  testWidgets('password dialog returns entered password and displays retry warning', (tester) async {
    String? result;
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => ElevatedButton(
            onPressed: () async {
              result = await showPdfPasswordDialog(
                context,
                const PdfPasswordAttempt(
                  filePath: r'C:\tmp\locked.pdf',
                  attemptNumber: 2,
                ),
              );
            },
            child: const Text('Prompt'),
          ),
        ),
      ),
    );

    await tester.tap(find.text('Prompt'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 250));

    expect(find.text('Password Required'), findsOneWidget);
    expect(find.text('Incorrect password. Please try again.'), findsOneWidget);

    await tester.enterText(find.byType(TextField), 'secret-pass');
    await tester.tap(find.text('Unlock'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 250));

    expect(result, 'secret-pass');
  });
}
