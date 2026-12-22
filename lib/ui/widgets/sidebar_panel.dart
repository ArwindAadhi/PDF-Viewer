import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/engine/pdf_document_handle.dart';
import '../../core/engine/pdf_engine.dart';
import '../../core/rendering/page_cache.dart';
import '../../core/rendering/render_models.dart';
import '../../features/viewer/domain/viewer_state.dart';
import '../../features/viewer/presentation/viewer_controller.dart';

/// Collapsible navigation sidebar with deferred page thumbnails and bookmarks.
class SidebarPanel extends ConsumerWidget {
  const SidebarPanel({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(viewerControllerProvider);
    final doc = state.document;
    if (doc == null || !state.isSidebarOpen) {
      return const SizedBox.shrink();
    }

    final theme = Theme.of(context);
    final controller = ref.read(viewerControllerProvider.notifier);

    return Container(
      width: state.sidebarWidth,
      decoration: BoxDecoration(
        color: theme.colorScheme.surface,
        border: Border(
          right: BorderSide(color: theme.dividerColor, width: 1),
        ),
      ),
      child: Column(
        children: [
          Padding(
            padding: const EdgeInsets.all(6),
            child: Row(
              children: [
                Expanded(
                  child: _SidebarTabButton(
                    label: 'Pages',
                    selected: state.sidebarTab == SidebarTab.thumbnails,
                    onTap: () => controller.setSidebarTab(SidebarTab.thumbnails),
                  ),
                ),
                const SizedBox(width: 4),
                Expanded(
                  child: _SidebarTabButton(
                    label: 'Outline',
                    selected: state.sidebarTab == SidebarTab.outline,
                    onTap: () => controller.setSidebarTab(SidebarTab.outline),
                  ),
                ),
              ],
            ),
          ),
          Divider(height: 1, color: theme.dividerColor),
          Expanded(
            child: state.sidebarTab == SidebarTab.thumbnails
                ? _ThumbnailsList(
                    document: doc,
                    documentRevision: state.documentRevision,
                    currentPage: state.currentPage,
                    firstPageVisible: state.firstPageVisible,
                    onSelectPage: controller.jumpToPage,
                  )
                : _OutlineList(
                    items: state.outline,
                    outlineLoaded: state.outlineLoaded,
                    onSelectPage: controller.jumpToPage,
                  ),
          ),
        ],
      ),
    );
  }
}

class _SidebarTabButton extends StatelessWidget {
  const _SidebarTabButton({
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(4),
      child: Container(
        height: 28,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: selected
              ? theme.colorScheme.primary.withValues(alpha: 0.14)
              : Colors.transparent,
          borderRadius: BorderRadius.circular(4),
        ),
        child: Text(
          label,
          style: theme.textTheme.bodySmall?.copyWith(
            fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
            color: selected ? theme.colorScheme.primary : null,
          ),
        ),
      ),
    );
  }
}

class _ThumbnailsList extends StatelessWidget {
  const _ThumbnailsList({
    required this.document,
    required this.documentRevision,
    required this.currentPage,
    required this.firstPageVisible,
    required this.onSelectPage,
  });

  final PdfDocumentHandle document;
  final int documentRevision;
  final int currentPage;
  final bool firstPageVisible;
  final ValueChanged<int> onSelectPage;

  @override
  Widget build(BuildContext context) {
    final pages = document.pages;
    if (!firstPageVisible) {
      return const Center(
        child: Text(
          'Waiting for first page...',
          style: TextStyle(fontSize: 12),
        ),
      );
    }

    return ListView.builder(
      padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 12),
      itemCount: pages.length,
      itemBuilder: (context, index) {
        final info = pages[index];
        return _ThumbnailItem(
          key: ValueKey('thumb_${document.id}_${info.pageNumber}'),
          document: document,
          documentRevision: documentRevision,
          pageInfo: info,
          selected: info.pageNumber == currentPage,
          onTap: () => onSelectPage(info.pageNumber),
        );
      },
    );
  }
}

class _ThumbnailItem extends ConsumerStatefulWidget {
  const _ThumbnailItem({
    super.key,
    required this.document,
    required this.documentRevision,
    required this.pageInfo,
    required this.selected,
    required this.onTap,
  });

  final PdfDocumentHandle document;
  final int documentRevision;
  final PdfPageInfo pageInfo;
  final bool selected;
  final VoidCallback onTap;

  @override
  ConsumerState<_ThumbnailItem> createState() => _ThumbnailItemState();
}

class _ThumbnailItemState extends ConsumerState<_ThumbnailItem> {
  static const int _thumbWidthPx = 140;
  CachedPageImage? _leasedImage;

  @override
  void initState() {
    super.initState();
    _loadThumbnail();
  }

  @override
  void didUpdateWidget(covariant _ThumbnailItem oldWidget) {
    super.didUpdateWidget(oldWidget);
    final changed =
        oldWidget.pageInfo.rotationDegrees != widget.pageInfo.rotationDegrees ||
        oldWidget.pageInfo.widthPoints != widget.pageInfo.widthPoints ||
        oldWidget.pageInfo.heightPoints != widget.pageInfo.heightPoints ||
        oldWidget.documentRevision != widget.documentRevision;
    if (changed) {
      final heightPx = (_thumbWidthPx / widget.pageInfo.aspectRatio)
          .round()
          .clamp(40, 240);
      final key = PageRenderKey(
        documentId: widget.document.id,
        pageNumber: widget.pageInfo.pageNumber,
        widthPx: _thumbWidthPx,
        heightPx: heightPx,
        qualityTier: RenderQualityTier.thumbnail,
      );
      if (ref.read(pageCacheProvider).get(key) == null) {
        _leasedImage?.release();
        _leasedImage = null;
        _loadThumbnail();
      }
    }
  }

