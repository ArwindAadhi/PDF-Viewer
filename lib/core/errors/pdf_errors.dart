/// Typed, user-presentable failure hierarchy for OfflinePDF document operations.
sealed class PdfFailure implements Exception {
  const PdfFailure(this.message, {this.cause, this.errorCode});

  /// Human-readable message suitable for displaying in the UI.
  final String message;

  /// Optional underlying exception or error object for diagnostics.
  final Object? cause;

  /// Optional native engine error code.
  final int? errorCode;

  @override
  String toString() => '$runtimeType: $message';
}

/// Thrown when the target PDF file does not exist or cannot be read on disk.
final class PdfFileNotFoundFailure extends PdfFailure {
  const PdfFileNotFoundFailure(super.message, {super.cause, super.errorCode});
}

/// Thrown when opening an encrypted PDF fails because the user cancelled the
/// password prompt or supplied an incorrect password.
final class PdfPasswordRequiredFailure extends PdfFailure {
  const PdfPasswordRequiredFailure(
    super.message, {
    this.wasCancelled = false,
    super.cause,
    super.errorCode,
  });

  final bool wasCancelled;
}

/// Thrown when the selected file is not a valid PDF document (e.g., wrong header
/// or unsupported/empty file).
final class PdfInvalidFileFailure extends PdfFailure {
  const PdfInvalidFileFailure(super.message, {super.cause, super.errorCode});
}

/// Thrown when a PDF has severe structural or cross-reference damage that
/// cannot be recovered by the engine.
final class PdfCorruptedFailure extends PdfFailure {
  const PdfCorruptedFailure(super.message, {super.cause, super.errorCode});
}

/// Thrown when a PDF uses an unsupported security handler or forbids access.
final class PdfSecurityFailure extends PdfFailure {
  const PdfSecurityFailure(super.message, {super.cause, super.errorCode});
}

/// Thrown when rendering a specific page fails.
final class PdfRenderFailure extends PdfFailure {
  const PdfRenderFailure(
    super.message, {
    required this.pageNumber,
    super.cause,
    super.errorCode,
  });

  final int pageNumber;
}

/// Thrown for unexpected PDF engine or lifecycle errors.
final class PdfEngineFailure extends PdfFailure {
  const PdfEngineFailure(super.message, {super.cause, super.errorCode});
}

/// Thrown when a page-editing, merge, split, or save operation fails or
/// receives invalid parameters.
final class PdfEditFailure extends PdfFailure {
  const PdfEditFailure(super.message, {super.cause, super.errorCode});
}
