import 'package:flutter/material.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

Future<String?> showRenameConversationDialog(
  BuildContext context,
  String currentTitle,
) {
  final tokens = context.keTokens;
  final controller = TextEditingController(text: currentTitle)
    ..selection = TextSelection(
      baseOffset: 0,
      extentOffset: currentTitle.length,
    );

  return showDialog<String>(
    context: context,
    builder: (context) => AlertDialog(
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(tokens.radii.card),
      ),
      title: Text('Rename conversation', style: tokens.typography.headline),
      content: TextField(
        controller: controller,
        autofocus: true,
        decoration: InputDecoration(
          labelText: 'Title',
          border: OutlineInputBorder(
            borderRadius: BorderRadius.circular(tokens.radii.control),
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(
            'Cancel',
            style: TextStyle(color: tokens.colors.textSecondary),
          ),
        ),
        FilledButton(
          style: FilledButton.styleFrom(
            backgroundColor: tokens.colors.accent,
            foregroundColor: tokens.colors.onAccent,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(tokens.radii.control),
            ),
          ),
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
  final tokens = context.keTokens;

  return showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(tokens.radii.card),
      ),
      title: Text('Delete conversation?', style: tokens.typography.headline),
      content: Text(
        hasToolActivity
            ? 'Are you sure you want to delete "$title"? This permanently removes messages and local attachments.\n\nExternal tool actions that already happened will not be undone.'
            : 'Are you sure you want to delete "$title"? This permanently removes messages and local attachments.',
        style: tokens.typography.body.copyWith(
          color: tokens.colors.textSecondary,
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(
            'Cancel',
            style: TextStyle(color: tokens.colors.textSecondary),
          ),
        ),
        TextButton(
          onPressed: () => Navigator.of(context).pop(true),
          child: Text('Delete', style: TextStyle(color: tokens.colors.danger)),
        ),
      ],
    ),
  );
}
