import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/scheduler.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:offline_pdf/core/engine/pdf_engine.dart';
import 'package:offline_pdf/core/rendering/first_page_metrics.dart';
import 'package:offline_pdf/core/rendering/render_models.dart';
import 'package:offline_pdf/core/storage/app_preferences.dart';
import 'package:offline_pdf/features/viewer/presentation/viewer_controller.dart';
import 'package:offline_pdf/ui/theme/app_theme.dart';

import 'pdf_fixture_generator.dart';

/// Repeatable release-mode benchmark harness for OfflinePDF.
///
/// Build and run in release mode:
///   flutter build windows --release -t benchmark/benchmark_app.dart
///   build\windows\x64\runner\Release\offline_pdf.exe [output_json_path]
Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  final outputPath = args.isNotEmpty
      ? args.first
      : '${Directory.current.path}${Platform.pathSeparator}benchmark${Platform.pathSeparator}results_windows.json';

  final prefs = await AppPreferences.load();

  runApp(
    ProviderScope(
      overrides: [appPreferencesProvider.overrideWithValue(prefs)],
      child: _BenchmarkRunnerApp(outputPath: outputPath),
    ),
  );
}

class _BenchmarkRunnerApp extends ConsumerStatefulWidget {
  const _BenchmarkRunnerApp({required this.outputPath});

  final String outputPath;

  @override
  ConsumerState<_BenchmarkRunnerApp> createState() =>
      _BenchmarkRunnerAppState();
}

