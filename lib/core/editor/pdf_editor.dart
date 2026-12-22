import '../engine/pdf_document_handle.dart';
import '../engine/pdf_engine.dart';
import '../errors/pdf_errors.dart';

export '../errors/pdf_errors.dart' show PdfEditFailure;

/// Supported page rotation increments.
enum PdfRotationDelta {
  cw90,
  ccw90,
  deg180,
}

/// Summary of a completed PDF save, merge, split, or extract operation.
class PdfEditOperationResult {
  const PdfEditOperationResult({
    required this.outputFiles,
    required this.totalPagesWritten,
    required this.totalBytesWritten,
  });

  final List<String> outputFiles;
  final int totalPagesWritten;
  final int totalBytesWritten;
}

/// Parses and validates human-entered 1-based page numbers and ranges.
abstract final class PageRangeParser {
  /// Parses a single selection expression such as `"1-3, 5, 8-10"` into an
  /// ordered, deduplicated list of 1-based page numbers within `[1, maxPage]`.
  static List<int> parsePageList(String input, {required int maxPage}) {
    if (maxPage < 1) {
      throw const PdfEditFailure('Document contains no pages.');
    }
    final trimmed = input.trim();
    if (trimmed.isEmpty) {
      throw const PdfEditFailure('Enter at least one page number or range.');
    }

    final seen = <int>{};
    final result = <int>[];
    for (final rawToken in trimmed.split(',')) {
      final token = rawToken.trim();
      if (token.isEmpty) {
        throw const PdfEditFailure('Empty segment in page range expression.');
      }
      _expandRangeToken(token, maxPage, (page) {
        if (seen.add(page)) {
          result.add(page);
        }
      });
    }

    if (result.isEmpty) {
      throw const PdfEditFailure('No valid pages found in range.');
    }
    return result;
  }

  /// Parses split groups into separate page lists (one output PDF per group).
  ///
  /// Uses `;` as group separator when present (e.g. `"1-3, 5; 4, 6-8"`), or
  /// `,` when `;` is absent (e.g. `"1-3, 4-6"` produces two output PDFs).
  static List<List<int>> parseSplitGroups(
    String input, {
    required int maxPage,
  }) {
    if (maxPage < 1) {
      throw const PdfEditFailure('Document contains no pages.');
    }
    final trimmed = input.trim();
    if (trimmed.isEmpty) {
      throw const PdfEditFailure(
        'Enter page ranges to split (e.g. "1-3, 4-6").',
      );
    }

    final rawGroups = trimmed.contains(';')
        ? trimmed.split(';')
        : trimmed.split(',');

    final groups = <List<int>>[];
    for (final rawGroup in rawGroups) {
      final groupText = rawGroup.trim();
      if (groupText.isEmpty) continue;
      final pages = parsePageList(groupText, maxPage: maxPage);
      groups.add(pages);
    }

    if (groups.isEmpty) {
      throw const PdfEditFailure('No valid page groups specified.');
    }
    return groups;
  }

  static void _expandRangeToken(
    String token,
    int maxPage,
    void Function(int page) onPage,
  ) {
    if (!token.contains('-')) {
      final page = int.tryParse(token);
      if (page == null || page < 1 || page > maxPage) {
        throw PdfEditFailure(
          'Page "$token" is out of bounds (valid: 1–$maxPage).',
        );
      }
      onPage(page);
      return;
    }

    final parts = token.split('-');
    if (parts.length != 2) {
      throw PdfEditFailure('Invalid page range "$token".');
    }
    final start = int.tryParse(parts[0].trim());
    final end = int.tryParse(parts[1].trim());
    if (start == null || end == null) {
      throw PdfEditFailure('Invalid page numbers in range "$token".');
    }
    if (start < 1 || end > maxPage || start > end) {
      throw PdfEditFailure(
        'Range "$token" is invalid (valid: 1–$maxPage with start <= end).',
      );
    }
    for (var p = start; p <= end; p++) {
      onPage(p);
    }
  }
}

/// Engine-agnostic abstraction for modifying PDF page structure and creating
/// derived PDF files without mutating original source files in place unless
/// explicitly requested by the caller.
abstract interface class PdfEditor {
  /// Returns true if [document] has uncommitted in-memory page edits.
  bool hasUnsavedChanges(PdfDocumentHandle document);

  /// Rotates [pageNumbers] (1-based) in memory on [document].
  Future<void> rotatePages(
    PdfDocumentHandle document,
    Set<int> pageNumbers,
    PdfRotationDelta delta,
  );

  /// Deletes [pageNumbers] (1-based) in memory from [document].
  /// At least one page must remain in the document.
  Future<void> deletePages(
    PdfDocumentHandle document,
    Set<int> pageNumbers,
  );

  /// Reorders [document] pages using [newOrderOneBased], a permutation of
  /// `1..document.pageCount`.
  Future<void> reorderPages(
    PdfDocumentHandle document,
    List<int> newOrderOneBased,
  );

  /// Saves [document] (including any in-memory rotations, deletions, or
  /// reorderings) to [outputPath] via safe temporary-file streaming.
  Future<PdfEditOperationResult> saveAs(
    PdfDocumentHandle document,
    String outputPath, {
    bool removeSecurity = false,
  });

  /// Merges [inputPaths] in order into a new PDF at [outputPath].
  Future<PdfEditOperationResult> mergeFiles(
    List<String> inputPaths,
    String outputPath, {
    PdfPasswordCallback? passwordCallback,
  });

  /// Splits [inputPath] into separate PDFs in [outputDirectory], one file per
  /// group in [pageGroups].
  Future<PdfEditOperationResult> splitByRanges(
    String inputPath,
    List<List<int>> pageGroups,
    String outputDirectory, {
    String? baseName,
    PdfPasswordCallback? passwordCallback,
  });

  /// Splits [inputPath] into consecutive chunks of [pagesPerChunk] pages inside
  /// [outputDirectory].
  Future<PdfEditOperationResult> splitEveryNPages(
    String inputPath,
    int pagesPerChunk,
    String outputDirectory, {
    String? baseName,
    PdfPasswordCallback? passwordCallback,
  });

  /// Extracts [pageNumbers] (1-based) from [inputPath] into a new PDF at
  /// [outputPath].
  Future<PdfEditOperationResult> extractPages(
    String inputPath,
    List<int> pageNumbers,
    String outputPath, {
    PdfPasswordCallback? passwordCallback,
  });
}
