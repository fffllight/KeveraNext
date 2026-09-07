import 'package:flutter/material.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/conversations/conversation_preview.dart';
import 'package:kevera_next/conversations/format_time.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';

class ConversationRow extends StatelessWidget {
  const ConversationRow({
    required this.summary,
    required this.isArchivedPage,
    required this.onTap,
    required this.onPinToggle,
    required this.onRename,
    required this.onArchiveToggle,
    required this.onDelete,
    this.core,
    super.key,
  });

  final ConversationSummaryView summary;
  final bool isArchivedPage;
  final VoidCallback onTap;
  final VoidCallback onPinToggle;
  final VoidCallback onRename;
  final VoidCallback onArchiveToggle;
  final VoidCallback onDelete;
  final KeveraCore? core;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    final hasCharacter =
        summary.characterName != null &&
        summary.characterName!.trim().isNotEmpty;
    final avatarName = hasCharacter
        ? summary.characterName!
        : (summary.title.isNotEmpty ? summary.title : '#');

    void showBottomSheetMenu() {
      showModalBottomSheet<void>(
        context: context,
        showDragHandle: true,
        backgroundColor: colors.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.vertical(
            top: Radius.circular(tokens.radii.sheet),
          ),
        ),
        builder: (ctx) => SafeArea(
          child: Padding(
            padding: const EdgeInsets.only(bottom: 12),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                ListTile(
                  leading: Icon(
                    summary.isPinned ? Icons.push_pin_outlined : Icons.push_pin,
                    color: colors.accent,
                  ),
                  title: Text(
                    summary.isPinned ? context.l10n.unpin : context.l10n.pin,
                  ),
                  onTap: () {
                    Navigator.pop(ctx);
                    onPinToggle();
                  },
                ),
                ListTile(
                  leading: const Icon(Icons.edit_outlined),
                  title: Text(context.l10n.rename),
                  onTap: () {
                    Navigator.pop(ctx);
                    onRename();
                  },
                ),
                ListTile(
                  leading: Icon(
                    isArchivedPage
                        ? Icons.unarchive_outlined
                        : Icons.archive_outlined,
                  ),
                  title: Text(
                    isArchivedPage
                        ? context.l10n.unarchive
                        : context.l10n.archive,
                  ),
                  onTap: () {
                    Navigator.pop(ctx);
                    onArchiveToggle();
                  },
                ),
                ListTile(
                  leading: Icon(Icons.delete_outline, color: colors.danger),
                  title: Text(
                    context.l10n.delete,
                    style: TextStyle(color: colors.danger),
                  ),
                  onTap: () {
                    Navigator.pop(ctx);
                    onDelete();
                  },
                ),
              ],
            ),
          ),
        ),
      );
    }

    return Material(
      color: Colors.transparent,
      child: ListTile(
        contentPadding: EdgeInsets.symmetric(
          horizontal: tokens.spacing.lg,
          vertical: 2,
        ),
        onTap: onTap,
        onLongPress: showBottomSheetMenu,
        leading: CharacterAvatar(
          core: core,
          assetId: summary.characterCardImageAssetId,
          name: avatarName,
          size: 44,
          isAssistant: true,
        ),
        title: Row(
          children: [
            if (summary.isPinned) ...[
              Icon(Icons.push_pin, size: 15, color: colors.accent),
              const SizedBox(width: 4),
            ],
            if (hasCharacter) ...[
              Flexible(
                flex: 2,
                child: Text(
                  summary.characterName!,
                  style: tokens.typography.bodyMedium.copyWith(
                    fontWeight: FontWeight.w600,
                    color: colors.textPrimary,
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              const SizedBox(width: 6),
              Flexible(
                flex: 3,
                child: Text(
                  summary.title,
                  style: tokens.typography.subheadline.copyWith(
                    color: colors.textTertiary,
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ] else ...[
              Expanded(
                child: Text(
                  summary.title,
                  style: tokens.typography.bodyMedium.copyWith(
                    fontWeight: FontWeight.w600,
                    color: colors.textPrimary,
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
            const SizedBox(width: 8),
            Text(
              formatActivityTime(summary.lastActivityAtMs, context.l10n),
              style: tokens.typography.caption.copyWith(
                color: colors.textTertiary,
              ),
            ),
          ],
        ),
        subtitle: Padding(
          padding: const EdgeInsets.only(top: 3),
          child: Text(
            localizedConversationPreview(context.l10n, summary) ??
                context.l10n.noMessagesYet,
            style: tokens.typography.subheadline.copyWith(
              color: colors.textTertiary,
            ),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
        ),
      ),
    );
  }
}
