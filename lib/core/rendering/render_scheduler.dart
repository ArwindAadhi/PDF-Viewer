import 'dart:async';
import 'dart:collection';

import '../engine/pdf_document_handle.dart';
import '../engine/pdf_engine.dart';
import 'page_cache.dart';
import 'render_models.dart';

class _ScheduledRenderJob {
  _ScheduledRenderJob({
    required this.handle,
    required this.request,
    required this.cancellationToken,
    required this.sequenceNumber,
  });

  final PdfDocumentHandle handle;
  final PdfRenderRequest request;
  final PdfCancellationToken cancellationToken;
  final int sequenceNumber;
  final completer = Completer<CachedPageImage?>();

  PageRenderKey get key => request.cacheKey;
  PdfRenderPriority get priority => request.priority;
}

/// Priority-ordered, bounded-concurrency scheduler for page rendering.
///
/// Guarantees:
/// - Critical first-page preview runs ahead of thumbnails and speculative prefetch.
/// - Duplicate concurrent requests for the same [PageRenderKey] coalesce.
/// - Bounded concurrent native renders prevent saturating PDFium's worker.
/// - Stale requests can be cancelled immediately on rapid scroll/zoom or close.
class PdfRenderScheduler {
  PdfRenderScheduler({
    required this._engine,
    required this._cache,
    this.maxConcurrentRenders = 2,
  }) : assert(maxConcurrentRenders >= 1);

  final PdfEngine _engine;
  final PageCache _cache;
  final int maxConcurrentRenders;

  final List<_ScheduledRenderJob> _queue = <_ScheduledRenderJob>[];
  final Map<PageRenderKey, _ScheduledRenderJob> _pendingAndActive =
      <PageRenderKey, _ScheduledRenderJob>{};
  final Set<PageRenderKey> _activeKeys = <PageRenderKey>{};

  int _sequenceCounter = 0;
  bool _disposed = false;

  /// Documents whose first page has not yet been rendered/displayed. While a
  /// document is in this set, low-priority prefetch/thumbnail work is deferred.
  final Set<String> _awaitingFirstPageDocs = HashSet<String>();

  int get queuedCount => _queue.length;
  int get activeCount => _activeKeys.length;

  /// Marks [documentId] as waiting for its first visible page so thumbnails
  /// and background prefetch stay paused until first paint.
  void beginFirstPageGate(String documentId) {
    _awaitingFirstPageDocs.add(documentId);
  }

  /// Releases the first-page gate for [documentId] and wakes queued work.
  void releaseFirstPageGate(String documentId) {
    if (_awaitingFirstPageDocs.remove(documentId)) {
      _pumpQueue();
    }
  }

  /// Schedules [request] and returns a [CachedPageImage] once rendered or
  /// fetched from [PageCache]. Returns null if cancelled or document disposed.
  Future<CachedPageImage?> schedule(
    PdfDocumentHandle handle,
    PdfRenderRequest request,
  ) {
    if (_disposed || handle.isDisposed) {
      return Future.value(null);
    }

    final key = request.cacheKey;
    final cached = _cache.get(key);
    if (cached != null) {
      return Future.value(cached);
    }

    final existing = _pendingAndActive[key];
    if (existing != null) {
      // Promote priority if a higher-urgency caller requests the same key.
      if (request.priority.index < existing.priority.index &&
          !_activeKeys.contains(key)) {
        _queue.remove(existing);
        final promoted = _ScheduledRenderJob(
          handle: handle,
          request: request,
          cancellationToken: existing.cancellationToken,
          sequenceNumber: existing.sequenceNumber,
        );
        // Forward completion to existing completer.
        promoted.completer.future.then(
          (val) {
            if (!existing.completer.isCompleted) {
              existing.completer.complete(val);
            }
          },
          onError: (Object err, StackTrace st) {
            if (!existing.completer.isCompleted) {
              existing.completer.completeError(err, st);
            }
          },
        );
        _pendingAndActive[key] = promoted;
        _enqueueSorted(promoted);
        _pumpQueue();
        return existing.completer.future;
      }
      return existing.completer.future;
    }

    final job = _ScheduledRenderJob(
      handle: handle,
      request: request,
      cancellationToken: _engine.createCancellationToken(),
      sequenceNumber: _sequenceCounter++,
    );
    _pendingAndActive[key] = job;
    _enqueueSorted(job);
    _pumpQueue();
    return job.completer.future;
  }

