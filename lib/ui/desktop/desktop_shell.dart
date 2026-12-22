import 'dart:async';
import 'dart:io';

import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_picker/file_picker.dart';
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/editor/pdf_editor.dart';
import '../../features/tools/presentation/merge_split_dialogs.dart';
import '../../features/tools/presentation/page_tools_controller.dart';
import '../../features/tools/presentation/page_tools_panel.dart';
import '../../features/viewer/domain/viewer_state.dart';
import '../../features/viewer/presentation/pdf_viewport.dart';
import '../../features/viewer/presentation/viewer_controller.dart';
import '../widgets/empty_state_view.dart';
import '../widgets/password_dialog.dart';
import '../widgets/performance_panel.dart';
import '../widgets/sidebar_panel.dart';
import '../widgets/toolbar.dart';

/// Main desktop workspace shell for Windows and macOS.
///
/// Hosts the compact top toolbar, collapsible/resizable left sidebar,
/// main PDF viewport, drag-and-drop file handling, keyboard shortcuts,
/// context menu, and optional performance metrics overlay.
class DesktopShell extends ConsumerStatefulWidget {
  const DesktopShell({
    super.key,
    this.initialFilePath,
    this.filePickerOverride,
    this.enableDesktopDrop = true,
  });

  final String? initialFilePath;
  final Future<String?> Function()? filePickerOverride;
  final bool enableDesktopDrop;

  @override
  ConsumerState<DesktopShell> createState() => _DesktopShellState();
}

