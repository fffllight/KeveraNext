import 'package:flutter/material.dart';
import 'package:kevera_next/conversations/format_time.dart';
import 'package:kevera_next/src/rust/api/core.dart';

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
    final theme = Theme.of(context);

    return ListTile(
      onTap: onTap,
      leading: CircleAvatar(
        backgroundColor: theme.colorScheme.primaryContainer,
        child: Text(
          summary.characterName != null && summary.characterName!.isNotEmpty
              ? summary.characterName!.characters.first.toUpperCase()
              : (summary.title.isNotEmpty
                    ? summary.title.characters.first.toUpperCase()
                    : '#'),
          style: TextStyle(
            fontWeight: FontWeight.bold,
            color: theme.colorScheme.onPrimaryContainer,
          ),
        ),
      ),
      title: Row(
        children: [
          if (summary.isPinned) ...[
            Icon(Icons.push_pin, size: 16, color: theme.colorScheme.primary),
            const SizedBox(width: 4),
          ],
          Expanded(
            child: Text(
              summary.title,
              style: TextStyle(
                fontWeight: summary.isPinned
                    ? FontWeight.bold
                    : FontWeight.w600,
                fontSize: 16,
              ),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ),
          const SizedBox(width: 8),
          Text(
            formatActivityTime(summary.lastActivityAtMs),
            style: TextStyle(fontSize: 12, color: theme.colorScheme.outline),
          ),
        ],
      ),
      subtitle: Row(
        children: [
          if (summary.characterName != null) ...[
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
              margin: const EdgeInsets.only(right: 6),
              decoration: BoxDecoration(
                color: theme.colorScheme.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(4),
              ),
              child: Text(
                summary.characterName!,
                style: TextStyle(
                  fontSize: 11,
                  fontWeight: FontWeight.w500,
                  color: theme.colorScheme.onSurfaceVariant,
                ),
              ),
            ),
          ],
          Expanded(
            child: Text(
              summary.lastMessagePreview ?? 'No messages yet',
              style: TextStyle(fontSize: 13, color: theme.colorScheme.outline),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ),
        ],
      ),
      trailing: PopupMenuButton<String>(
        icon: const Icon(Icons.more_vert),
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
                    summary.isPinned ? Icons.push_pin_outlined : Icons.push_pin,
                    size: 20,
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
                Icon(
                  Icons.delete_outline,
                  size: 20,
                  color: theme.colorScheme.error,
                ),
                const SizedBox(width: 12),
                Text(
                  'Delete',
                  style: TextStyle(color: theme.colorScheme.error),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
