import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../features/viewer/presentation/viewer_controller.dart';

/// Clean, clutter-free start screen shown before a PDF is opened.
class EmptyStateView extends ConsumerWidget {
  const EmptyStateView({
    super.key,
    required this.onOpenFile,
    required this.onOpenPath,
  });

  final VoidCallback onOpenFile;
  final ValueChanged<String> onOpenPath;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(viewerControllerProvider);
    final theme = Theme.of(context);

    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 480),
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: double.infinity,
                padding: const EdgeInsets.symmetric(
                  horizontal: 28,
                  vertical: 32,
                ),
                decoration: BoxDecoration(
                  color: theme.colorScheme.surface,
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(color: theme.dividerColor),
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      Icons.picture_as_pdf_outlined,
                      size: 44,
                      color: theme.colorScheme.primary,
                    ),
                    const SizedBox(height: 14),
                    Text(
                      'OfflinePDF',
                      style: theme.textTheme.titleLarge?.copyWith(
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    const SizedBox(height: 6),
                    Text(
                      'Drop a PDF file here or choose a document from disk.',
                      textAlign: TextAlign.center,
                      style: theme.textTheme.bodySmall,
                    ),
                    const SizedBox(height: 18),
                    FilledButton.icon(
                      onPressed: onOpenFile,
                      icon: const Icon(Icons.folder_open_outlined, size: 18),
                      label: const Text('Open PDF'),
                    ),
                  ],
                ),
              ),
              if (state.recentDocuments.isNotEmpty) ...[
                const SizedBox(height: 20),
                Align(
                  alignment: Alignment.centerLeft,
                  child: Text(
                    'Recent Documents',
                    style: theme.textTheme.bodySmall?.copyWith(
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
                const SizedBox(height: 8),
                ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 220),
                  child: Material(
                    color: theme.colorScheme.surface,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(10),
                      side: BorderSide(color: theme.dividerColor),
                    ),
                    clipBehavior: Clip.antiAlias,
                    child: ListView.separated(
                    shrinkWrap: true,
                    itemCount: state.recentDocuments.length,
                    separatorBuilder: (_, _) =>
                        Divider(height: 1, color: theme.dividerColor),
                    itemBuilder: (context, index) {
                      final entry = state.recentDocuments[index];
                      return ListTile(
                        dense: true,
                        leading: const Icon(Icons.description_outlined, size: 18),
                        title: Text(
                          entry.fileName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                        subtitle: Text(
                          '${entry.path}  •  Page ${entry.lastPage}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.textTheme.bodySmall,
                        ),
                        trailing: IconButton(
                          tooltip: 'Remove from recent',
                          icon: const Icon(Icons.close, size: 16),
                          onPressed: () => ref
                              .read(viewerControllerProvider.notifier)
                              .removeRecentDocument(entry.path),
                        ),
                        onTap: () => onOpenPath(entry.path),
                      );
                    },
                  ),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