class _BenchmarkRunnerAppState extends ConsumerState<_BenchmarkRunnerApp> {
  String _status = 'Generating benchmark PDF fixtures...';

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      unawaited(_runAllBenchmarks());
    });
  }

  Future<void> _runAllBenchmarks() async {
    final results = <String, dynamic>{
      'timestampUtc': DateTime.now().toUtc().toIso8601String(),
      'os': Platform.operatingSystem,
      'osVersion': Platform.operatingSystemVersion,
      'processors': Platform.numberOfProcessors,
      'buildMode': 'release',
      'trialsPerFixture': 5,
      'fixtures': <Map<String, dynamic>>[],
    };

    try {
      final fixtureDir = Directory(
        '${Directory.current.path}${Platform.pathSeparator}benchmark${Platform.pathSeparator}fixtures',
      );
      final files = await PdfFixtureGenerator.generateAll(fixtureDir);

      // Warm up PDFium library once (engine init).
      final engine = ref.read(pdfEngineProvider);
      final initSw = Stopwatch()..start();
      await engine.initialize();
      initSw.stop();
      results['engineInitMs'] = initSw.elapsedMicroseconds / 1000.0;

      final orderedKeys = [
        'ordinary',
        'large_1000plus',
        'huge_100mb',
        'scanned_image_only',
        'linearized',
        'non_linearized',
        'password_protected',
        'damaged_xref',
      ];

      for (final key in orderedKeys) {
        final file = files[key]!;
        if (mounted) {
          setState(() => _status = 'Benchmarking $key...');
        }
        final entry = await _benchmarkFixture(key: key, file: file);
        (results['fixtures'] as List<Map<String, dynamic>>).add(entry);
      }

      final outFile = File(widget.outputPath);
      await outFile.parent.create(recursive: true);
      await outFile.writeAsString(
        const JsonEncoder.withIndent('  ').convert(results),
      );
    } catch (e, st) {
      results['error'] = '$e\n$st';
      final outFile = File(widget.outputPath);
      await outFile.parent.create(recursive: true);
      await outFile.writeAsString(
        const JsonEncoder.withIndent('  ').convert(results),
      );
      exitCode = 1;
    }

    exit(exitCode);
  }

  Future<Map<String, dynamic>> _benchmarkFixture({
    required String key,
    required File file,
  }) async {
    const trials = 5;
    final sizeBytes = await file.length();
    final coldOpenMs = <double>[];
    final coldTtfpMs = <double>[];
    final coldHighResMs = <double>[];
    final coldNavMs = <double>[];
    final warmTtfpMs = <double>[];
    final warmNavMs = <double>[];
    final rssMbSamples = <double>[];
    var pageCount = 0;
    var cacheMb = 0.0;

    final passwordCb = key == 'password_protected'
        ? (PdfPasswordAttempt _) async => 'offline123'
        : null;

    // Cold trials: fresh document open + cleared PageCache each trial.
    for (var t = 0; t < trials; t++) {
      ref.read(pageCacheProvider).clear();
      final m = await _measureSinglePass(
        filePath: file.path,
        fileSizeBytes: sizeBytes,
        passwordCallback: passwordCb,
        keepDocumentOpen: false,
      );
      pageCount = m.pageCount;
      coldOpenMs.add(m.openMs);
      coldTtfpMs.add(m.ttfpMs);
      coldHighResMs.add(m.highResMs);
      coldNavMs.add(m.navMs);
      rssMbSamples.add(ProcessInfo.currentRss / (1024 * 1024));
      cacheMb = ref.read(pageCacheProvider).stats.currentMegabytes;
    }

    // Warm trials: reopen / re-render with PageCache populated.
    final warmHandle = await ref.read(pdfEngineProvider).openFile(
      file.path,
      options: PdfOpenOptions(
        useProgressiveLoading: true,
        passwordCallback: passwordCb,
      ),
    );
    try {
      final scheduler = ref.read(renderSchedulerProvider);
      final page1 = warmHandle.pages.first;
      const lowW = 600;
      final lowH = (lowW / page1.aspectRatio).round();
      // Populate warm cache once.
      final warmup = await scheduler.schedule(
        warmHandle,
        PdfRenderRequest(
          documentId: warmHandle.id,
          pageNumber: 1,
          targetWidthPx: lowW,
          targetHeightPx: lowH,
          qualityTier: RenderQualityTier.lowResPreview,
          priority: PdfRenderPriority.criticalFirstPage,
        ),
      );
      warmup?.retain();
      warmup?.release();

      final targetNavPage = warmHandle.pageCount >= 4
          ? math.min(warmHandle.pageCount, (warmHandle.pageCount / 2).round())
          : 1;
      await warmHandle.ensurePageLoaded(targetNavPage);
      final navWarm = await scheduler.schedule(
        warmHandle,
        PdfRenderRequest(
          documentId: warmHandle.id,
          pageNumber: targetNavPage,
          targetWidthPx: lowW,
          targetHeightPx: (lowW / warmHandle.pages[targetNavPage - 1].aspectRatio)
              .round(),
          qualityTier: RenderQualityTier.lowResPreview,
          priority: PdfRenderPriority.visibleHigh,
        ),
      );
      navWarm?.retain();
      navWarm?.release();

      for (var t = 0; t < trials; t++) {
        final sw1 = Stopwatch()..start();
        final c1 = await scheduler.schedule(
          warmHandle,
          PdfRenderRequest(
            documentId: warmHandle.id,
            pageNumber: 1,
            targetWidthPx: lowW,
            targetHeightPx: lowH,
            qualityTier: RenderQualityTier.lowResPreview,
            priority: PdfRenderPriority.criticalFirstPage,
          ),
        );
        sw1.stop();
        c1?.retain();
        c1?.release();
        warmTtfpMs.add(sw1.elapsedMicroseconds / 1000.0);

        final swNav = Stopwatch()..start();
        final cNav = await scheduler.schedule(
          warmHandle,
          PdfRenderRequest(
            documentId: warmHandle.id,
            pageNumber: targetNavPage,
            targetWidthPx: lowW,
            targetHeightPx: (lowW / warmHandle.pages[targetNavPage - 1].aspectRatio)
                .round(),
            qualityTier: RenderQualityTier.lowResPreview,
            priority: PdfRenderPriority.visibleHigh,
          ),
        );
        swNav.stop();
        cNav?.retain();
        cNav?.release();
        warmNavMs.add(swNav.elapsedMicroseconds / 1000.0);
      }
      cacheMb = ref.read(pageCacheProvider).stats.currentMegabytes;
    } finally {
      ref.read(renderSchedulerProvider).cancelDocument(warmHandle.id);
      ref.read(pageCacheProvider).invalidateDocument(warmHandle.id);
      await warmHandle.dispose();
    }

    return {
      'name': key,
      'fileName': file.uri.pathSegments.last,
      'fileSizeMB': sizeBytes / (1024 * 1024),
      'pageCount': pageCount,
      'cold': {
        'openMsMedian': _median(coldOpenMs),
        'openMsP95': _p95(coldOpenMs),
        'ttfpMsMedian': _median(coldTtfpMs),
        'ttfpMsP95': _p95(coldTtfpMs),
        'highResMsMedian': _median(coldHighResMs),
        'highResMsP95': _p95(coldHighResMs),
        'navMsMedian': _median(coldNavMs),
        'navMsP95': _p95(coldNavMs),
      },
      'warm': {
        'ttfpMsMedian': _median(warmTtfpMs),
        'ttfpMsP95': _p95(warmTtfpMs),
        'navMsMedian': _median(warmNavMs),
        'navMsP95': _p95(warmNavMs),
      },
      'rssMbMedian': _median(rssMbSamples),
      'cacheMb': cacheMb,
    };
  }

  Future<({int pageCount, double openMs, double ttfpMs, double highResMs, double navMs})>
  _measureSinglePass({
    required String filePath,
    required int fileSizeBytes,
    required PdfPasswordCallback? passwordCallback,
    required bool keepDocumentOpen,
  }) async {
    final engine = ref.read(pdfEngineProvider);
    final scheduler = ref.read(renderSchedulerProvider);
    final tracker = FirstPageMetricsTracker(
      filePath: filePath,
      fileSizeBytes: fileSizeBytes,
    );

    final handle = await engine.openFile(
      filePath,
      options: PdfOpenOptions(
        useProgressiveLoading: true,
        passwordCallback: passwordCallback,
      ),
    );
    tracker.markDocumentOpened(pageCount: handle.pageCount);
    scheduler.beginFirstPageGate(handle.id);

    try {
      final p1 = handle.pages.first;
      const lowW = 600;
      final lowH = (lowW / p1.aspectRatio).round();

      final renderSw = Stopwatch()..start();
      final lowImg = await scheduler.schedule(
        handle,
        PdfRenderRequest(
          documentId: handle.id,
          pageNumber: 1,
          targetWidthPx: lowW,
          targetHeightPx: lowH,
          qualityTier: RenderQualityTier.lowResPreview,
          priority: PdfRenderPriority.criticalFirstPage,
        ),
      );
      renderSw.stop();
      tracker.markFirstPageRendered(
        widthPx: lowW,
        heightPx: lowH,
        renderDuration: renderSw.elapsed,
      );

      // Schedule a frame & wait for Flutter raster/frame presentation to measure real UI TTFP.
      final frameCompleter = Completer<void>();
      SchedulerBinding.instance.addPostFrameCallback((_) {
        if (!frameCompleter.isCompleted) frameCompleter.complete();
      });
      SchedulerBinding.instance.scheduleFrame();
      await frameCompleter.future;
      tracker.markFirstPageDisplayed();
      lowImg?.retain();
      lowImg?.release();

      scheduler.releaseFirstPageGate(handle.id);

      const highW = 1224;
      final highH = (highW / p1.aspectRatio).round();
      final highImg = await scheduler.schedule(
        handle,
        PdfRenderRequest(
          documentId: handle.id,
          pageNumber: 1,
          targetWidthPx: highW,
          targetHeightPx: highH,
          qualityTier: RenderQualityTier.highRes,
          priority: PdfRenderPriority.visibleRefine,
        ),
      );
      tracker.markFirstPageHighRes(widthPx: highW, heightPx: highH);
      highImg?.retain();
      highImg?.release();

      // Measure page jump to midpoint page.
      final targetNav = handle.pageCount >= 4
          ? math.min(handle.pageCount, (handle.pageCount / 2).round())
          : 1;
      final navSw = Stopwatch()..start();
      final navInfo = await handle.ensurePageLoaded(targetNav);
      final navImg = await scheduler.schedule(
        handle,
        PdfRenderRequest(
          documentId: handle.id,
          pageNumber: targetNav,
          targetWidthPx: lowW,
          targetHeightPx: (lowW / navInfo.aspectRatio).round(),
          qualityTier: RenderQualityTier.lowResPreview,
          priority: PdfRenderPriority.visibleHigh,
        ),
      );
      navSw.stop();
      navImg?.retain();
      navImg?.release();

      final snap = tracker.snapshot(
        lastNavigationLatencyMs: navSw.elapsedMicroseconds / 1000.0,
      );
      return (
        pageCount: handle.pageCount,
        openMs: snap.documentOpenMs ?? 0.0,
        ttfpMs: snap.timeToFirstPageMs ?? 0.0,
        highResMs: snap.firstPageHighResMs ?? 0.0,
        navMs: snap.lastNavigationLatencyMs ?? 0.0,
      );
    } finally {
      if (!keepDocumentOpen) {
        scheduler.cancelDocument(handle.id);
        ref.read(pageCacheProvider).invalidateDocument(handle.id);
        await handle.dispose();
      }
    }
  }

  static double _median(List<double> values) {
    if (values.isEmpty) return 0.0;
    final sorted = List<double>.from(values)..sort();
    final mid = sorted.length ~/ 2;
    if (sorted.length.isOdd) return sorted[mid];
    return (sorted[mid - 1] + sorted[mid]) / 2.0;
  }

  static double _p95(List<double> values) {
    if (values.isEmpty) return 0.0;
    final sorted = List<double>.from(values)..sort();
    final idx = ((sorted.length - 1) * 0.95).ceil().clamp(0, sorted.length - 1);
    return sorted[idx];
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: AppTheme.dark(),
      home: Scaffold(
        body: Center(
          child: Text(_status, style: const TextStyle(fontSize: 16)),
        ),
      ),
    );
  }
}
