import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// Persisted metadata for a recently opened PDF document.
class RecentDocumentEntry {
  const RecentDocumentEntry({
    required this.path,
    required this.fileName,
    required this.lastPage,
    required this.lastOpenedEpochMs,
  });

  final String path;
  final String fileName;
  final int lastPage;
  final int lastOpenedEpochMs;

  Map<String, dynamic> toJson() => {
    'path': path,
    'fileName': fileName,
    'lastPage': lastPage,
    'lastOpenedEpochMs': lastOpenedEpochMs,
  };

  factory RecentDocumentEntry.fromJson(Map<String, dynamic> json) {
    return RecentDocumentEntry(
      path: json['path'] as String,
      fileName: json['fileName'] as String? ?? 'Document.pdf',
      lastPage: (json['lastPage'] as num?)?.toInt() ?? 1,
      lastOpenedEpochMs: (json['lastOpenedEpochMs'] as num?)?.toInt() ?? 0,
    );
  }
}

/// Offline-only persistence backed by [SharedPreferences].
class AppPreferences {
  AppPreferences(this._prefs);

  static const _keyRecentDocs = 'offline_pdf.recent_docs.v1';
  static const _keyThemeMode = 'offline_pdf.theme_mode.v1';
  static const _keySidebarWidth = 'offline_pdf.sidebar_width.v1';
  static const _keyPerfPanelVisible = 'offline_pdf.perf_panel_visible.v1';
  static const _keyLastPageMap = 'offline_pdf.last_page_map.v1';

  static const int maxRecentDocuments = 15;

  final SharedPreferences _prefs;

  static Future<AppPreferences> load() async {
    final prefs = await SharedPreferences.getInstance();
    return AppPreferences(prefs);
  }

  ThemeMode getThemeMode() {
    final raw = _prefs.getString(_keyThemeMode);
    switch (raw) {
      case 'light':
        return ThemeMode.light;
      case 'system':
        return ThemeMode.system;
      case 'dark':
      default:
        return ThemeMode.dark;
    }
  }

  Future<void> setThemeMode(ThemeMode mode) async {
    await _prefs.setString(_keyThemeMode, mode.name);
  }

  double getSidebarWidth() {
    final width = _prefs.getDouble(_keySidebarWidth) ?? 232.0;
    return width.clamp(180.0, 420.0);
  }

  Future<void> setSidebarWidth(double width) async {
    await _prefs.setDouble(_keySidebarWidth, width.clamp(180.0, 420.0));
  }

  bool getShowPerformancePanel({bool defaultValue = false}) {
    return _prefs.getBool(_keyPerfPanelVisible) ?? defaultValue;
  }

  Future<void> setShowPerformancePanel(bool visible) async {
    await _prefs.setBool(_keyPerfPanelVisible, visible);
  }

  List<RecentDocumentEntry> getRecentDocuments() {
    final raw = _prefs.getString(_keyRecentDocs);
    if (raw == null || raw.isEmpty) return const [];
    try {
      final decoded = jsonDecode(raw) as List<dynamic>;
      return decoded
          .whereType<Map<String, dynamic>>()
          .map(RecentDocumentEntry.fromJson)
          .toList(growable: false);
    } catch (_) {
      return const [];
    }
  }

  Future<List<RecentDocumentEntry>> recordOpenedDocument(
    String path, {
    required int pageNumber,
  }) async {
    final normalized = File(path).path;
    final fileName = File(normalized).uri.pathSegments.lastWhere(
      (s) => s.isNotEmpty,
      orElse: () => normalized,
    );

    final updated = <RecentDocumentEntry>[
      RecentDocumentEntry(
        path: normalized,
        fileName: fileName,
        lastPage: pageNumber < 1 ? 1 : pageNumber,
        lastOpenedEpochMs: DateTime.now().millisecondsSinceEpoch,
      ),
      ...getRecentDocuments().where((e) => e.path != normalized),
    ];

    final capped = updated.take(maxRecentDocuments).toList(growable: false);
    await _prefs.setString(
      _keyRecentDocs,
      jsonEncode(capped.map((e) => e.toJson()).toList(growable: false)),
    );
    await setLastPageForDocument(normalized, pageNumber);
    return capped;
  }

  Future<List<RecentDocumentEntry>> removeRecentDocument(String path) async {
    final updated = getRecentDocuments()
        .where((e) => e.path != path)
        .toList(growable: false);
    await _prefs.setString(
      _keyRecentDocs,
      jsonEncode(updated.map((e) => e.toJson()).toList(growable: false)),
    );
    return updated;
  }

  int getLastPageForDocument(String path) {
    final map = _loadLastPageMap();
    final page = map[File(path).path];
    return (page != null && page >= 1) ? page : 1;
  }

  Future<void> setLastPageForDocument(String path, int pageNumber) async {
    if (pageNumber < 1) return;
    final normalized = File(path).path;
    final map = _loadLastPageMap();
    map[normalized] = pageNumber;
    // Keep last-page map bounded so preferences remain tiny.
    if (map.length > 100) {
      final keys = map.keys.take(map.length - 100).toList(growable: false);
      for (final key in keys) {
        map.remove(key);
      }
    }
    await _prefs.setString(_keyLastPageMap, jsonEncode(map));
  }

  Map<String, int> _loadLastPageMap() {
    final raw = _prefs.getString(_keyLastPageMap);
    if (raw == null || raw.isEmpty) return <String, int>{};
    try {
      final decoded = jsonDecode(raw) as Map<String, dynamic>;
      return decoded.map(
        (key, value) => MapEntry(key, (value as num?)?.toInt() ?? 1),
      );
    } catch (_) {
      return <String, int>{};
    }
  }
}
