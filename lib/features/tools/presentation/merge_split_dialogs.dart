import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:material_ui/material_ui.dart';

/// Prompts the user for a destination folder + PDF file name, ensuring the
/// currently open original PDF is preserved unless explicitly overwritten.
Future<String?> showSavePdfDestinationDialog(
  BuildContext context, {
  required String title,
  required String defaultDirectory,
  required String defaultFileName,
  String? forbiddenOverwritePath,
}) {
  return showDialog<String>(
    context: context,
    builder: (context) => _SaveDestinationDialog(
      title: title,
      defaultDirectory: defaultDirectory,
      defaultFileName: defaultFileName,
      forbiddenOverwritePath: forbiddenOverwritePath,
    ),
  );
}

class _SaveDestinationDialog extends StatefulWidget {
  const _SaveDestinationDialog({
    required this.title,
    required this.defaultDirectory,
    required this.defaultFileName,
    this.forbiddenOverwritePath,
  });

  final String title;
  final String defaultDirectory;
  final String defaultFileName;
  final String? forbiddenOverwritePath;

  @override
  State<_SaveDestinationDialog> createState() => _SaveDestinationDialogState();
}

class _SaveDestinationDialogState extends State<_SaveDestinationDialog> {
  late String _directory;
  late final TextEditingController _nameController;
  String? _error;

  @override
  void initState() {
    super.initState();
    _directory = widget.defaultDirectory;
    _nameController = TextEditingController(text: widget.defaultFileName);
  }

  @override
  void dispose() {
    _nameController.dispose();
    super.dispose();
  }

  Future<void> _browseDirectory() async {
    final uri = await FilePicker.pickDirectory(
      dialogTitle: 'Select Destination Folder',
      initialDirectory: _directory,
    );
    if (uri != null && mounted) {
      setState(() {
        _directory = uri.toFilePath();
        _error = null;
      });
    }
  }

  void _confirm() {
    var name = _nameController.text.trim();
    if (name.isEmpty) {
      setState(() => _error = 'Enter a file name.');
      return;
    }
    if (!name.toLowerCase().endsWith('.pdf')) {
      name = '$name.pdf';
    }
    final sep = Platform.pathSeparator;
    final cleanDir = _directory.endsWith(sep)
        ? _directory.substring(0, _directory.length - 1)
        : _directory;
    final fullPath = '$cleanDir$sep$name';

    if (widget.forbiddenOverwritePath != null &&
        File(fullPath).absolute.path.toLowerCase() ==
            File(widget.forbiddenOverwritePath!).absolute.path.toLowerCase()) {
      setState(
        () => _error =
            'Choose a new file name to preserve the original, or use Overwrite Original.',
      );
      return;
    }
    Navigator.of(context).pop(fullPath);
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return AlertDialog(
      title: Text(widget.title),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Folder', style: theme.textTheme.bodySmall),
            const SizedBox(height: 4),
            Row(
              children: [
                Expanded(
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 10,
                      vertical: 8,
                    ),
                    decoration: BoxDecoration(
                      border: Border.all(color: theme.dividerColor),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(
                      _directory,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: theme.textTheme.bodySmall,
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                OutlinedButton(
                  onPressed: _browseDirectory,
                  child: const Text('Browse...'),
                ),
              ],
            ),
            const SizedBox(height: 12),
            TextField(
              controller: _nameController,
              autofocus: true,
              decoration: const InputDecoration(
                labelText: 'File name',
                border: OutlineInputBorder(),
                isDense: true,
              ),
              onSubmitted: (_) => _confirm(),
            ),
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(
                _error!,
                style: TextStyle(color: theme.colorScheme.error, fontSize: 12),
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(null),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: _confirm,
          child: const Text('Save'),
        ),
      ],
    );
  }
}

/// Explicit confirmation before overwriting the original PDF file on disk.
Future<bool> showOverwriteConfirmDialog(
  BuildContext context,
  String filePath,
) async {
  final result = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: const Text('Overwrite Original PDF?'),
      content: SizedBox(
        width: 380,
        child: Text(
          'This will permanently replace:\n$filePath\n\n'
          'Use "Save As New PDF" instead if you want to keep a copy of the original document.',
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          style: FilledButton.styleFrom(
            backgroundColor: Theme.of(context).colorScheme.error,
          ),
          onPressed: () => Navigator.of(context).pop(true),
          child: const Text('Overwrite'),
        ),
      ],
    ),
  );
  return result ?? false;
}

class MergeDialogResult {
  const MergeDialogResult({
    required this.inputPaths,
    required this.outputPath,
  });

  final List<String> inputPaths;
  final String outputPath;
}

