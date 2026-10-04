import 'package:flutter/material.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/conversations/conversation_preview.dart';
import 'package:kevera_next/conversations/format_time.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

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
      showKeSheet<void>(
        context: context,
        builder: (ctx) => SafeArea(
          child: Padding(
            padding: const EdgeInsets.only(bottom: 12),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                KeListRow(
                  leading: Icon(
                    summary.isPinned ? Icons.push_pin_outlined : Icons.push_pin,
                    color: colors.accent,
                  ),
                  onTap: () {
                    Navigator.pop(ctx);
                    onPinToggle();
                  },
                  titleWidget: Text(
                    summary.isPinned ? context.l10n.unpin : context.l10n.pin,
                  ),
                  showChevron: false,
                ),
                KeListRow(
                  leading: const Icon(Icons.edit_outlined),
                  onTap: () {
                    Navigator.pop(ctx);
                    onRename();
                  },
                  titleWidget: Text(context.l10n.rename),
                  showChevron: false,
                ),
                KeListRow(
                  leading: Icon(
                    isArchivedPage
                        ? Icons.unarchive_outlined
                        : Icons.archive_outlined,
                  ),
                  onTap: () {
                    Navigator.pop(ctx);
                    onArchiveToggle();
                  },
                  titleWidget: Text(
                    isArchivedPage
                        ? context.l10n.unarchive
                        : context.l10n.archive,
                  ),
                  showChevron: false,
                ),
                KeListRow(
                  leading: Icon(Icons.delete_outline, color: colors.danger),
                  onTap: () {
                    Navigator.pop(ctx);
                    onDelete();
                  },
                  titleWidget: Text(
                    context.l10n.delete,
                    style: TextStyle(color: colors.danger),
                  ),
                  showChevron: false,
                ),
              ],
            ),
          ),
        ),
      );
    }

    return KeListRow(
      onTap: onTap,
      onLongPress: showBottomSheetMenu,
      leading: CharacterAvatar(
        core: core,
        assetId: summary.characterCardImageAssetId,
        name: avatarName,
        size: 44,
        isAssistant: true,
      ),
      titleWidget: Row(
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
      subtitleWidget: Padding(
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
      padding: EdgeInsets.symmetric(horizontal: tokens.spacing.lg, vertical: 2),
      showChevron: false,
    );
  }
}
