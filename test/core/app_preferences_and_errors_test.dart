import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:offline_pdf/core/errors/pdf_errors.dart';
import 'package:offline_pdf/core/storage/app_preferences.dart';
import 'package:shared_preferences/shared_preferences.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('AppPreferences', () {
    test('persists recent documents, last page per document, and theme', () async {
      SharedPreferences.setMockInitialValues({});
      final prefs = await AppPreferences.load();

      expect(prefs.getThemeMode(), ThemeMode.dark);
      await prefs.setThemeMode(ThemeMode.light);
      expect(prefs.getThemeMode(), ThemeMode.light);

      await prefs.recordOpenedDocument(r'C:\docs\a.pdf', pageNumber: 4);
      await prefs.recordOpenedDocument(r'C:\docs\b.pdf', pageNumber: 9);

      final recent = prefs.getRecentDocuments();
      expect(recent.length, 2);
      expect(recent.first.fileName, 'b.pdf');
      expect(prefs.getLastPageForDocument(r'C:\docs\a.pdf'), 4);
      expect(prefs.getLastPageForDocument(r'C:\docs\b.pdf'), 9);

      await prefs.setLastPageForDocument(r'C:\docs\a.pdf', 17);
      expect(prefs.getLastPageForDocument(r'C:\docs\a.pdf'), 17);

      await prefs.removeRecentDocument(r'C:\docs\b.pdf');
      expect(prefs.getRecentDocuments().length, 1);
    });
  });

  group('PdfFailure', () {
    test('exposes structured fields cleanly', () {
      const f = PdfPasswordRequiredFailure('Need password', wasCancelled: true);
      expect(f.wasCancelled, isTrue);
      expect(f.message, 'Need password');

      const r = PdfRenderFailure('Render failed', pageNumber: 3, errorCode: 6);
      expect(r.pageNumber, 3);
      expect(r.errorCode, 6);
    });
  });
}
