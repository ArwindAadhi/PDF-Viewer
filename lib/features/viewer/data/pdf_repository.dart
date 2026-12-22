import '../../../core/engine/pdf_document_handle.dart';
import '../../../core/engine/pdf_engine.dart';
import '../../../core/rendering/page_cache.dart';
import '../../../core/rendering/render_scheduler.dart';
import '../../../core/storage/app_preferences.dart';

/// Coordinates document access, cache invalidation, and offline preferences.
class PdfRepository {
  PdfRepository({
    required this._engine,
    required this._cache,
    required this._scheduler,
    required this._preferences,
  });

  final PdfEngine _engine;
  final PageCache _cache;
  final PdfRenderScheduler _scheduler;
  final AppPreferences _preferences;

  Future<PdfDocumentHandle> openFile(
    String filePath, {
    PdfPasswordCallback? passwordCallback,
    bool useProgressiveLoading = true,
  }) {
    return _engine.openFile(
      filePath,
      options: PdfOpenOptions(
        useProgressiveLoading: useProgressiveLoading,
        passwordCallback: passwordCallback,
      ),
    );
  }

  Future<void> closeDocument(PdfDocumentHandle handle) async {
    _scheduler.cancelDocument(handle.id);
    _cache.invalidateDocument(handle.id);
    await handle.dispose();
  }

  int getLastPageForDocument(String path) =>
      _preferences.getLastPageForDocument(path);

  Future<void> saveLastPageForDocument(String path, int pageNumber) =>
      _preferences.setLastPageForDocument(path, pageNumber);

  Future<List<RecentDocumentEntry>> recordOpenedDocument(
    String path, {
    required int pageNumber,
  }) => _preferences.recordOpenedDocument(path, pageNumber: pageNumber);

  List<RecentDocumentEntry> getRecentDocuments() =>
      _preferences.getRecentDocuments();

  Future<List<RecentDocumentEntry>> removeRecentDocument(String path) =>
      _preferences.removeRecentDocument(path);
}
