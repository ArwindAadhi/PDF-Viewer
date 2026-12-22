import 'dart:collection';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';

import 'render_models.dart';

/// Ref-counted lease around a cached [ui.Image].
///
/// Widgets displaying a cached image call [retain] when mounting/attaching and
/// [release] when detaching so LRU eviction never disposes an image mid-frame.
class CachedPageImage {
  CachedPageImage({
    required this.key,
    required this.image,
    required this.byteSize,
  });

  final PageRenderKey key;
  final ui.Image image;
  final int byteSize;

  int _refCount = 0;
  bool _evicted = false;
  bool _disposed = false;

  bool get isDisposed => _disposed;
  bool get isEvicted => _evicted;
  int get refCount => _refCount;

  /// Increments the active reader count. Returns false if already disposed.
  bool retain() {
    if (_disposed) return false;
    _refCount += 1;
    return true;
  }

  /// Decrements the active reader count and disposes the underlying [ui.Image]
  /// if this entry was already evicted from the cache.
  void release() {
    if (_refCount > 0) {
      _refCount -= 1;
    }
    if (_evicted && _refCount == 0 && !_disposed) {
      _disposeNow();
    }
  }

  void _markEvicted() {
    _evicted = true;
    if (_refCount == 0 && !_disposed) {
      _disposeNow();
    }
  }

  void _disposeNow() {
    if (_disposed) return;
    _disposed = true;
    image.dispose();
  }
}

/// Snapshot of [PageCache] utilization and hit/miss counters.
class PageCacheStats {
  const PageCacheStats({
    required this.currentBytes,
    required this.maxBytes,
    required this.entryCount,
    required this.hits,
    required this.misses,
    required this.evictions,
  });

  final int currentBytes;
  final int maxBytes;
  final int entryCount;
  final int hits;
  final int misses;
  final int evictions;

  double get utilization => maxBytes <= 0 ? 0.0 : currentBytes / maxBytes;
  double get currentMegabytes => currentBytes / (1024 * 1024);
  double get maxMegabytes => maxBytes / (1024 * 1024);
}

/// Bounded LRU cache for rasterized PDF page images.
///
/// Default budget is a conservative 48 MiB across main page bitmaps and
/// thumbnails to keep RAM usage low on large documents.
class PageCache extends ChangeNotifier {
  PageCache({
    this.maxBytes = defaultMaxBytes,
  }) : assert(maxBytes > 0);

  /// Conservative default 48 MiB budget.
  static const int defaultMaxBytes = 48 * 1024 * 1024;

  final int maxBytes;
  final LinkedHashMap<PageRenderKey, CachedPageImage> _entries =
      LinkedHashMap<PageRenderKey, CachedPageImage>();

  int _currentBytes = 0;
  int _hits = 0;
  int _misses = 0;
  int _evictions = 0;

  int get currentBytes => _currentBytes;
  int get entryCount => _entries.length;
  int get hits => _hits;
  int get misses => _misses;
  int get evictions => _evictions;

  PageCacheStats get stats => PageCacheStats(
    currentBytes: _currentBytes,
    maxBytes: maxBytes,
    entryCount: _entries.length,
    hits: _hits,
    misses: _misses,
    evictions: _evictions,
  );

  /// Retrieves an exact cached image and promotes it to most-recently-used.
  CachedPageImage? get(PageRenderKey key) {
    final entry = _entries.remove(key);
    if (entry == null) {
      _misses += 1;
      return null;
    }
    _entries[key] = entry;
    _hits += 1;
    return entry;
  }

  /// Returns the highest-quality cached image currently available for
  /// `(documentId, pageNumber)` without changing miss statistics.
  ///
  /// Used for instant progressive display (showing a cached low-res preview
  /// while a higher-resolution render completes).
  CachedPageImage? getBestAvailable(
    String documentId,
    int pageNumber, {
    bool allowThumbnailFallback = false,
  }) {
    CachedPageImage? best;
    for (final entry in _entries.values) {
      if (entry.key.documentId != documentId ||
          entry.key.pageNumber != pageNumber) {
        continue;
      }
      if (!allowThumbnailFallback &&
          entry.key.qualityTier == RenderQualityTier.thumbnail) {
        continue;
      }
      if (best == null || _isBetterCandidate(entry, best)) {
        best = entry;
      }
    }
    if (best != null) {
      // Promote selected fallback in LRU order.
      _entries.remove(best.key);
      _entries[best.key] = best;
    }
    return best;
  }

