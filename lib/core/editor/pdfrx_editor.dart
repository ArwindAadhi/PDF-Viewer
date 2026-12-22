import 'dart:io';
import 'dart:math' as math;

import 'package:pdfrx/pdfrx.dart' as pdfrx;

import '../engine/pdf_document_handle.dart';
import '../engine/pdf_engine.dart';
import '../engine/pdfrx_engine.dart';
import 'pdf_editor.dart';

/// [PdfEditor] implementation powered by `pdfrx_engine` (`PdfDocument.createNew`,
/// `PdfPageWithRotationExtension`, `assemble`, and chunked `saveTo`).
class PdfrxEditor implements PdfEditor {
  PdfrxEditor({required this.engine});

  final PdfEngine engine;

  @override
  bool hasUnsavedChanges(PdfDocumentHandle document) {
    if (document is PdfrxDocumentHandle) {
      return document.hasUnsavedPageEdits;
    }
    return false;
  }

  PdfrxDocumentHandle _requireHandle(PdfDocumentHandle document) {
    if (document.isDisposed) {
      throw const PdfEditFailure('Document has been closed.');
    }
    if (document is! PdfrxDocumentHandle) {
      throw const PdfEditFailure(
        'Active document handle is incompatible with PdfrxEditor.',
      );
    }
    return document;
  }

  @override
  Future<void> rotatePages(
    PdfDocumentHandle document,
    Set<int> pageNumbers,
    PdfRotationDelta delta,
  ) async {
    final handle = _requireHandle(document);
    if (pageNumbers.isEmpty) {
      throw const PdfEditFailure('Select at least one page to rotate.');
    }

    final rawDoc = handle.rawDocument;
    final currentPages = rawDoc.pages;
    for (final p in pageNumbers) {
      if (p < 1 || p > currentPages.length) {
        throw PdfEditFailure('Page $p is out of bounds.');
      }
    }

    final updated = List<pdfrx.PdfPage>.generate(currentPages.length, (i) {
      final page = currentPages[i];
      if (!pageNumbers.contains(i + 1)) return page;
      return switch (delta) {
        PdfRotationDelta.cw90 => page.rotatedCW90(),
        PdfRotationDelta.ccw90 => page.rotatedCCW90(),
        PdfRotationDelta.deg180 => page.rotated180(),
      };
    }, growable: false);

    handle.applyPageListEdit(updated, isDirty: true);
  }

  @override
  Future<void> deletePages(
    PdfDocumentHandle document,
    Set<int> pageNumbers,
  ) async {
    final handle = _requireHandle(document);
    if (pageNumbers.isEmpty) {
      throw const PdfEditFailure('Select at least one page to delete.');
    }

    final currentPages = handle.rawDocument.pages;
    if (pageNumbers.length >= currentPages.length) {
      throw const PdfEditFailure(
        'Cannot delete all pages. At least one page must remain.',
      );
    }
    for (final p in pageNumbers) {
      if (p < 1 || p > currentPages.length) {
        throw PdfEditFailure('Page $p is out of bounds.');
      }
    }

    final updated = <pdfrx.PdfPage>[
      for (var i = 0; i < currentPages.length; i++)
        if (!pageNumbers.contains(i + 1)) currentPages[i],
    ];

    handle.applyPageListEdit(updated, isDirty: true);
  }

  @override
  Future<void> reorderPages(
    PdfDocumentHandle document,
    List<int> newOrderOneBased,
  ) async {
    final handle = _requireHandle(document);
    final currentPages = handle.rawDocument.pages;
    if (newOrderOneBased.length != currentPages.length) {
      throw PdfEditFailure(
        'Expected ${currentPages.length} pages in reorder list, '
        'got ${newOrderOneBased.length}.',
      );
    }

    final seen = <int>{};
    for (final p in newOrderOneBased) {
      if (p < 1 || p > currentPages.length || !seen.add(p)) {
        throw PdfEditFailure(
          'Reorder list must be a valid permutation of 1–${currentPages.length}.',
        );
      }
    }

    final updated = List<pdfrx.PdfPage>.generate(
      newOrderOneBased.length,
      (i) => currentPages[newOrderOneBased[i] - 1],
      growable: false,
    );
    handle.applyPageListEdit(updated, isDirty: true);
  }

