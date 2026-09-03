import 'package:flutter/material.dart';

Future<String?> showRenameConversationDialog(
  BuildContext context,
  String currentTitle,
) {
  final controller = TextEditingController(text: currentTitle)
    ..selection = TextSelection(
      baseOffset: 0,
      extentOffset: currentTitle.length,
    );

  return showDialog<String>(
    context: context,
    builder: (context) => AlertDialog(
      title: const Text('Rename conversation'),
      content: TextField(
        controller: controller,
        autofocus: true,
        decoration: const InputDecoration(
          labelText: 'Title',
          border: OutlineInputBorder(),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () {
            final trimmed = controller.text.trim();
            if (trimmed.isNotEmpty) {
              Navigator.of(context).pop(trimmed);
            }
          },
          child: const Text('Save'),
        ),
      ],
    ),
  );
}

Future<bool?> showDeleteConversationDialog(
  BuildContext context,
  String title, {
  bool hasToolActivity = false,
}) {
  return showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: const Text('Delete conversation?'),
      content: Text(
        hasToolActivity
            ? 'Are you sure you want to delete "$title"? This permanently removes messages and local attachments.\n\nExternal tool actions that already happened will not be undone.'
            : 'Are you sure you want to delete "$title"? This permanently removes messages and local attachments.',
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        TextButton(
          onPressed: () => Navigator.of(context).pop(true),
          child: Text(
            'Delete',
            style: TextStyle(color: Theme.of(context).colorScheme.error),
          ),
        ),
      ],
    ),
  );
}
