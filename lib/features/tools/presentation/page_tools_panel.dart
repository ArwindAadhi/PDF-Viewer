import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../core/editor/pdf_editor.dart';
import '../../viewer/presentation/viewer_controller.dart';
import '../../../ui/widgets/password_dialog.dart';
import 'merge_split_dialogs.dart';
import 'page_tools_controller.dart';

/// Optional right-side panel for Phase 2 page manipulation:
/// rotate, delete, reorder, extract, split, merge, Save As, and Overwrite.
class PageToolsPanel extends ConsumerStatefulWidget {
  const PageToolsPanel({super.key});

  @override
  ConsumerState<PageToolsPanel> createState() => _PageToolsPanelState();
}

class _PageToolsPanelState extends ConsumerState<PageToolsPanel> {
  final TextEditingController _rangeController = TextEditingController();

  @override
  void dispose() {
    _rangeController.dispose();
    super.dispose();
  }

  String _defaultOutputStem(String sourcePath, String suffix) {
    final name = File(sourcePath).uri.pathSegments.lastWhere(
      (s) => s.isNotEmpty,
      orElse: () => 'document.pdf',
    );
    final dot = name.lastIndexOf('.');
    final stem = dot > 0 ? name.substring(0, dot) : name;
    return '${stem}_$suffix.pdf';
  }

  Future<void> _saveAs() async {
    final doc = ref.read(viewerControllerProvider).document;
    if (doc == null) return;
    final dest = await showSavePdfDestinationDialog(
      context,
      title: 'Save As New PDF',
      defaultDirectory: File(doc.sourcePath).parent.path,
      defaultFileName: _defaultOutputStem(doc.sourcePath, 'edited'),
      forbiddenOverwritePath: doc.sourcePath,
    );
    if (dest != null && mounted) {
      await ref.read(pageToolsControllerProvider.notifier).saveAs(dest);
    }
  }

  Future<void> _overwriteOriginal() async {
    final doc = ref.read(viewerControllerProvider).document;
    if (doc == null) return;
    final confirmed = await showOverwriteConfirmDialog(context, doc.sourcePath);
    if (!confirmed || !mounted) return;

    await ref.read(pageToolsControllerProvider.notifier).overwriteOriginal(
      passwordCallback: (attempt) async {
        if (!mounted) return null;
        return showPdfPasswordDialog(context, attempt);
      },
    );
  }

  Future<void> _extractSelected() async {
    final doc = ref.read(viewerControllerProvider).document;
    if (doc == null) return;
    final dest = await showSavePdfDestinationDialog(
      context,
      title: 'Extract Selected Pages',
      defaultDirectory: File(doc.sourcePath).parent.path,
      defaultFileName: _defaultOutputStem(doc.sourcePath, 'extracted'),
      forbiddenOverwritePath: doc.sourcePath,
    );
    if (dest != null && mounted) {
      await ref.read(pageToolsControllerProvider.notifier).extractSelectedTo(
        dest,
        passwordCallback: (attempt) async {
          if (!mounted) return null;
          return showPdfPasswordDialog(context, attempt);
        },
      );
    }
  }

  Future<void> _mergePdfs() async {
    final doc = ref.read(viewerControllerProvider).document;
    final res = await showMergePdfsDialog(
      context,
      activeFilePath: doc?.sourcePath,
    );
    if (res == null || !mounted) return;
    await ref.read(pageToolsControllerProvider.notifier).mergeFiles(
      res.inputPaths,
      res.outputPath,
      passwordCallback: (attempt) async {
        if (!mounted) return null;
        return showPdfPasswordDialog(context, attempt);
      },
    );
  }