  @override
  Future<PdfEditOperationResult> saveAs(
    PdfDocumentHandle document,
    String outputPath, {
    bool removeSecurity = false,
  }) async {
    final handle = _requireHandle(document);
    final sourceNormalized = File(handle.sourcePath).absolute.path;
    final targetNormalized = File(outputPath).absolute.path;
    if (sourceNormalized.toLowerCase() == targetNormalized.toLowerCase()) {
      throw const PdfEditFailure(
        'Refusing to overwrite the currently open input file directly. '
        'Save to a new file or use explicit overwrite.',
      );
    }

    final rawDoc = handle.rawDocument;
    // Ensure all pages are measured before assembling so page boxes remain exact.
    if (rawDoc.pages.any((p) => !p.isLoaded)) {
      await rawDoc.loadPagesProgressively<Object?>();
    }

    // Assemble into a fresh destination document when page edits are present so
    // pdfrx imports each page using its original native page index and rotation,
    // avoiding renumbered-index drift on multi-step delete/reorder sequences.
    final int bytesWritten;
    if (handle.hasUnsavedPageEdits) {
      final exportDoc = await pdfrx.PdfDocument.createNew(
        sourceName: 'save_${DateTime.now().microsecondsSinceEpoch}',
      );
      try {
        exportDoc.pages = rawDoc.pages;
        bytesWritten = await _writePdfSafely(
          exportDoc,
          outputPath,
          removeSecurity: removeSecurity,
        );
      } finally {
        await exportDoc.dispose();
      }
    } else {
      bytesWritten = await _writePdfSafely(
        rawDoc,
        outputPath,
        removeSecurity: removeSecurity,
      );
    }
    handle.markPageEditsSaved();

    return PdfEditOperationResult(
      outputFiles: [outputPath],
      totalPagesWritten: rawDoc.pages.length,
      totalBytesWritten: bytesWritten,
    );
  }

  @override
  Future<PdfEditOperationResult> mergeFiles(
    List<String> inputPaths,
    String outputPath, {
    PdfPasswordCallback? passwordCallback,
  }) async {
    if (inputPaths.length < 2) {
      throw const PdfEditFailure('Select at least two PDF files to merge.');
    }
    await engine.initialize();

    final openedDocs = <pdfrx.PdfDocument>[];
    final merged = await pdfrx.PdfDocument.createNew(
      sourceName: 'merge_${DateTime.now().microsecondsSinceEpoch}',
    );
    try {
      final combinedPages = <pdfrx.PdfPage>[];
      for (final path in inputPaths) {
        final doc = await _openSourceDocument(
          path,
          passwordCallback: passwordCallback,
        );
        openedDocs.add(doc);
        combinedPages.addAll(doc.pages);
      }

      if (combinedPages.isEmpty) {
        throw const PdfEditFailure('Selected PDFs contain no pages to merge.');
      }

      merged.pages = combinedPages;
      final bytes = await _writePdfSafely(merged, outputPath);
      return PdfEditOperationResult(
        outputFiles: [outputPath],
        totalPagesWritten: combinedPages.length,
        totalBytesWritten: bytes,
      );
    } finally {
      await merged.dispose();
      for (final doc in openedDocs) {
        await doc.dispose();
      }
    }
  }

  @override
  Future<PdfEditOperationResult> splitByRanges(
    String inputPath,
    List<List<int>> pageGroups,
    String outputDirectory, {
    String? baseName,
    PdfPasswordCallback? passwordCallback,
  }) async {
    if (pageGroups.isEmpty) {
      throw const PdfEditFailure('Specify at least one page range to split.');
    }
    await engine.initialize();

    final source = await _openSourceDocument(
      inputPath,
      passwordCallback: passwordCallback,
    );
    try {
      final totalPages = source.pages.length;
      for (final group in pageGroups) {
        if (group.isEmpty) {
          throw const PdfEditFailure('Split group cannot be empty.');
        }
        for (final p in group) {
          if (p < 1 || p > totalPages) {
            throw PdfEditFailure(
              'Page $p is out of bounds (document has $totalPages pages).',
            );
          }
        }
      }

      final prefix = _sanitizeBaseName(
        baseName ?? _stemFromPath(inputPath),
      );
      await Directory(outputDirectory).create(recursive: true);

      final outputFiles = <String>[];
      var totalPagesWritten = 0;
      var totalBytesWritten = 0;

      for (var i = 0; i < pageGroups.length; i++) {
        final group = pageGroups[i];
        final partNum = (i + 1).toString().padLeft(3, '0');
        final outPath =
            '$outputDirectory${Platform.pathSeparator}${prefix}_part_$partNum.pdf';
        final partDoc = await pdfrx.PdfDocument.createNew(
          sourceName: 'split_${i}_${DateTime.now().microsecondsSinceEpoch}',
        );
        try {
          partDoc.pages = [
            for (final pageNum in group) source.pages[pageNum - 1],
          ];
          final bytes = await _writePdfSafely(partDoc, outPath);
          outputFiles.add(outPath);
          totalPagesWritten += group.length;
          totalBytesWritten += bytes;
        } finally {
          await partDoc.dispose();
        }
      }

      return PdfEditOperationResult(
        outputFiles: outputFiles,
        totalPagesWritten: totalPagesWritten,
        totalBytesWritten: totalBytesWritten,
      );
    } finally {
      await source.dispose();
    }
  }

