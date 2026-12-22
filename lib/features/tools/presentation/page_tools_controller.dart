import 'dart:collection';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../core/editor/pdf_editor.dart';
import '../../../core/engine/pdf_engine.dart';
import '../../viewer/presentation/viewer_controller.dart';
import '../domain/page_tools_state.dart';

final pageToolsControllerProvider =
    NotifierProvider<PageToolsController, PageToolsState>(
      PageToolsController.new,
    );

class PageToolsController extends Notifier<PageToolsState> {
  @override
  PageToolsState build() {
    ref.listen(
      viewerControllerProvider.select((s) => s.document?.id),
      (prev, next) {
        if (prev != next) {
          state = const PageToolsState();
        }
      },
    );
    return const PageToolsState();
  }

  void togglePageSelection(int pageNumber) {
    final next = SplayTreeSet<int>.from(state.selectedPages);
    if (!next.remove(pageNumber)) {
      next.add(pageNumber);
    }
    state = state.copyWith(selectedPages: next, clearError: true);
  }

  void selectAll(int pageCount) {
    state = state.copyWith(
      selectedPages: SplayTreeSet<int>.from(
        List<int>.generate(pageCount, (i) => i + 1),
      ),
      clearError: true,
    );
  }

  void clearSelection() {
    state = state.copyWith(
      selectedPages: const <int>{},
      clearError: true,
    );
  }

  void applyRangeSelection(String expression) {
    final viewer = ref.read(viewerControllerProvider);
    if (!viewer.hasDocument) return;
    try {
      final pages = PageRangeParser.parsePageList(
        expression,
        maxPage: viewer.pageCount,
      );
      state = state.copyWith(
        selectedPages: SplayTreeSet<int>.from(pages),
        clearError: true,
      );
    } on PdfEditFailure catch (e) {
      state = state.copyWith(errorMessage: e.message);
    }
  }

  Set<int> _effectiveTargetPages() {
    if (state.selectedPages.isNotEmpty) {
      return state.selectedPages;
    }
    final viewer = ref.read(viewerControllerProvider);
    return viewer.hasDocument ? {viewer.currentPage} : const <int>{};
  }

  Future<void> rotateSelected(PdfRotationDelta delta) async {
    final viewer = ref.read(viewerControllerProvider);
    final doc = viewer.document;
    if (doc == null || doc.isDisposed) return;

    final targets = _effectiveTargetPages()
        .where((p) => p >= 1 && p <= doc.pageCount)
        .toSet();
    if (targets.isEmpty) return;

    await _runBusy(() async {
      await ref.read(pdfEditorProvider).rotatePages(doc, targets, delta);
      ref.read(viewerControllerProvider.notifier).refreshUnsavedFlag();
      state = state.copyWith(
        statusMessage: 'Rotated ${targets.length} page(s).',
      );
    });
  }

  Future<void> deleteSelected() async {
    final viewer = ref.read(viewerControllerProvider);
    final doc = viewer.document;
    if (doc == null || doc.isDisposed) return;

    final targets = _effectiveTargetPages()
        .where((p) => p >= 1 && p <= doc.pageCount)
        .toSet();
    if (targets.isEmpty) return;

    await _runBusy(() async {
      await ref.read(pdfEditorProvider).deletePages(doc, targets);
      ref.read(viewerControllerProvider.notifier).refreshUnsavedFlag();
      state = state.copyWith(
        selectedPages: const <int>{},
        statusMessage: 'Deleted ${targets.length} page(s).',
      );
    });
  }

  Future<void> movePage(int oldIndexZeroBased, int newIndexZeroBased) async {
    final viewer = ref.read(viewerControllerProvider);
    final doc = viewer.document;
    if (doc == null || doc.isDisposed) return;

    final count = doc.pageCount;
    if (oldIndexZeroBased < 0 || oldIndexZeroBased >= count) return;
    final targetIndex = newIndexZeroBased.clamp(0, count - 1);
    if (oldIndexZeroBased == targetIndex) return;

    final order = List<int>.generate(count, (i) => i + 1);
    final moved = order.removeAt(oldIndexZeroBased);
    order.insert(targetIndex, moved);

    await _runBusy(() async {
      await ref.read(pdfEditorProvider).reorderPages(doc, order);
      ref.read(viewerControllerProvider.notifier).refreshUnsavedFlag();
      state = state.copyWith(
        selectedPages: const <int>{},
        statusMessage: 'Moved page ${oldIndexZeroBased + 1} to ${targetIndex + 1}.',
      );
    });
  }