  bool _isBetterCandidate(CachedPageImage candidate, CachedPageImage current) {
    final tierCompare =
        candidate.key.qualityTier.index.compareTo(current.key.qualityTier.index);
    if (tierCompare != 0) return tierCompare > 0;
    return candidate.key.widthPx > current.key.widthPx;
  }

  /// Inserts or replaces [key] in the cache, evicting oldest entries until the
  /// configured [maxBytes] budget is satisfied.
  CachedPageImage put(
    PageRenderKey key,
    ui.Image image, {
    int? byteSizeOverride,
  }) {
    final byteSize = byteSizeOverride ?? (image.width * image.height * 4);

    // Replace existing entry for the exact key if present.
    final existing = _entries.remove(key);
    if (existing != null) {
      _currentBytes -= existing.byteSize;
      existing._markEvicted();
    }

    // If a single image exceeds the entire cache budget, still cap strictly
    // by clearing all older entries; if it still wouldn't fit and budget is
    // strictly smaller than the image, keep the image uncached-evictable or
    // reject caching so the budget invariant holds.
    if (byteSize > maxBytes) {
      _evictToBudget(0);
      final transient = CachedPageImage(
        key: key,
        image: image,
        byteSize: byteSize,
      );
      transient._markEvicted();
      notifyListeners();
      return transient;
    }

    _evictToBudget(maxBytes - byteSize);

    final entry = CachedPageImage(
      key: key,
      image: image,
      byteSize: byteSize,
    );
    _entries[key] = entry;
    _currentBytes += byteSize;
    notifyListeners();
    return entry;
  }

  /// Evicts least-recently-used entries until [_currentBytes] <= [targetBytes].
  void _evictToBudget(int targetBytes) {
    while (_currentBytes > targetBytes && _entries.isNotEmpty) {
      final oldestKey = _entries.keys.first;
      final oldest = _entries.remove(oldestKey)!;
      _currentBytes -= oldest.byteSize;
      _evictions += 1;
      oldest._markEvicted();
    }
  }

  /// Removes all cached images belonging to [documentId].
  void invalidateDocument(String documentId) {
    final keysToRemove = _entries.keys
        .where((key) => key.documentId == documentId)
        .toList(growable: false);
    if (keysToRemove.isEmpty) return;

    for (final key in keysToRemove) {
      final entry = _entries.remove(key);
      if (entry != null) {
        _currentBytes -= entry.byteSize;
        entry._markEvicted();
      }
    }
    notifyListeners();
  }

  /// Removes all cached resolutions of a specific page (e.g., after page edit).
  void invalidatePage(String documentId, int pageNumber) {
    final keysToRemove = _entries.keys
        .where(
          (key) => key.documentId == documentId && key.pageNumber == pageNumber,
        )
        .toList(growable: false);
    if (keysToRemove.isEmpty) return;

    for (final key in keysToRemove) {
      final entry = _entries.remove(key);
      if (entry != null) {
        _currentBytes -= entry.byteSize;
        entry._markEvicted();
      }
    }
    notifyListeners();
  }

  /// Responds to OS/app memory-pressure notifications by aggressively trimming
  /// the cache down to 25% of [maxBytes].
  void handleMemoryPressure() {
    final target = maxBytes ~/ 4;
    if (_currentBytes <= target) return;
    _evictToBudget(target);
    notifyListeners();
  }

  /// Clears all cached entries immediately.
  void clear() {
    if (_entries.isEmpty) return;
    for (final entry in _entries.values) {
      entry._markEvicted();
    }
    _entries.clear();
    _currentBytes = 0;
    notifyListeners();
  }

  @override
  void dispose() {
    clear();
    super.dispose();
  }
}
