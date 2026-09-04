import 'package:flutter/material.dart';
import 'package:kevera_next/conversations/format_time.dart';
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
    super.key,
  });

  final ConversationSummaryView summary;
  final bool isArchivedPage;
  final VoidCallback onTap;
  final VoidCallback onPinToggle;
  final VoidCallback onRename;
  final VoidCallback onArchiveToggle;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isDark = colors.isDark;

    final initial =
        summary.characterName != null && summary.characterName!.isNotEmpty
        ? summary.characterName!.characters.first.toUpperCase()
        : (summary.title.isNotEmpty
              ? summary.title.characters.first.toUpperCase()
              : '#');

    final rowBg = summary.isPinned
        ? (isDark ? const Color(0x1A479EF5) : const Color(0x0C0F6CBD))
        : Colors.transparent;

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
                  title: Text(summary.isPinned ? 'Unpin' : 'Pin'),
                  onTap: () {
                    Navigator.pop(ctx);
                    onPinToggle();
                  },
                ),
                ListTile(
                  leading: const Icon(Icons.edit_outlined),
                  title: const Text('Rename'),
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
                  title: Text(isArchivedPage ? 'Unarchive' : 'Archive'),
                  onTap: () {
                    Navigator.pop(ctx);
                    onArchiveToggle();
                  },
                ),
                ListTile(
                  leading: Icon(Icons.delete_outline, color: colors.danger),
                  title: Text('Delete', style: TextStyle(color: colors.danger)),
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
      color: rowBg,
      child: ListTile(
        contentPadding: EdgeInsets.symmetric(
          horizontal: tokens.spacing.lg,
          vertical: 2,
        ),
        onTap: onTap,
        onLongPress: showBottomSheetMenu,
        leading: Container(
          width: 44,
          height: 44,
          decoration: BoxDecoration(
            color: summary.isPinned
                ? colors.accent.withValues(alpha: 0.18)
                : colors.surfaceElevated,
            borderRadius: BorderRadius.circular(tokens.radii.control),
            border: Border.all(
              color: summary.isPinned
                  ? colors.accent.withValues(alpha: 0.3)
                  : colors.separator.withValues(alpha: 0.3),
              width: 0.5,
            ),
          ),
          child: Center(
            child: Text(
              initial,
              style: tokens.typography.headline.copyWith(
                color: summary.isPinned ? colors.accent : colors.textPrimary,
                fontWeight: FontWeight.bold,
              ),
            ),
          ),
        ),
        title: Row(
          children: [
            if (summary.isPinned) ...[
              Icon(Icons.push_pin, size: 15, color: colors.accent),
              const SizedBox(width: 4),
            ],
            Expanded(
              child: Text(
                summary.title,
                style: tokens.typography.bodyMedium.copyWith(
                  fontWeight: summary.isPinned
                      ? FontWeight.bold
                      : FontWeight.w600,
                  color: colors.textPrimary,
                ),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            const SizedBox(width: 8),
            Text(
              formatActivityTime(summary.lastActivityAtMs),
              style: tokens.typography.caption.copyWith(
                color: colors.textTertiary,
              ),
            ),
          ],
        ),
        subtitle: Padding(
          padding: const EdgeInsets.only(top: 3),
          child: Row(
            children: [
              if (summary.characterName != null) ...[
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 1.5,
                  ),
                  margin: const EdgeInsets.only(right: 6),
                  decoration: BoxDecoration(
                    color: colors.surfaceElevated,
                    borderRadius: BorderRadius.circular(tokens.radii.xs),
                    border: Border.all(
                      color: colors.separator.withValues(alpha: 0.2),
                      width: 0.5,
                    ),
                  ),
                  child: Text(
                    summary.characterName!,
                    style: tokens.typography.caption.copyWith(
                      fontSize: 11,
                      fontWeight: FontWeight.w600,
                      color: colors.textSecondary,
                    ),
                  ),
                ),
              ],
              Expanded(
                child: Text(
                  summary.lastMessagePreview ?? 'No messages yet',
                  style: tokens.typography.subheadline.copyWith(
                    color: colors.textTertiary,
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
          ),
        ),
        trailing: PopupMenuButton<String>(
          icon: Icon(Icons.more_vert, color: colors.textTertiary, size: 20),
          tooltip: 'Conversation options',
          onSelected: (action) {
            switch (action) {
              case 'pin':
                onPinToggle();
              case 'rename':
                onRename();
              case 'archive':
                onArchiveToggle();
              case 'delete':
                onDelete();
            }
          },
          itemBuilder: (context) => [
            if (!isArchivedPage)
              PopupMenuItem(
                value: 'pin',
                child: Row(
                  children: [
                    Icon(
                      summary.isPinned
                          ? Icons.push_pin_outlined
                          : Icons.push_pin,
                      size: 20,
                      color: colors.accent,
                    ),
                    const SizedBox(width: 12),
                    Text(summary.isPinned ? 'Unpin' : 'Pin'),
                  ],
                ),
              ),
            const PopupMenuItem(
              value: 'rename',
              child: Row(
                children: [
                  Icon(Icons.edit_outlined, size: 20),
                  SizedBox(width: 12),
                  Text('Rename'),
                ],
              ),
            ),
            PopupMenuItem(
              value: 'archive',
              child: Row(
                children: [
                  Icon(
                    isArchivedPage
                        ? Icons.unarchive_outlined
                        : Icons.archive_outlined,
                    size: 20,
                  ),
                  const SizedBox(width: 12),
                  Text(isArchivedPage ? 'Unarchive' : 'Archive'),
                ],
              ),
            ),
            PopupMenuItem(
              value: 'delete',
              child: Row(
                children: [
                  Icon(Icons.delete_outline, size: 20, color: colors.danger),
                  const SizedBox(width: 12),
                  Text('Delete', style: TextStyle(color: colors.danger)),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