  @override
  void dispose() {
    _leasedImage?.release();
    _leasedImage = null;
    super.dispose();
  }

  void _loadThumbnail() {
    if (widget.document.isDisposed) return;
    final heightPx = (_thumbWidthPx / widget.pageInfo.aspectRatio)
        .round()
        .clamp(40, 240);
    final req = PdfRenderRequest(
      documentId: widget.document.id,
      pageNumber: widget.pageInfo.pageNumber,
      targetWidthPx: _thumbWidthPx,
      targetHeightPx: heightPx,
      qualityTier: RenderQualityTier.thumbnail,
      priority: PdfRenderPriority.thumbnail,
    );

    final cached = ref.read(pageCacheProvider).get(req.cacheKey);
    if (cached != null && cached.retain()) {
      _leasedImage = cached;
      return;
    }

    unawaited(() async {
      try {
        final image = await ref
            .read(renderSchedulerProvider)
            .schedule(widget.document, req);
        if (!mounted || image == null) return;
        if (image.retain()) {
          setState(() {
            _leasedImage?.release();
            _leasedImage = image;
          });
        }
      } catch (_) {}
    }());
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final displayHeight = (116.0 / widget.pageInfo.aspectRatio).clamp(50.0, 200.0);

    return InkWell(
      onTap: widget.onTap,
      borderRadius: BorderRadius.circular(6),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: Column(
          children: [
            Container(
              width: 116,
              height: displayHeight,
              decoration: BoxDecoration(
                color: Colors.white,
                borderRadius: BorderRadius.circular(4),
                border: Border.all(
                  color: widget.selected
                      ? theme.colorScheme.primary
                      : theme.dividerColor,
                  width: widget.selected ? 2 : 1,
                ),
              ),
              clipBehavior: Clip.antiAlias,
              child: _leasedImage != null && !_leasedImage!.isDisposed
                  ? RawImage(
                      image: _leasedImage!.image,
                      fit: BoxFit.cover,
                      filterQuality: FilterQuality.low,
                    )
                  : const SizedBox.shrink(),
            ),
            const SizedBox(height: 4),
            Text(
              '${widget.pageInfo.pageNumber}',
              style: theme.textTheme.bodySmall?.copyWith(
                fontWeight: widget.selected ? FontWeight.w600 : null,
                color: widget.selected ? theme.colorScheme.primary : null,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _OutlineList extends StatelessWidget {
  const _OutlineList({
    required this.items,
    required this.outlineLoaded,
    required this.onSelectPage,
  });

  final List<PdfOutlineItem> items;
  final bool outlineLoaded;
  final ValueChanged<int> onSelectPage;

  @override
  Widget build(BuildContext context) {
    if (!outlineLoaded) {
      return const Center(
        child: SizedBox(
          width: 20,
          height: 20,
          child: CircularProgressIndicator(strokeWidth: 2),
        ),
      );
    }
    if (items.isEmpty) {
      return Center(
        child: Text(
          'No document outline',
          style: Theme.of(context).textTheme.bodySmall,
        ),
      );
    }

    return ListView(
      padding: const EdgeInsets.symmetric(vertical: 6),
      children: items
          .map((item) => _OutlineNodeTile(item: item, depth: 0, onSelectPage: onSelectPage))
          .toList(growable: false),
    );
  }
}

class _OutlineNodeTile extends StatefulWidget {
  const _OutlineNodeTile({
    required this.item,
    required this.depth,
    required this.onSelectPage,
  });

  final PdfOutlineItem item;
  final int depth;
  final ValueChanged<int> onSelectPage;

  @override
  State<_OutlineNodeTile> createState() => _OutlineNodeTileState();
}

class _OutlineNodeTileState extends State<_OutlineNodeTile> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final hasChildren = widget.item.children.isNotEmpty;
    final page = widget.item.pageNumber;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        InkWell(
          onTap: page != null ? () => widget.onSelectPage(page) : null,
          child: Padding(
            padding: EdgeInsets.only(
              left: 8.0 + widget.depth * 12.0,
              right: 8,
              top: 5,
              bottom: 5,
            ),
            child: Row(
              children: [
                if (hasChildren)
                  GestureDetector(
                    onTap: () => setState(() => _expanded = !_expanded),
                    child: Icon(
                      _expanded
                          ? Icons.keyboard_arrow_down
                          : Icons.keyboard_arrow_right,
                      size: 16,
                    ),
                  )
                else
                  const SizedBox(width: 16),
                const SizedBox(width: 4),
                Expanded(
                  child: Text(
                    widget.item.title,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: theme.textTheme.bodyMedium?.copyWith(fontSize: 12),
                  ),
                ),
                if (page != null)
                  Text(
                    '$page',
                    style: theme.textTheme.bodySmall?.copyWith(fontSize: 11),
                  ),
              ],
            ),
          ),
        ),
        if (hasChildren && _expanded)
          for (final child in widget.item.children)
            _OutlineNodeTile(
              item: child,
              depth: widget.depth + 1,
              onSelectPage: widget.onSelectPage,
            ),
      ],
    );
  }
}