  void _enqueueSorted(_ScheduledRenderJob job) {
    // Keep queue sorted by (priority.index, sequenceNumber).
    var insertAt = _queue.length;
    for (var i = 0; i < _queue.length; i++) {
      final current = _queue[i];
      if (job.priority.index < current.priority.index ||
          (job.priority.index == current.priority.index &&
              job.sequenceNumber < current.sequenceNumber)) {
        insertAt = i;
        break;
      }
    }
    _queue.insert(insertAt, job);
  }

  void _pumpQueue() {
    if (_disposed) return;

    while (_activeKeys.length < maxConcurrentRenders && _queue.isNotEmpty) {
      final nextIndex = _findNextRunnableIndex();
      if (nextIndex < 0) break;

      final job = _queue.removeAt(nextIndex);
      if (job.cancellationToken.isCanceled || job.handle.isDisposed) {
        _pendingAndActive.remove(job.key);
        if (!job.completer.isCompleted) {
          job.completer.complete(null);
        }
        continue;
      }

      // If an earlier job populated the cache while this waited, reuse it.
      final cached = _cache.get(job.key);
      if (cached != null) {
        _pendingAndActive.remove(job.key);
        if (!job.completer.isCompleted) {
          job.completer.complete(cached);
        }
        continue;
      }

      _activeKeys.add(job.key);
      _executeJob(job);
    }
  }

  int _findNextRunnableIndex() {
    for (var i = 0; i < _queue.length; i++) {
      final job = _queue[i];
      final gated = _awaitingFirstPageDocs.contains(job.request.documentId);
      if (gated &&
          (job.priority == PdfRenderPriority.prefetch ||
              job.priority == PdfRenderPriority.thumbnail)) {
        continue;
      }
      return i;
    }
    return -1;
  }

  Future<void> _executeJob(_ScheduledRenderJob job) async {
    try {
      final result = await job.handle.renderPage(
        job.request,
        cancellationToken: job.cancellationToken,
      );

      if (_disposed ||
          job.cancellationToken.isCanceled ||
          job.handle.isDisposed ||
          result.image == null) {
        result.image?.dispose();
        if (!job.completer.isCompleted) {
          job.completer.complete(null);
        }
        return;
      }

      final cached = _cache.put(
        job.key,
        result.image!,
        byteSizeOverride: result.estimatedBytes,
      );
      if (!job.completer.isCompleted) {
        job.completer.complete(cached);
      }
    } catch (e, stack) {
      if (!job.completer.isCompleted) {
        job.completer.completeError(e, stack);
      }
    } finally {
      _activeKeys.remove(job.key);
      _pendingAndActive.remove(job.key);
      _pumpQueue();
    }
  }

  /// Cancels any queued or active request matching [key].
  void cancelRequest(PageRenderKey key) {
    final job = _pendingAndActive[key];
    if (job == null) return;
    job.cancellationToken.cancel();
    if (_queue.remove(job)) {
      _pendingAndActive.remove(key);
      if (!job.completer.isCompleted) {
        job.completer.complete(null);
      }
    }
  }

  /// Cancels all queued low-priority prefetch/thumbnail jobs (e.g. on rapid zoom).
  void cancelLowPriority(String documentId) {
    final toCancel = _queue
        .where(
          (job) =>
              job.request.documentId == documentId &&
              (job.priority == PdfRenderPriority.prefetch ||
                  job.priority == PdfRenderPriority.thumbnail),
        )
        .toList(growable: false);

    for (final job in toCancel) {
      job.cancellationToken.cancel();
      _queue.remove(job);
      _pendingAndActive.remove(job.key);
      if (!job.completer.isCompleted) {
        job.completer.complete(null);
      }
    }
  }

  /// Cancels all queued and in-flight jobs for [documentId].
  void cancelDocument(String documentId) {
    _awaitingFirstPageDocs.remove(documentId);

    final queued = _queue
        .where((job) => job.request.documentId == documentId)
        .toList(growable: false);
    for (final job in queued) {
      job.cancellationToken.cancel();
      _queue.remove(job);
      _pendingAndActive.remove(job.key);
      if (!job.completer.isCompleted) {
        job.completer.complete(null);
      }
    }

    for (final entry in _pendingAndActive.entries) {
      if (entry.key.documentId == documentId) {
        entry.value.cancellationToken.cancel();
      }
    }
  }

  void dispose() {
    if (_disposed) return;
    _disposed = true;
    for (final job in _queue) {
      job.cancellationToken.cancel();
      if (!job.completer.isCompleted) {
        job.completer.complete(null);
      }
    }
    _queue.clear();
    for (final job in _pendingAndActive.values) {
      job.cancellationToken.cancel();
    }
    _pendingAndActive.clear();
    _activeKeys.clear();
    _awaitingFirstPageDocs.clear();
  }
}