  Future<void> _splitPdf() async {
    final viewer = ref.read(viewerControllerProvider);
    final doc = viewer.document;
    if (doc == null) return;

    final res = await showSplitPdfDialog(
      context,
      sourcePath: doc.sourcePath,
      pageCount: viewer.pageCount,
    );
    if (res == null || !mounted) return;

    final tools = ref.read(pageToolsControllerProvider.notifier);
    if (res.mode == SplitDialogMode.byRanges && res.rangeExpression != null) {
      await tools.splitByRanges(
        doc.sourcePath,
        res.rangeExpression!,
        res.outputDirectory,
        passwordCallback: (attempt) async {
          if (!mounted) return null;
          return showPdfPasswordDialog(context, attempt);
        },
      );
    } else if (res.pagesPerChunk != null) {
      await tools.splitEveryN(
        doc.sourcePath,
        res.pagesPerChunk!,
        res.outputDirectory,
        passwordCallback: (attempt) async {
          if (!mounted) return null;
          return showPdfPasswordDialog(context, attempt);
        },
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final viewer = ref.watch(viewerControllerProvider);
    final tools = ref.watch(pageToolsControllerProvider);
    final toolsCtrl = ref.read(pageToolsControllerProvider.notifier);
    final viewerCtrl = ref.read(viewerControllerProvider.notifier);
    final doc = viewer.document;

    if (doc == null || !viewer.isToolsPanelOpen) {
      return const SizedBox.shrink();
    }

    final theme = Theme.of(context);
    final pages = doc.pages;
    final targetCount = tools.selectedPages.isNotEmpty
        ? tools.selectedPages.length
        : 1;

    return Container(
      width: 304,
      decoration: BoxDecoration(
        color: theme.colorScheme.surface,
        border: Border(
          left: BorderSide(color: theme.dividerColor, width: 1),
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 10, 6, 8),
            child: Row(
              children: [
                Flexible(
                  child: Text(
                    'Page Tools',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: theme.textTheme.bodyMedium?.copyWith(
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
                if (viewer.hasUnsavedEdits) ...[
                  const SizedBox(width: 6),
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 5,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: theme.colorScheme.primary.withValues(alpha: 0.16),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(
                      'Unsaved',
                      style: theme.textTheme.bodySmall?.copyWith(
                        fontSize: 10,
                        color: theme.colorScheme.primary,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                ],
                const Spacer(),
                IconButton(
                  tooltip: 'Close Tools Panel',
                  icon: const Icon(Icons.close, size: 16),
                  onPressed: viewerCtrl.toggleToolsPanel,
                  constraints: const BoxConstraints.tightFor(
                    width: 28,
                    height: 28,
                  ),
                  padding: EdgeInsets.zero,
                ),
              ],
            ),
          ),
          Divider(height: 1, color: theme.dividerColor),
          if (tools.isBusy) const LinearProgressIndicator(minHeight: 2),
          if (tools.errorMessage != null)
            _BannerStrip(
              message: tools.errorMessage!,
              isError: true,
              onDismiss: toolsCtrl.clearMessages,
            )
          else if (tools.statusMessage != null)
            _BannerStrip(
              message: tools.statusMessage!,
              isError: false,
              onDismiss: toolsCtrl.clearMessages,
            ),
          Padding(
            padding: const EdgeInsets.all(10),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        controller: _rangeController,
                        style: theme.textTheme.bodySmall,
                        decoration: const InputDecoration(
                          hintText: 'Range e.g. 1-3, 5',
                          isDense: true,
                          contentPadding: EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 8,
                          ),
                          border: OutlineInputBorder(),
                        ),
                        onSubmitted: toolsCtrl.applyRangeSelection,
                      ),
                    ),
                    const SizedBox(width: 6),
                    OutlinedButton(
                      onPressed: () =>
                          toolsCtrl.applyRangeSelection(_rangeController.text),
                      style: OutlinedButton.styleFrom(
                        padding: const EdgeInsets.symmetric(horizontal: 10),
                        minimumSize: const Size(0, 34),
                      ),
                      child: const Text('Select'),
                    ),
                  ],
                ),
                const SizedBox(height: 6),
                Row(
                  children: [
                    Expanded(
                      child: Text(
                        tools.selectedPages.isEmpty
                            ? 'Target: Page ${viewer.currentPage}'
                            : 'Selected: ${tools.selectedPages.length} page(s)',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: theme.textTheme.bodySmall,
                      ),
                    ),
                    TextButton(
                      onPressed: () => toolsCtrl.selectAll(viewer.pageCount),
                      style: TextButton.styleFrom(
                        minimumSize: Size.zero,
                        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 4,
                        ),
                      ),
                      child: const Text('All', style: TextStyle(fontSize: 12)),
                    ),
                    TextButton(
                      onPressed: tools.selectedPages.isEmpty
                          ? null
                          : toolsCtrl.clearSelection,
                      style: TextButton.styleFrom(
                        minimumSize: Size.zero,
                        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 4,
                        ),
                      ),
                      child: const Text('Clear', style: TextStyle(fontSize: 12)),
                    ),
                  ],
                ),
                const SizedBox(height: 6),
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    _ActionChipButton(
                      icon: Icons.rotate_left,
                      label: 'Left 90°',
                      onPressed: tools.isBusy
                          ? null
                          : () => unawaited(
                              toolsCtrl.rotateSelected(PdfRotationDelta.ccw90),
                            ),
                    ),
                    _ActionChipButton(
                      icon: Icons.rotate_right,
                      label: 'Right 90°',
                      onPressed: tools.isBusy
                          ? null
                          : () => unawaited(
                              toolsCtrl.rotateSelected(PdfRotationDelta.cw90),
                            ),
                    ),
                    _ActionChipButton(
                      icon: Icons.flip_camera_android,
                      label: '180°',
                      onPressed: tools.isBusy
                          ? null
                          : () => unawaited(
                              toolsCtrl.rotateSelected(PdfRotationDelta.deg180),
                            ),
                    ),
                    _ActionChipButton(
                      icon: Icons.file_copy_outlined,
                      label: 'Extract ($targetCount)',
                      onPressed: tools.isBusy ? null : _extractSelected,
                    ),
                    _ActionChipButton(
                      icon: Icons.delete_outline,
                      label: 'Delete ($targetCount)',
                      isDestructive: true,
                      onPressed: tools.isBusy || viewer.pageCount <= 1
                          ? null
                          : () => unawaited(toolsCtrl.deleteSelected()),
                    ),
                  ],
                ),
              ],
            ),
          ),
          Divider(height: 1, color: theme.dividerColor),
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 8, 10, 4),
            child: Text(
              'Reorder Pages (drag or arrows)',
              style: theme.textTheme.bodySmall?.copyWith(
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          Expanded(
            child: ReorderableListView.builder(
              buildDefaultDragHandles: false,
              itemCount: pages.length,
              onReorderItem: (oldIndex, newIndex) =>
                  unawaited(toolsCtrl.movePage(oldIndex, newIndex)),
              itemBuilder: (context, index) {
                final info = pages[index];
                final isChecked = tools.selectedPages.contains(info.pageNumber);
                final isCurrent = viewer.currentPage == info.pageNumber;
                return Material(
                  key: ValueKey('org_${doc.id}_${info.pageNumber}'),
                  color: isCurrent
                      ? theme.colorScheme.primary.withValues(alpha: 0.08)
                      : Colors.transparent,
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      ListTile(
                        dense: true,
                        contentPadding: const EdgeInsets.symmetric(
                          horizontal: 6,
                        ),
                        leading: Checkbox(
                          value: isChecked,
                          visualDensity: VisualDensity.compact,
                          onChanged: (_) =>
                              toolsCtrl.togglePageSelection(info.pageNumber),
                        ),
                        title: Text(
                          'Page ${info.pageNumber}'
                          '${info.rotationDegrees != 0 ? ' (${info.rotationDegrees}°)' : ''}',
                          style: theme.textTheme.bodySmall?.copyWith(
                            fontWeight: isCurrent ? FontWeight.w600 : null,
                            color: isCurrent ? theme.colorScheme.primary : null,
                          ),
                        ),
                        trailing: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            IconButton(
                              icon: const Icon(Icons.arrow_upward, size: 15),
                              tooltip: 'Move up',
                              constraints: const BoxConstraints.tightFor(
                                width: 26,
                                height: 26,
                              ),
                              padding: EdgeInsets.zero,
                              onPressed: !tools.isBusy && index > 0
                                  ? () => unawaited(
                                      toolsCtrl.movePage(index, index - 1),
                                    )
                                  : null,
                            ),
                            IconButton(
                              icon: const Icon(Icons.arrow_downward, size: 15),
                              tooltip: 'Move down',
                              constraints: const BoxConstraints.tightFor(
                                width: 26,
                                height: 26,
                              ),
                              padding: EdgeInsets.zero,
                              onPressed: !tools.isBusy && index + 1 < pages.length
                                  ? () => unawaited(
                                      toolsCtrl.movePage(index, index + 1),
                                    )
                                  : null,
                            ),
                            ReorderableDragStartListener(
                              index: index,
                              child: const Padding(
                                padding: EdgeInsets.symmetric(horizontal: 4),
                                child: Icon(Icons.drag_handle, size: 16),
                              ),
                            ),
                          ],
                        ),
                        onTap: () => viewerCtrl.jumpToPage(info.pageNumber),
                      ),
                      Divider(height: 1, color: theme.dividerColor),
                    ],
                  ),
                );
              },
            ),
          ),
          Divider(height: 1, color: theme.dividerColor),
          Padding(
            padding: const EdgeInsets.all(10),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: OutlinedButton.icon(
                        onPressed: tools.isBusy ? null : _mergePdfs,
                        icon: const Icon(Icons.call_merge, size: 16),
                        label: const Text('Merge'),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: OutlinedButton.icon(
                        onPressed: tools.isBusy ? null : _splitPdf,
                        icon: const Icon(Icons.call_split, size: 16),
                        label: const Text('Split'),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                FilledButton.icon(
                  onPressed: tools.isBusy ? null : _saveAs,
                  icon: const Icon(Icons.save_as_outlined, size: 16),
                  label: const Text('Save As New PDF...'),
                ),
                const SizedBox(height: 6),
                OutlinedButton(
                  onPressed: tools.isBusy || !viewer.hasUnsavedEdits
                      ? null
                      : _overwriteOriginal,
                  child: const Text('Overwrite Original'),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _ActionChipButton extends StatelessWidget {
  const _ActionChipButton({
    required this.icon,
    required this.label,
    required this.onPressed,
    this.isDestructive = false,
  });

  final IconData icon;
  final String label;
  final VoidCallback? onPressed;
  final bool isDestructive;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return OutlinedButton.icon(
      onPressed: onPressed,
      style: OutlinedButton.styleFrom(
        foregroundColor: isDestructive ? theme.colorScheme.error : null,
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
        minimumSize: const Size(0, 30),
        textStyle: const TextStyle(fontSize: 12),
      ),
      icon: Icon(icon, size: 15),
      label: Text(label),
    );
  }
}

class _BannerStrip extends StatelessWidget {
  const _BannerStrip({
    required this.message,
    required this.isError,
    required this.onDismiss,
  });

  final String message;
  final bool isError;
  final VoidCallback onDismiss;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final bg = isError
        ? theme.colorScheme.error.withValues(alpha: 0.14)
        : theme.colorScheme.primary.withValues(alpha: 0.14);
    final fg = isError ? theme.colorScheme.error : theme.colorScheme.primary;

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      color: bg,
      child: Row(
        children: [
          Expanded(
            child: Text(
              message,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 11, color: fg),
            ),
          ),
          IconButton(
            icon: Icon(Icons.close, size: 14, color: fg),
            onPressed: onDismiss,
            constraints: const BoxConstraints.tightFor(width: 22, height: 22),
            padding: EdgeInsets.zero,
          ),
        ],
      ),
    );
  }
}
