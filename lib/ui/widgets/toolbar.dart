import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../features/viewer/domain/viewer_state.dart';
import '../../features/viewer/presentation/viewer_controller.dart';

/// Compact top toolbar containing essential viewing and navigation controls.
class ViewerToolbar extends ConsumerStatefulWidget {
  const ViewerToolbar({
    super.key,
    required this.onOpenFile,
    required this.onOpenRecentFile,
    required this.onMergeFiles,
    required this.onCloseDocument,
  });

  final VoidCallback onOpenFile;
  final ValueChanged<String> onOpenRecentFile;
  final VoidCallback onMergeFiles;
  final VoidCallback onCloseDocument;

  @override
  ConsumerState<ViewerToolbar> createState() => _ViewerToolbarState();
}

class _ViewerToolbarState extends ConsumerState<ViewerToolbar> {
  final TextEditingController _pageController = TextEditingController();
  final FocusNode _pageFocusNode = FocusNode();

  @override
  void dispose() {
    _pageController.dispose();
    _pageFocusNode.dispose();
    super.dispose();
  }

  void _syncPageField(int page) {
    if (_pageFocusNode.hasFocus) return;
    final text = page.toString();
    if (_pageController.text != text) {
      _pageController.text = text;
    }
  }

  void _commitPageInput(int pageCount) {
    final parsed = int.tryParse(_pageController.text.trim());
    if (parsed != null && parsed >= 1 && parsed <= pageCount) {
      ref.read(viewerControllerProvider.notifier).jumpToPage(parsed);
    } else {
      final current = ref.read(viewerControllerProvider).currentPage;
      _pageController.text = current.toString();
    }
    _pageFocusNode.unfocus();
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(viewerControllerProvider);
    final controller = ref.read(viewerControllerProvider.notifier);
    final theme = Theme.of(context);
    final hasDoc = state.hasDocument;

    if (hasDoc) {
      _syncPageField(state.currentPage);
    } else if (_pageController.text.isNotEmpty) {
      _pageController.clear();
    }

    return Container(
      height: 44,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: BoxDecoration(
        color: theme.colorScheme.surface,
        border: Border(
          bottom: BorderSide(color: theme.dividerColor, width: 1),
        ),
      ),
      child: Row(
        children: [
          _ToolbarIconButton(
            icon: Icons.folder_open_outlined,
            tooltip: 'Open PDF (Ctrl+O)',
            onPressed: widget.onOpenFile,
          ),
          if (state.recentDocuments.isNotEmpty)
            PopupMenuButton<String>(
              tooltip: 'Recent Documents',
              icon: const Icon(Icons.history, size: 18),
              padding: EdgeInsets.zero,
              onSelected: widget.onOpenRecentFile,
              itemBuilder: (context) => state.recentDocuments
                  .map(
                    (entry) => PopupMenuItem<String>(
                      value: entry.path,
                      child: SizedBox(
                        width: 260,
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text(
                              entry.fileName,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: theme.textTheme.bodyMedium,
                            ),
                            Text(
                              'Page ${entry.lastPage}',
                              style: theme.textTheme.bodySmall,
                            ),
                          ],
                        ),
                      ),
                    ),
                  )
                  .toList(growable: false),
            ),
          _ToolbarIconButton(
            icon: Icons.call_merge,
            tooltip: 'Merge PDFs...',
            onPressed: widget.onMergeFiles,
          ),
          const SizedBox(width: 4),
          _ToolbarIconButton(
            icon: state.isSidebarOpen
                ? Icons.view_sidebar
                : Icons.view_sidebar_outlined,
            tooltip: 'Toggle Sidebar (Ctrl+B)',
            onPressed: hasDoc ? controller.toggleSidebar : null,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              hasDoc
                  ? '${state.documentTitle}${state.hasUnsavedEdits ? ' *' : ''}'
                  : 'OfflinePDF',
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: theme.textTheme.bodyMedium?.copyWith(
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          if (hasDoc) ...[
            _ToolbarIconButton(
              icon: Icons.chevron_left,
              tooltip: 'Previous Page (Left)',
              onPressed: state.currentPage > 1 ? controller.previousPage : null,
            ),
            SizedBox(
              width: 48,
              height: 28,
              child: TextField(
                controller: _pageController,
                focusNode: _pageFocusNode,
                textAlign: TextAlign.center,
                keyboardType: TextInputType.number,
                style: theme.textTheme.bodyMedium,
                decoration: InputDecoration(
                  isDense: true,
                  contentPadding: const EdgeInsets.symmetric(
                    horizontal: 4,
                    vertical: 5,
                  ),
                  border: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(4),
                    borderSide: BorderSide(color: theme.dividerColor),
                  ),
                ),
                onSubmitted: (_) => _commitPageInput(state.pageCount),
              ),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 6),
              child: Text(
                '/ ${state.pageCount}',
                style: theme.textTheme.bodySmall,
              ),
            ),
            _ToolbarIconButton(
              icon: Icons.chevron_right,
              tooltip: 'Next Page (Right)',
              onPressed: state.currentPage < state.pageCount
                  ? controller.nextPage
                  : null,
            ),
            _VerticalDivider(color: theme.dividerColor),
            _ToolbarIconButton(
              icon: Icons.zoom_out,
              tooltip: 'Zoom Out (Ctrl+-)',
              onPressed: controller.zoomOut,
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 4),
              child: Text(
                state.fitMode == PdfFitMode.fitWidth
                    ? 'Width'
                    : state.fitMode == PdfFitMode.fitPage
                    ? 'Page'
                    : '${(state.zoom * 100).round()}%',
                style: theme.textTheme.bodySmall,
              ),
            ),
            _ToolbarIconButton(
              icon: Icons.zoom_in,
              tooltip: 'Zoom In (Ctrl++)',
              onPressed: controller.zoomIn,
            ),
            _ToolbarIconButton(
              icon: Icons.fit_screen_outlined,
              tooltip: 'Fit Width (Ctrl+0)',
              isActive: state.fitMode == PdfFitMode.fitWidth,
              onPressed: () => controller.setFitMode(PdfFitMode.fitWidth),
            ),
            _ToolbarIconButton(
              icon: Icons.crop_portrait_outlined,
              tooltip: 'Fit Page (Ctrl+1)',
              isActive: state.fitMode == PdfFitMode.fitPage,
              onPressed: () => controller.setFitMode(PdfFitMode.fitPage),
            ),
            _ToolbarIconButton(
              icon: state.viewMode == PdfViewMode.continuous
                  ? Icons.view_day_outlined
                  : Icons.article_outlined,
              tooltip: state.viewMode == PdfViewMode.continuous
                  ? 'Switch to Single Page'
                  : 'Switch to Continuous Scroll',
              onPressed: controller.toggleViewMode,
            ),
            _ToolbarIconButton(
              icon: Icons.tune,
              tooltip: 'Toggle Page Tools (Ctrl+T)',
              isActive: state.isToolsPanelOpen,
              onPressed: controller.toggleToolsPanel,
            ),
            _VerticalDivider(color: theme.dividerColor),
          ],
          _ToolbarIconButton(
            icon: state.themeMode == ThemeMode.dark
                ? Icons.light_mode_outlined
                : Icons.dark_mode_outlined,
            tooltip: 'Toggle Light / Dark Theme',
            onPressed: controller.toggleThemeMode,
          ),
          _ToolbarIconButton(
            icon: Icons.speed_outlined,
            tooltip: 'Toggle Performance Metrics (Ctrl+Shift+P)',
            isActive: state.showPerformancePanel,
            onPressed: controller.togglePerformancePanel,
          ),
          if (hasDoc)
            _ToolbarIconButton(
              icon: Icons.close,
              tooltip: 'Close Document (Ctrl+W)',
              onPressed: widget.onCloseDocument,
            ),
        ],
      ),
    );
  }
}

class _VerticalDivider extends StatelessWidget {
  const _VerticalDivider({required this.color});
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: 1,
      height: 20,
      margin: const EdgeInsets.symmetric(horizontal: 6),
      color: color,
    );
  }
}

class _ToolbarIconButton extends StatelessWidget {
  const _ToolbarIconButton({
    required this.icon,
    required this.tooltip,
    required this.onPressed,
    this.isActive = false,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback? onPressed;
  final bool isActive;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return IconButton(
      icon: Icon(
        icon,
        size: 18,
        color: isActive ? theme.colorScheme.primary : null,
      ),
      tooltip: tooltip,
      onPressed: onPressed,
      constraints: const BoxConstraints.tightFor(width: 32, height: 32),
      padding: EdgeInsets.zero,
      splashRadius: 16,
    );
  }
}
