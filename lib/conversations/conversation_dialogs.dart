import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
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
      title: Text(
        context.l10n.renameConversation,
        style: tokens.typography.headline,
      ),
      content: TextField(
        controller: controller,
        autofocus: true,
        decoration: InputDecoration(
          labelText: context.l10n.titleLabel,
          border: OutlineInputBorder(
            borderRadius: BorderRadius.circular(tokens.radii.control),
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(
            context.l10n.cancel,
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
          child: Text(context.l10n.save),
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
      title: Text(
        context.l10n.deleteConversationQuestion,
        style: tokens.typography.headline,
      ),
      content: Text(
        hasToolActivity
            ? context.l10n.deleteConversationWithToolsMessage(title)
            : context.l10n.deleteConversationMessage(title),
        style: tokens.typography.body.copyWith(
          color: tokens.colors.textSecondary,
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(
            context.l10n.cancel,
            style: TextStyle(color: tokens.colors.textSecondary),
          ),
        ),
        TextButton(
          onPressed: () => Navigator.of(context).pop(true),
          child: Text(
            context.l10n.delete,
            style: TextStyle(color: tokens.colors.danger),
          ),
        ),
      ],
    ),
  );
}