  Future<PdfEditOperationResult?> saveAs(String outputPath) async {
    final viewer = ref.read(viewerControllerProvider);
    final doc = viewer.document;
    if (doc == null || doc.isDisposed) return null;

    return _runBusyResult(() async {
      final result = await ref.read(pdfEditorProvider).saveAs(doc, outputPath);
      ref.read(viewerControllerProvider.notifier).refreshUnsavedFlag();
      state = state.copyWith(
        statusMessage: 'Saved ${result.totalPagesWritten} pages to $outputPath',
      );
      return result;
    });
  }

  Future<PdfEditOperationResult?> overwriteOriginal({
    PdfPasswordCallback? passwordCallback,
  }) async {
    return _runBusyResult(() async {
      final result = await ref
          .read(viewerControllerProvider.notifier)
          .overwriteCurrentDocument(passwordCallback: passwordCallback);
      state = state.copyWith(
        statusMessage: 'Overwrote original PDF (${result.totalPagesWritten} pages).',
      );
      return result;
    });
  }

  Future<PdfEditOperationResult?> extractSelectedTo(
    String outputPath, {
    PdfPasswordCallback? passwordCallback,
  }) async {
    final viewer = ref.read(viewerControllerProvider);
    final doc = viewer.document;
    if (doc == null || doc.isDisposed) return null;

    final sortedPages = _effectiveTargetPages().toList()..sort();
    if (sortedPages.isEmpty) return null;

    return _runBusyResult(() async {
      final result = await ref.read(pdfEditorProvider).extractPages(
        doc.sourcePath,
        sortedPages,
        outputPath,
        passwordCallback: passwordCallback,
      );
      state = state.copyWith(
        statusMessage:
            'Extracted ${result.totalPagesWritten} page(s) to $outputPath',
      );
      return result;
    });
  }

  Future<PdfEditOperationResult?> mergeFiles(
    List<String> inputPaths,
    String outputPath, {
    PdfPasswordCallback? passwordCallback,
  }) async {
    return _runBusyResult(() async {
      final result = await ref.read(pdfEditorProvider).mergeFiles(
        inputPaths,
        outputPath,
        passwordCallback: passwordCallback,
      );
      state = state.copyWith(
        statusMessage:
            'Merged ${inputPaths.length} files (${result.totalPagesWritten} pages).',
      );
      return result;
    });
  }

  Future<PdfEditOperationResult?> splitByRanges(
    String inputPath,
    String rangeExpression,
    String outputDirectory, {
    PdfPasswordCallback? passwordCallback,
  }) async {
    final viewer = ref.read(viewerControllerProvider);
    final maxPages = viewer.hasDocument && viewer.document!.sourcePath == inputPath
        ? viewer.pageCount
        : 1000000;

    return _runBusyResult(() async {
      final groups = PageRangeParser.parseSplitGroups(
        rangeExpression,
        maxPage: maxPages,
      );
      final result = await ref.read(pdfEditorProvider).splitByRanges(
        inputPath,
        groups,
        outputDirectory,
        passwordCallback: passwordCallback,
      );
      state = state.copyWith(
        statusMessage:
            'Created ${result.outputFiles.length} PDF file(s) in $outputDirectory',
      );
      return result;
    });
  }

  Future<PdfEditOperationResult?> splitEveryN(
    String inputPath,
    int pagesPerChunk,
    String outputDirectory, {
    PdfPasswordCallback? passwordCallback,
  }) async {
    return _runBusyResult(() async {
      final result = await ref.read(pdfEditorProvider).splitEveryNPages(
        inputPath,
        pagesPerChunk,
        outputDirectory,
        passwordCallback: passwordCallback,
      );
      state = state.copyWith(
        statusMessage:
            'Split into ${result.outputFiles.length} PDF file(s) in $outputDirectory',
      );
      return result;
    });
  }

  void clearMessages() {
    state = state.copyWith(clearError: true, clearStatus: true);
  }

  Future<void> _runBusy(Future<void> Function() action) async {
    await _runBusyResult(() async {
      await action();
      return true;
    });
  }

  Future<T?> _runBusyResult<T>(Future<T> Function() action) async {
    state = state.copyWith(isBusy: true, clearError: true, clearStatus: true);
    try {
      final result = await action();
      state = state.copyWith(isBusy: false);
      return result;
    } on PdfEditFailure catch (e) {
      state = state.copyWith(isBusy: false, errorMessage: e.message);
      return null;
    } catch (e) {
      state = state.copyWith(
        isBusy: false,
        errorMessage: 'Operation failed: $e',
      );
      return null;
    }
  }
}
