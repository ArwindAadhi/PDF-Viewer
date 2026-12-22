import 'package:material_ui/material_ui.dart';

/// Minimal, low-overhead light and dark themes for OfflinePDF.
abstract final class AppTheme {
  static const _accent = Color(0xFF3B82F6);

  static ThemeData dark() {
    const surface = Color(0xFF141619);
    const panel = Color(0xFF1C1F24);
    const canvas = Color(0xFF0E1013);
    const border = Color(0xFF2B3038);

    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.dark,
      colorScheme: const ColorScheme.dark(
        primary: _accent,
        surface: surface,
        surfaceContainerHighest: panel,
        outlineVariant: border,
      ),
      scaffoldBackgroundColor: canvas,
      dividerColor: border,
      cardColor: panel,
      appBarTheme: const AppBarTheme(
        backgroundColor: surface,
        foregroundColor: Color(0xFFE5E7EB),
        elevation: 0,
      ),
      tooltipTheme: const TooltipThemeData(
        waitDuration: Duration(milliseconds: 450),
      ),
      textTheme: const TextTheme(
        bodyMedium: TextStyle(fontSize: 13, color: Color(0xFFE5E7EB)),
        bodySmall: TextStyle(fontSize: 12, color: Color(0xFF9CA3AF)),
      ),
    );
  }

  static ThemeData light() {
    const surface = Color(0xFFF8F9FB);
    const panel = Color(0xFFFFFFFF);
    const canvas = Color(0xFFE5E7EB);
    const border = Color(0xFFD1D5DB);

    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.light,
      colorScheme: const ColorScheme.light(
        primary: _accent,
        surface: surface,
        surfaceContainerHighest: panel,
        outlineVariant: border,
      ),
      scaffoldBackgroundColor: canvas,
      dividerColor: border,
      cardColor: panel,
      appBarTheme: const AppBarTheme(
        backgroundColor: surface,
        foregroundColor: Color(0xFF111827),
        elevation: 0,
      ),
      tooltipTheme: const TooltipThemeData(
        waitDuration: Duration(milliseconds: 450),
      ),
      textTheme: const TextTheme(
        bodyMedium: TextStyle(fontSize: 13, color: Color(0xFF111827)),
        bodySmall: TextStyle(fontSize: 12, color: Color(0xFF4B5563)),
      ),
    );
  }
}
