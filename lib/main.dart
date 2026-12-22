import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'core/storage/app_preferences.dart';
import 'features/viewer/presentation/viewer_controller.dart';
import 'ui/desktop/desktop_shell.dart';
import 'ui/theme/app_theme.dart';
import 'ui/widgets/password_dialog.dart';

const MethodChannel _fileAssociationChannel = MethodChannel(
  'com.offlinepdf/file_association',
);

Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  final preferences = await AppPreferences.load();
  final initialFile = _extractInitialPdfPath(args);

  runApp(
    ProviderScope(
      overrides: [
        appPreferencesProvider.overrideWithValue(preferences),
      ],
      child: OfflinePdfApp(initialFilePath: initialFile),
    ),
  );
}

String? _extractInitialPdfPath(List<String> args) {
  for (final arg in args) {
    if (arg.startsWith('-')) continue;
    if (File(arg).existsSync()) {
      return arg;
    }
  }
  return null;
}

class OfflinePdfApp extends ConsumerStatefulWidget {
  const OfflinePdfApp({
    super.key,
    this.initialFilePath,
  });

  final String? initialFilePath;

  @override
  ConsumerState<OfflinePdfApp> createState() => _OfflinePdfAppState();
}

class _OfflinePdfAppState extends ConsumerState<OfflinePdfApp> {
  final GlobalKey<NavigatorState> _navigatorKey = GlobalKey<NavigatorState>();

  @override
  void initState() {
    super.initState();
    if (!kIsWeb && Platform.isMacOS) {
      _setupMacOsFileAssociation();
    }
  }

  void _setupMacOsFileAssociation() {
    _fileAssociationChannel.setMethodCallHandler((call) async {
      if (call.method == 'openFiles' && call.arguments is List) {
        final paths = (call.arguments as List).whereType<String>().toList();
        if (paths.isNotEmpty) {
          unawaited(_openFromAssociation(paths.first));
        }
      }
    });

    unawaited(() async {
      try {
        final initialFiles = await _fileAssociationChannel.invokeMethod<List>(
          'consumeInitialFiles',
        );
        if (initialFiles != null && initialFiles.isNotEmpty) {
          final first = initialFiles.whereType<String>().firstOrNull;
          if (first != null && first.isNotEmpty) {
            await _openFromAssociation(first);
          }
        }
      } catch (_) {}
    }());
  }

  Future<void> _openFromAssociation(String path) async {
    await ref.read(viewerControllerProvider.notifier).openDocument(
      path,
      passwordCallback: (attempt) async {
        final ctx = _navigatorKey.currentContext;
        if (ctx == null || !ctx.mounted) return null;
        return showPdfPasswordDialog(ctx, attempt);
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final themeMode = ref.watch(
      viewerControllerProvider.select((s) => s.themeMode),
    );

    return MaterialApp(
      navigatorKey: _navigatorKey,
      title: 'OfflinePDF',
      debugShowCheckedModeBanner: false,
      themeMode: themeMode,
      theme: AppTheme.light(),
      darkTheme: AppTheme.dark(),
      home: DesktopShell(initialFilePath: widget.initialFilePath),
    );
  }
}
