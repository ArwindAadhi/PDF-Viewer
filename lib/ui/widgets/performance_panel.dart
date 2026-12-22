import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../features/viewer/presentation/viewer_controller.dart';

/// Development / diagnostic overlay displaying document open latency,
/// TTFP, current resolution, cache utilization, and process RSS memory.
class PerformancePanel extends ConsumerWidget {
  const PerformancePanel({super.key});

  String _formatMs(double? ms) =>
      ms == null ? '--' : '${ms.toStringAsFixed(1)} ms';

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(viewerControllerProvider);
    final cache = ref.watch(pageCacheProvider);

    return ListenableBuilder(
      listenable: cache,
      builder: (context, _) {
        final stats = cache.stats;
        final metrics = state.metrics;
        final rssMb = ProcessInfo.currentRss / (1024 * 1024);
        final resolutionLabel =
            state.activeRenderWidthPx != null &&
                state.activeRenderHeightPx != null
            ? '${state.activeRenderWidthPx}x${state.activeRenderHeightPx} (${state.activeQualityTier?.name ?? ''})'
            : '--';

        return Card(
          elevation: 6,
          color: const Color(0xEA111317),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(8),
            side: const BorderSide(color: Color(0xFF2D333B)),
          ),
          child: Padding(
            padding: const EdgeInsets.all(10),
            child: DefaultTextStyle(
              style: const TextStyle(
                fontFamily: 'monospace',
                fontSize: 11,
                color: Color(0xFFE5E7EB),
              ),
              child: SizedBox(
                width: 260,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        const Expanded(
                          child: Text(
                            'PERFORMANCE',
                            style: TextStyle(
                              fontWeight: FontWeight.w700,
                              color: Color(0xFF60A5FA),
                            ),
                          ),
                        ),
                        Text(
                          'RSS ${rssMb.toStringAsFixed(1)} MB',
                          style: const TextStyle(color: Color(0xFF9CA3AF)),
                        ),
                      ],
                    ),
                    const SizedBox(height: 6),
                    _MetricRow('Doc open', _formatMs(metrics?.documentOpenMs)),
                    _MetricRow(
                      '1st page render',
                      _formatMs(metrics?.firstPageRenderMs),
                    ),
                    _MetricRow(
                      '1st page display',
                      _formatMs(metrics?.timeToFirstPageMs),
                    ),
                    _MetricRow(
                      '1st page hi-res',
                      _formatMs(metrics?.firstPageHighResMs),
                    ),
                    _MetricRow(
                      'Page nav latency',
                      _formatMs(metrics?.lastNavigationLatencyMs),
                    ),
                    _MetricRow(
                      'Current page',
                      state.hasDocument
                          ? '${state.currentPage} / ${state.pageCount}'
                          : '--',
                    ),
                    _MetricRow('Resolution', resolutionLabel),
                    _MetricRow(
                      'Cache memory',
                      '${stats.currentMegabytes.toStringAsFixed(1)} / '
                          '${stats.maxMegabytes.toStringAsFixed(0)} MB (${stats.entryCount})',
                    ),
                    _MetricRow(
                      'Cache H/M/E',
                      '${stats.hits} / ${stats.misses} / ${stats.evictions}',
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

class _MetricRow extends StatelessWidget {
  const _MetricRow(this.label, this.value);

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 1.5),
      child: Row(
        children: [
          Expanded(
            child: Text(
              label,
              style: const TextStyle(color: Color(0xFF9CA3AF)),
            ),
          ),
          Text(value, textAlign: TextAlign.right),
        ],
      ),
    );
  }
}