  @override
  Future<PdfEditOperationResult> splitEveryNPages(
    String inputPath,
    int pagesPerChunk,
    String outputDirectory, {
    String? baseName,
    PdfPasswordCallback? passwordCallback,
  }) async {
    if (pagesPerChunk < 1) {
      throw const PdfEditFailure('Pages per split must be at least 1.');
    }
    await engine.initialize();

    final source = await _openSourceDocument(
      inputPath,
      passwordCallback: passwordCallback,
    );
    final pageCount = source.pages.length;
    await source.dispose();

    final groups = <List<int>>[];
    for (var start = 1; start <= pageCount; start += pagesPerChunk) {
      final end = math.min(start + pagesPerChunk - 1, pageCount);
      groups.add([for (var p = start; p <= end; p++) p]);
    }

    return splitByRanges(
      inputPath,
      groups,
      outputDirectory,
      baseName: baseName,
      passwordCallback: passwordCallback,
    );
  }

  @override
  Future<PdfEditOperationResult> extractPages(
    String inputPath,
    List<int> pageNumbers,
    String outputPath, {
    PdfPasswordCallback? passwordCallback,
  }) async {
    if (pageNumbers.isEmpty) {
      throw const PdfEditFailure('Select at least one page to extract.');
    }
    await engine.initialize();

    final source = await _openSourceDocument(
      inputPath,
      passwordCallback: passwordCallback,
    );
    final extracted = await pdfrx.PdfDocument.createNew(
      sourceName: 'extract_${DateTime.now().microsecondsSinceEpoch}',
    );
    try {
      final totalPages = source.pages.length;
      for (final p in pageNumbers) {
        if (p < 1 || p > totalPages) {
          throw PdfEditFailure(
            'Page $p is out of bounds (document has $totalPages pages).',
          );
        }
      }

      extracted.pages = [
        for (final p in pageNumbers) source.pages[p - 1],
      ];
      final bytes = await _writePdfSafely(extracted, outputPath);
      return PdfEditOperationResult(
        outputFiles: [outputPath],
        totalPagesWritten: pageNumbers.length,
        totalBytesWritten: bytes,
      );
    } finally {
      await extracted.dispose();
      await source.dispose();
    }
  }

  Future<pdfrx.PdfDocument> _openSourceDocument(
    String filePath, {
    PdfPasswordCallback? passwordCallback,
  }) async {
    final file = File(filePath);
    if (!await file.exists()) {
      throw PdfEditFailure('File not found: $filePath');
    }
    var attemptNumber = 0;
    try {
      return await pdfrx.PdfDocument.openFile(
        filePath,
        useProgressiveLoading: false,
        firstAttemptByEmptyPassword: true,
        passwordProvider: passwordCallback == null
            ? null
            : () async {
                attemptNumber += 1;
                return passwordCallback(
                  PdfPasswordAttempt(
                    filePath: filePath,
                    attemptNumber: attemptNumber,
                  ),
                );
              },
      );
    } on pdfrx.PdfPasswordException catch (e) {
      throw PdfEditFailure(
        'Password required or cancelled for "${_stemFromPath(filePath)}.pdf".',
        cause: e,
        errorCode: e.errorCode,
      );
    } on pdfrx.PdfException catch (e) {
      throw PdfEditFailure(
        'Unable to read "${_stemFromPath(filePath)}.pdf": ${e.message}',
        cause: e,
        errorCode: e.errorCode,
      );
    }
  }

  /// Streams [doc] to a sibling temporary file before atomically replacing
  /// [outputPath], guaranteeing partial writes never corrupt destination files.
  Future<int> _writePdfSafely(
    pdfrx.PdfDocument doc,
    String outputPath, {
    bool removeSecurity = false,
  }) async {
    final outFile = File(outputPath);
    await outFile.parent.create(recursive: true);
    final tempPath =
        '${outFile.path}.${DateTime.now().microsecondsSinceEpoch}.tmp';
    final tempFile = File(tempPath);
    final raf = await tempFile.open(mode: FileMode.write);
    var totalWritten = 0;
    try {
      totalWritten = await doc.saveTo(
        (buffer, position) async {
          await raf.writeFrom(buffer);
          return buffer.length;
        },
        removeSecurity: removeSecurity,
      );
      await raf.flush();
    } catch (e) {
      await raf.close();
      if (await tempFile.exists()) {
        await tempFile.delete();
      }
      if (e is PdfEditFailure) rethrow;
      throw PdfEditFailure('Failed to write "$outputPath": $e', cause: e);
    }
    await raf.close();

    if (await outFile.exists()) {
      await outFile.delete();
    }
    await tempFile.rename(outputPath);
    return totalWritten;
  }

  String _stemFromPath(String path) {
    final name = File(path).uri.pathSegments.lastWhere(
      (s) => s.isNotEmpty,
      orElse: () => 'document',
    );
    final dot = name.lastIndexOf('.');
    return dot > 0 ? name.substring(0, dot) : name;
  }

  String _sanitizeBaseName(String name) {
    final cleaned = name.replaceAll(RegExp(r'[<>:"/\\|?*]'), '_').trim();
    return cleaned.isEmpty ? 'document' : cleaned;
  }
}