class _DesktopShellState extends ConsumerState<DesktopShell>
    with WidgetsBindingObserver {
  bool _isDraggingOver = false;
  Uint8List? _activeMacOsBookmark;
  final FocusNode _rootFocusNode = FocusNode(debugLabel: 'OfflinePdfRoot');

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    if (widget.initialFilePath != null &&
        widget.initialFilePath!.isNotEmpty) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          unawaited(_openFilePath(widget.initialFilePath!));
        }
      });
    }
  }

  @override
  void didHaveMemoryPressure() {
    super.didHaveMemoryPressure();
    ref.read(viewerControllerProvider.notifier).handleMemoryPressure();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _releaseBookmarkIfAny();
    _rootFocusNode.dispose();
    super.dispose();
  }

  void _releaseBookmarkIfAny() {
    final bookmark = _activeMacOsBookmark;
    _activeMacOsBookmark = null;
    if (bookmark != null && Platform.isMacOS) {
      unawaited(
        DesktopDrop.instance.stopAccessingSecurityScopedResource(
          bookmark: bookmark,
        ),
      );
    }
  }

  Future<void> _pickAndOpenFile() async {
    String? path;
    if (widget.filePickerOverride != null) {
      path = await widget.filePickerOverride!();
    } else {
      final file = await FilePicker.pickFile(
        dialogTitle: 'Open PDF Document',
        type: FileType.custom,
        allowedExtensions: const ['pdf'],
      );
      path = file?.path;
    }
    if (path != null && path.isNotEmpty && mounted) {
      _releaseBookmarkIfAny();
      await _openFilePath(path);
    }
  }

  Future<bool> _confirmDiscardIfDirty() async {
    final state = ref.read(viewerControllerProvider);
    if (!state.hasDocument || !state.hasUnsavedEdits) return true;

    final discard = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Unsaved Page Changes'),
        content: const Text(
          'You have unsaved page rotations, deletions, or reorderings. '
          'Discard these changes?',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Discard'),
          ),
        ],
      ),
    );
    return discard ?? false;
  }

  Future<void> _closeDocumentWithPrompt() async {
    if (!await _confirmDiscardIfDirty() || !mounted) return;
    await ref.read(viewerControllerProvider.notifier).closeDocument();
  }

  Future<void> _openFilePath(String path) async {
    if (!await _confirmDiscardIfDirty() || !mounted) return;
    await ref.read(viewerControllerProvider.notifier).openDocument(
      path,
      passwordCallback: (attempt) async {
        if (!mounted) return null;
        return showPdfPasswordDialog(context, attempt);
      },
    );
    if (mounted) {
      _rootFocusNode.requestFocus();
    }
  }

  Future<void> _saveAsFromShortcut() async {
    final doc = ref.read(viewerControllerProvider).document;
    if (doc == null || !mounted) return;
    final name = File(doc.sourcePath).uri.pathSegments.lastWhere(
      (s) => s.isNotEmpty,
      orElse: () => 'document.pdf',
    );
    final dot = name.lastIndexOf('.');
    final stem = dot > 0 ? name.substring(0, dot) : name;
    final dest = await showSavePdfDestinationDialog(
      context,
      title: 'Save As New PDF',
      defaultDirectory: File(doc.sourcePath).parent.path,
      defaultFileName: '${stem}_edited.pdf',
      forbiddenOverwritePath: doc.sourcePath,
    );
    if (dest != null && mounted) {
      final result = await ref
          .read(pageToolsControllerProvider.notifier)
          .saveAs(dest);
      if (result != null && mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Saved to ${result.outputFiles.first}')),
        );
      }
    }
  }

  Future<void> _openMergeDialog() async {
    final doc = ref.read(viewerControllerProvider).document;
    final res = await showMergePdfsDialog(
      context,
      activeFilePath: doc?.sourcePath,
    );
    if (res == null || !mounted) return;
    final result = await ref
        .read(pageToolsControllerProvider.notifier)
        .mergeFiles(
          res.inputPaths,
          res.outputPath,
          passwordCallback: (attempt) async {
            if (!mounted) return null;
            return showPdfPasswordDialog(context, attempt);
          },
        );
    if (result != null && mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            'Merged ${result.totalPagesWritten} pages to ${result.outputFiles.first}',
          ),
        ),
      );
    }
  }

  Future<void> _handleDrop(DropDoneDetails details) async {
    setState(() => _isDraggingOver = false);
    if (details.files.isEmpty) return;

    final dropped = details.files.firstWhere(
      (f) => f.path.toLowerCase().endsWith('.pdf'),
      orElse: () => details.files.first,
    );

    _releaseBookmarkIfAny();
    final bookmark = dropped.extraAppleBookmark;
    if (Platform.isMacOS && bookmark != null && bookmark.isNotEmpty) {
      await DesktopDrop.instance.startAccessingSecurityScopedResource(
        bookmark: bookmark,
      );
      _activeMacOsBookmark = bookmark;
    }

    if (dropped.path.isNotEmpty && mounted) {
      await _openFilePath(dropped.path);
    }
  }

  Future<void> _showContextMenu(Offset globalPosition) async {
    final state = ref.read(viewerControllerProvider);
    final controller = ref.read(viewerControllerProvider.notifier);
    final overlay = Overlay.of(context).context.findRenderObject() as RenderBox?;
    if (overlay == null) return;

    final selected = await showMenu<String>(
      context: context,
      position: RelativeRect.fromRect(
        globalPosition & const Size(1, 1),
        Offset.zero & overlay.size,
      ),
      items: [
        if (state.textSelection != null &&
            state.textSelection!.selectedText.isNotEmpty)
          const PopupMenuItem(
            value: 'copy',
            child: Text('Copy Selected Text'),
          ),
        if (state.hasDocument) ...[
          const PopupMenuItem(value: 'fitWidth', child: Text('Fit Width')),
          const PopupMenuItem(value: 'fitPage', child: Text('Fit Page')),
          PopupMenuItem(
            value: 'viewMode',
            child: Text(
              state.viewMode == PdfViewMode.continuous
                  ? 'Single Page View'
                  : 'Continuous Scroll View',
            ),
          ),
          const PopupMenuDivider(),
          const PopupMenuItem(value: 'prevPage', child: Text('Previous Page')),
          const PopupMenuItem(value: 'nextPage', child: Text('Next Page')),
          const PopupMenuDivider(),
          const PopupMenuItem(
            value: 'rotateCw',
            child: Text('Rotate Page Right 90°'),
          ),
          const PopupMenuItem(
            value: 'rotateCcw',
            child: Text('Rotate Page Left 90°'),
          ),
          if (state.pageCount > 1)
            const PopupMenuItem(
              value: 'deletePage',
              child: Text('Delete Current Page'),
            ),
          const PopupMenuDivider(),
        ],
        const PopupMenuItem(value: 'open', child: Text('Open PDF...')),
      ],
    );

    if (!mounted || selected == null) return;
    switch (selected) {
      case 'copy':
        final copied = await controller.copySelectedText();
        if (copied && mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(
              content: Text('Copied selection to clipboard'),
              duration: Duration(seconds: 1),
            ),
          );
        }
      case 'fitWidth':
        controller.setFitMode(PdfFitMode.fitWidth);
      case 'fitPage':
        controller.setFitMode(PdfFitMode.fitPage);
      case 'viewMode':
        controller.toggleViewMode();
      case 'prevPage':
        controller.previousPage();
      case 'nextPage':
        controller.nextPage();
      case 'rotateCw':
        await ref
            .read(pdfEditorProvider)
            .rotatePages(
              state.document!,
              {state.currentPage},
              PdfRotationDelta.cw90,
            );
        controller.refreshUnsavedFlag();
      case 'rotateCcw':
        await ref
            .read(pdfEditorProvider)
            .rotatePages(
              state.document!,
              {state.currentPage},
              PdfRotationDelta.ccw90,
            );
        controller.refreshUnsavedFlag();
      case 'deletePage':
        await ref
            .read(pdfEditorProvider)
            .deletePages(state.document!, {state.currentPage});
        controller.refreshUnsavedFlag();
      case 'open':
        unawaited(_pickAndOpenFile());
    }
  }

  Map<ShortcutActivator, VoidCallback> _buildShortcuts() {
    final controller = ref.read(viewerControllerProvider.notifier);
    final useMeta = !kIsWeb && Platform.isMacOS;

    SingleActivator mod(LogicalKeyboardKey key, {bool shift = false}) {
      return SingleActivator(
        key,
        control: !useMeta,
        meta: useMeta,
        shift: shift,
      );
    }

    return <ShortcutActivator, VoidCallback>{
      mod(LogicalKeyboardKey.keyO): () => unawaited(_pickAndOpenFile()),
      mod(LogicalKeyboardKey.keyS): () => unawaited(_saveAsFromShortcut()),
      mod(LogicalKeyboardKey.keyW): () => unawaited(_closeDocumentWithPrompt()),
      mod(LogicalKeyboardKey.keyB): controller.toggleSidebar,
      mod(LogicalKeyboardKey.keyT): controller.toggleToolsPanel,
      mod(LogicalKeyboardKey.keyP, shift: true):
          controller.togglePerformancePanel,
      mod(LogicalKeyboardKey.equal): controller.zoomIn,
      mod(LogicalKeyboardKey.numpadAdd): controller.zoomIn,
      mod(LogicalKeyboardKey.minus): controller.zoomOut,
      mod(LogicalKeyboardKey.numpadSubtract): controller.zoomOut,
      mod(LogicalKeyboardKey.digit0): () =>
          controller.setFitMode(PdfFitMode.fitWidth),
      mod(LogicalKeyboardKey.digit1): () =>
          controller.setFitMode(PdfFitMode.fitPage),
      mod(LogicalKeyboardKey.keyC): () => unawaited(controller.copySelectedText()),
      const SingleActivator(LogicalKeyboardKey.arrowRight): controller.nextPage,
      const SingleActivator(LogicalKeyboardKey.pageDown): controller.nextPage,
      const SingleActivator(LogicalKeyboardKey.arrowLeft):
          controller.previousPage,
      const SingleActivator(LogicalKeyboardKey.pageUp): controller.previousPage,
      const SingleActivator(LogicalKeyboardKey.home): controller.firstPage,
      const SingleActivator(LogicalKeyboardKey.end): controller.lastPage,
    };
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(viewerControllerProvider);
    final controller = ref.read(viewerControllerProvider.notifier);
    final theme = Theme.of(context);

    Widget content = Scaffold(
      body: Column(
        children: [
          ViewerToolbar(
            onOpenFile: () => unawaited(_pickAndOpenFile()),
            onOpenRecentFile: (path) => unawaited(_openFilePath(path)),
            onMergeFiles: () => unawaited(_openMergeDialog()),
            onCloseDocument: () => unawaited(_closeDocumentWithPrompt()),
          ),
          if (state.errorMessage != null)
            MaterialBanner(
              content: Text(state.errorMessage!),
              leading: Icon(
                Icons.error_outline,
                color: theme.colorScheme.error,
              ),
              actions: [
                TextButton(
                  onPressed: controller.clearError,
                  child: const Text('Dismiss'),
                ),
              ],
            ),
          Expanded(
            child: Stack(
              children: [
                Row(
                  children: [
                    if (state.hasDocument && state.isSidebarOpen) ...[
                      const SidebarPanel(),
                      MouseRegion(
                        cursor: SystemMouseCursors.resizeColumn,
                        child: GestureDetector(
                          behavior: HitTestBehavior.translucent,
                          onHorizontalDragUpdate: (details) {
                            controller.updateSidebarWidth(
                              state.sidebarWidth + details.delta.dx,
                            );
                          },
                          child: const SizedBox(width: 5, height: double.infinity),
                        ),
                      ),
                    ],
                    Expanded(
                      child: state.hasDocument
                          ? PdfViewport(
                              document: state.document!,
                              onShowContextMenu: (pos) =>
                                  unawaited(_showContextMenu(pos)),
                            )
                          : EmptyStateView(
                              onOpenFile: () => unawaited(_pickAndOpenFile()),
                              onOpenPath: (path) => unawaited(_openFilePath(path)),
                            ),
                    ),
                    if (state.hasDocument && state.isToolsPanelOpen)
                      const PageToolsPanel(),
                  ],
                ),
                if (state.isOpening)
                  Container(
                    color: Colors.black.withValues(alpha: 0.25),
                    alignment: Alignment.center,
                    child: const CircularProgressIndicator(),
                  ),
                if (state.showPerformancePanel)
                  const Positioned(
                    right: 14,
                    bottom: 14,
                    child: PerformancePanel(),
                  ),
                if (_isDraggingOver)
                  IgnorePointer(
                    child: Container(
                      color: theme.colorScheme.primary.withValues(alpha: 0.14),
                      alignment: Alignment.center,
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 24,
                          vertical: 16,
                        ),
                        decoration: BoxDecoration(
                          color: theme.colorScheme.surface,
                          borderRadius: BorderRadius.circular(10),
                          border: Border.all(
                            color: theme.colorScheme.primary,
                            width: 2,
                          ),
                        ),
                        child: const Text(
                          'Drop PDF to open',
                          style: TextStyle(
                            fontSize: 15,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );

    if (widget.enableDesktopDrop) {
      content = DropTarget(
        onDragEntered: (_) => setState(() => _isDraggingOver = true),
        onDragExited: (_) => setState(() => _isDraggingOver = false),
        onDragDone: (details) => unawaited(_handleDrop(details)),
        child: content,
      );
    }

    return CallbackShortcuts(
      bindings: _buildShortcuts(),
      child: Focus(
        focusNode: _rootFocusNode,
        autofocus: true,
        child: content,
      ),
    );
  }
}
