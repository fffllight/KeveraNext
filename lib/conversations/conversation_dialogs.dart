import 'package:kevera_next/ui_kit/ui_kit.dart';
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
    builder: (context) => KeDialog(
      title: Text(
        context.l10n.renameConversation,
        style: tokens.typography.headline,
      ),
      content: KeTextField(
        controller: controller,
        autofocus: true,
        label: context.l10n.titleLabel,
      ),
      actions: [
        KeButton(
          onPressed: () => Navigator.of(context).pop(),
          role: KeButtonRole.plain,
          label: context.l10n.cancel,
          foregroundColor: tokens.colors.textSecondary,
        ),
        KeButton(
          onPressed: () {
            final trimmed = controller.text.trim();
            if (trimmed.isNotEmpty) {
              Navigator.of(context).pop(trimmed);
            }
          },
          role: KeButtonRole.primary,
          label: context.l10n.save,
          foregroundColor: tokens.colors.onAccent,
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
    builder: (context) => KeDialog(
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
        KeButton(
          onPressed: () => Navigator.of(context).pop(false),
          role: KeButtonRole.plain,
          label: context.l10n.cancel,
          foregroundColor: tokens.colors.textSecondary,
        ),
        KeButton(
          onPressed: () => Navigator.of(context).pop(true),
          role: KeButtonRole.destructive,
          label: context.l10n.delete,
        ),
      ],
    ),
  );
}
