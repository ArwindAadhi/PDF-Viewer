import 'package:material_ui/material_ui.dart';

import '../../core/engine/pdf_engine.dart';

/// Prompts the user for a PDF open password and returns null if cancelled.
Future<String?> showPdfPasswordDialog(
  BuildContext context,
  PdfPasswordAttempt attempt,
) {
  return showDialog<String>(
    context: context,
    barrierDismissible: false,
    builder: (context) => _PasswordPromptDialog(attempt: attempt),
  );
}

class _PasswordPromptDialog extends StatefulWidget {
  const _PasswordPromptDialog({required this.attempt});

  final PdfPasswordAttempt attempt;

  @override
  State<_PasswordPromptDialog> createState() => _PasswordPromptDialogState();
}

class _PasswordPromptDialogState extends State<_PasswordPromptDialog> {
  final TextEditingController _controller = TextEditingController();
  bool _obscure = true;

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _submit() {
    Navigator.of(context).pop(_controller.text);
  }

  @override
  Widget build(BuildContext context) {
    final fileName = widget.attempt.filePath.split(RegExp(r'[/\\]')).last;
    return AlertDialog(
      title: const Text('Password Required'),
      content: SizedBox(
        width: 340,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              'Enter the password to open "$fileName".',
              style: Theme.of(context).textTheme.bodyMedium,
            ),
            if (widget.attempt.isRetry) ...[
              const SizedBox(height: 8),
              Text(
                'Incorrect password. Please try again.',
                style: TextStyle(
                  color: Theme.of(context).colorScheme.error,
                  fontSize: 12,
                ),
              ),
            ],
            const SizedBox(height: 12),
            TextField(
              controller: _controller,
              autofocus: true,
              obscureText: _obscure,
              onSubmitted: (_) => _submit(),
              decoration: InputDecoration(
                labelText: 'Password',
                border: const OutlineInputBorder(),
                isDense: true,
                suffixIcon: IconButton(
                  tooltip: _obscure ? 'Show password' : 'Hide password',
                  icon: Icon(
                    _obscure ? Icons.visibility_outlined : Icons.visibility_off_outlined,
                    size: 18,
                  ),
                  onPressed: () => setState(() => _obscure = !_obscure),
                ),
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(null),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: _submit,
          child: const Text('Unlock'),
        ),
      ],
    );
  }
}