/// Dialog allowing users to select, order, and merge multiple local PDFs.
Future<MergeDialogResult?> showMergePdfsDialog(
  BuildContext context, {
  String? activeFilePath,
}) {
  return showDialog<MergeDialogResult>(
    context: context,
    builder: (context) => _MergePdfsDialog(activeFilePath: activeFilePath),
  );
}

class _MergePdfsDialog extends StatefulWidget {
  const _MergePdfsDialog({this.activeFilePath});

  final String? activeFilePath;

  @override
  State<_MergePdfsDialog> createState() => _MergePdfsDialogState();
}

class _MergePdfsDialogState extends State<_MergePdfsDialog> {
  final List<String> _files = <String>[];
  String? _error;

  @override
  void initState() {
    super.initState();
    if (widget.activeFilePath != null && widget.activeFilePath!.isNotEmpty) {
      _files.add(widget.activeFilePath!);
    }
  }

  Future<void> _addFiles() async {
    final picked = await FilePicker.pickFiles(
      dialogTitle: 'Select PDFs to Merge',
      type: FileType.custom,
      allowedExtensions: const ['pdf'],
    );
    if (picked.isEmpty || !mounted) return;
    setState(() {
      for (final file in picked) {
        if (file.path != null && file.path!.isNotEmpty) {
          _files.add(file.path!);
        }
      }
      _error = null;
    });
  }

  Future<void> _merge() async {
    if (_files.length < 2) {
      setState(() => _error = 'Add at least two PDF files to merge.');
      return;
    }
    final firstDir = File(_files.first).parent.path;
    final outputPath = await showSavePdfDestinationDialog(
      context,
      title: 'Save Merged PDF',
      defaultDirectory: firstDir,
      defaultFileName: 'merged.pdf',
      forbiddenOverwritePath: widget.activeFilePath,
    );
    if (outputPath != null && mounted) {
      Navigator.of(context).pop(
        MergeDialogResult(
          inputPaths: List<String>.unmodifiable(_files),
          outputPath: outputPath,
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return AlertDialog(
      title: const Text('Merge PDFs'),
      content: SizedBox(
        width: 460,
        height: 320,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Text(
                  'Files will be merged in order:',
                  style: theme.textTheme.bodySmall,
                ),
                const Spacer(),
                OutlinedButton.icon(
                  onPressed: _addFiles,
                  icon: const Icon(Icons.add, size: 16),
                  label: const Text('Add PDFs'),
                ),
              ],
            ),
            const SizedBox(height: 8),
            Expanded(
              child: DecoratedBox(
                decoration: BoxDecoration(
                  border: Border.all(color: theme.dividerColor),
                  borderRadius: BorderRadius.circular(6),
                ),
                child: _files.isEmpty
                    ? Center(
                        child: Text(
                          'Click "Add PDFs" to choose files.',
                          style: theme.textTheme.bodySmall,
                        ),
                      )
                    : ListView.separated(
                        itemCount: _files.length,
                        separatorBuilder: (_, _) =>
                            Divider(height: 1, color: theme.dividerColor),
                        itemBuilder: (context, index) {
                          final path = _files[index];
                          final name = path.split(RegExp(r'[/\\]')).last;
                          return ListTile(
                            dense: true,
                            title: Text(
                              '${index + 1}. $name',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                            subtitle: Text(
                              path,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: theme.textTheme.bodySmall,
                            ),
                            trailing: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                IconButton(
                                  icon: const Icon(Icons.arrow_upward, size: 16),
                                  tooltip: 'Move up',
                                  onPressed: index > 0
                                      ? () => setState(() {
                                          final item = _files.removeAt(index);
                                          _files.insert(index - 1, item);
                                        })
                                      : null,
                                ),
                                IconButton(
                                  icon: const Icon(
                                    Icons.arrow_downward,
                                    size: 16,
                                  ),
                                  tooltip: 'Move down',
                                  onPressed: index + 1 < _files.length
                                      ? () => setState(() {
                                          final item = _files.removeAt(index);
                                          _files.insert(index + 1, item);
                                        })
                                      : null,
                                ),
                                IconButton(
                                  icon: const Icon(Icons.close, size: 16),
                                  tooltip: 'Remove',
                                  onPressed: () =>
                                      setState(() => _files.removeAt(index)),
                                ),
                              ],
                            ),
                          );
                        },
                      ),
              ),
            ),
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(
                _error!,
                style: TextStyle(color: theme.colorScheme.error, fontSize: 12),
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(null),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: _merge,
          child: const Text('Merge & Save...'),
        ),
      ],
    );
  }
}

enum SplitDialogMode { byRanges, everyNPages }

class SplitDialogResult {
  const SplitDialogResult({
    required this.mode,
    required this.outputDirectory,
    this.rangeExpression,
    this.pagesPerChunk,
  });

  final SplitDialogMode mode;
  final String outputDirectory;
  final String? rangeExpression;
  final int? pagesPerChunk;
}

/// Dialog for splitting a PDF by explicit page ranges or fixed N-page chunks.
Future<SplitDialogResult?> showSplitPdfDialog(
  BuildContext context, {
  required String sourcePath,
  required int pageCount,
}) {
  return showDialog<SplitDialogResult>(
    context: context,
    builder: (context) => _SplitPdfDialog(
      sourcePath: sourcePath,
      pageCount: pageCount,
    ),
  );
}

class _SplitPdfDialog extends StatefulWidget {
  const _SplitPdfDialog({
    required this.sourcePath,
    required this.pageCount,
  });

  final String sourcePath;
  final int pageCount;

  @override
  State<_SplitPdfDialog> createState() => _SplitPdfDialogState();
}

class _SplitPdfDialogState extends State<_SplitPdfDialog> {
  SplitDialogMode _mode = SplitDialogMode.everyNPages;
  late String _outputDir;
  final TextEditingController _rangeController = TextEditingController();
  final TextEditingController _chunkController = TextEditingController(
    text: '1',
  );
  String? _error;

  @override
  void initState() {
    super.initState();
    _outputDir = File(widget.sourcePath).parent.path;
    final half = (widget.pageCount / 2).ceil().clamp(1, widget.pageCount);
    _rangeController.text = widget.pageCount > 1
        ? '1-$half, ${half + 1}-${widget.pageCount}'
        : '1';
  }

  @override
  void dispose() {
    _rangeController.dispose();
    _chunkController.dispose();
    super.dispose();
  }

  Future<void> _browseDir() async {
    final uri = await FilePicker.pickDirectory(
      dialogTitle: 'Select Output Folder for Split PDFs',
      initialDirectory: _outputDir,
    );
    if (uri != null && mounted) {
      setState(() => _outputDir = uri.toFilePath());
    }
  }

  void _confirm() {
    if (_mode == SplitDialogMode.byRanges) {
      final text = _rangeController.text.trim();
      if (text.isEmpty) {
        setState(() => _error = 'Enter page ranges (e.g. "1-3, 4-6").');
        return;
      }
      Navigator.of(context).pop(
        SplitDialogResult(
          mode: _mode,
          outputDirectory: _outputDir,
          rangeExpression: text,
        ),
      );
      return;
    }

    final n = int.tryParse(_chunkController.text.trim());
    if (n == null || n < 1) {
      setState(() => _error = 'Enter a valid page count (>= 1).');
      return;
    }
    Navigator.of(context).pop(
      SplitDialogResult(
        mode: _mode,
        outputDirectory: _outputDir,
        pagesPerChunk: n,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return AlertDialog(
      title: const Text('Split PDF'),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              'Document has ${widget.pageCount} pages.',
              style: theme.textTheme.bodySmall,
            ),
            const SizedBox(height: 10),
            SegmentedButton<SplitDialogMode>(
              segments: const [
                ButtonSegment(
                  value: SplitDialogMode.everyNPages,
                  label: Text('Every N Pages'),
                ),
                ButtonSegment(
                  value: SplitDialogMode.byRanges,
                  label: Text('By Page Ranges'),
                ),
              ],
              selected: {_mode},
              onSelectionChanged: (sel) => setState(() {
                _mode = sel.first;
                _error = null;
              }),
            ),
            const SizedBox(height: 12),
            if (_mode == SplitDialogMode.everyNPages)
              TextField(
                controller: _chunkController,
                keyboardType: TextInputType.number,
                decoration: const InputDecoration(
                  labelText: 'Pages per output PDF',
                  border: OutlineInputBorder(),
                  isDense: true,
                ),
              )
            else
              TextField(
                controller: _rangeController,
                decoration: const InputDecoration(
                  labelText: 'Page groups (e.g. "1-3, 4-6" or "1-2, 5; 3-4")',
                  border: OutlineInputBorder(),
                  isDense: true,
                ),
              ),
            const SizedBox(height: 12),
            Text('Output folder', style: theme.textTheme.bodySmall),
            const SizedBox(height: 4),
            Row(
              children: [
                Expanded(
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 10,
                      vertical: 8,
                    ),
                    decoration: BoxDecoration(
                      border: Border.all(color: theme.dividerColor),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(
                      _outputDir,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: theme.textTheme.bodySmall,
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                OutlinedButton(
                  onPressed: _browseDir,
                  child: const Text('Browse...'),
                ),
              ],
            ),
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(
                _error!,
                style: TextStyle(color: theme.colorScheme.error, fontSize: 12),
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(null),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: _confirm,
          child: const Text('Split'),
        ),
      ],
    );
  }
}
