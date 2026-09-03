import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/document_platform_bridge.dart';
import 'package:kevera_next/local_search_page.dart';
import 'package:kevera_next/main.dart';
import 'package:kevera_next/provider_credentials.dart';
import 'package:kevera_next/rp_library_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';

String formatActivityTime(int timestampMs) {
  if (timestampMs <= 0) return '';
  final now = DateTime.now();
  final date = DateTime.fromMillisecondsSinceEpoch(timestampMs);
  final isToday =
      now.year == date.year && now.month == date.month && now.day == date.day;
  final yesterday = now.subtract(const Duration(days: 1));
  final isYesterday =
      yesterday.year == date.year &&
      yesterday.month == date.month &&
      yesterday.day == date.day;

  final hh = date.hour.toString().padLeft(2, '0');
  final mm = date.minute.toString().padLeft(2, '0');

  if (isToday) {
    return '$hh:$mm';
  } else if (isYesterday) {
    return 'Yesterday';
  } else if (now.year == date.year) {
    return '${date.month}/${date.day}';
  } else {
    return '${date.year}/${date.month}/${date.day}';
  }
}

class ConversationListPage extends StatefulWidget {
  const ConversationListPage({
    required this.core,
    required this.credentialStore,
    super.key,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;

  @override
  State<ConversationListPage> createState() => _ConversationListPageState();
}

class _ConversationListPageState extends State<ConversationListPage> {
  List<ConversationSummaryView> _summaries = const [];
  bool _loading = true;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_loadSummaries());
  }

  Future<void> _loadSummaries() async {
    try {
      final summaries = await widget.core.listConversationSummaries(
        archived: false,
      );
      if (!mounted) return;
      setState(() {
        _summaries = summaries;
        _loading = false;
        _error = null;
      });
    } on Object catch (e) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = 'Could not load conversations: $e';
      });
    }
  }

  Future<void> _createNewChat() async {
    try {
      final conv = await widget.core.createConversation(title: 'New chat');
      if (!mounted) return;
      await _openChat(conv.id);
    } on Object catch (e) {
      _showSnackbar('Could not create conversation: $e');
    }
  }

  Future<void> _openChat(String conversationId) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ChatPage(
          core: widget.core,
          credentialStore: widget.credentialStore,
          initialConversationId: conversationId,
        ),
      ),
    );
    if (mounted) {
      await _loadSummaries();
    }
  }

  Future<void> _openSearch() async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => LocalSearchPage(
          core: widget.core,
          credentialStore: widget.credentialStore,
        ),
      ),
    );
    if (mounted) {
      await _loadSummaries();
    }
  }

  Future<void> _openArchived() async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ArchivedConversationsPage(
          core: widget.core,
          credentialStore: widget.credentialStore,
        ),
      ),
    );
    if (mounted) {
      await _loadSummaries();
    }
  }

  Future<void> _togglePin(ConversationSummaryView summary) async {
    try {
      await widget.core.setConversationPinned(
        conversationId: summary.id,
        pinned: !summary.isPinned,
      );
      await _loadSummaries();
    } on Object catch (e) {
      _showSnackbar('Could not update pin: $e');
    }
  }

  Future<void> _renameConversation(ConversationSummaryView summary) async {
    final newTitle = await showRenameConversationDialog(context, summary.title);
    if (newTitle == null || newTitle == summary.title || !mounted) return;
    try {
      await widget.core.renameConversation(
        conversationId: summary.id,
        title: newTitle,
      );
      await _loadSummaries();
    } on Object catch (e) {
      _showSnackbar('Could not rename conversation: $e');
    }
  }

  Future<void> _archiveConversation(ConversationSummaryView summary) async {
    try {
      await widget.core.setConversationArchived(
        conversationId: summary.id,
        archived: true,
      );
      await _loadSummaries();
      _showSnackbar('Conversation archived');
    } on CoreError catch (e) {
      if (e.kind == CoreErrorKind.conversationBusy) {
        _showSnackbar('A generation is running. Stop it before archiving.');
      } else {
        _showSnackbar('Could not archive conversation: ${e.userMessage}');
      }
    } on Object catch (e) {
      _showSnackbar('Could not archive conversation: $e');
    }
  }

  Future<void> _deleteConversation(ConversationSummaryView summary) async {
    final bool hasToolActivity;
    try {
      final impact = await widget.core.inspectMutationImpact(
        conversationId: summary.id,
        fromMessageId: null,
      );
      hasToolActivity = impact.hasToolActivity;
    } on Object catch (e) {
      _showSnackbar(
        e is CoreError
            ? 'Could not verify tool activity: ${e.userMessage}'
            : 'Could not verify tool activity: $e',
      );
      return;
    }
    if (!mounted) return;
    final confirmed = await showDeleteConversationDialog(
      context,
      summary.title,
      hasToolActivity: hasToolActivity,
    );
    if (confirmed != true || !mounted) return;
    try {
      await widget.core.deleteConversation(conversationId: summary.id);
      await _loadSummaries();
      _showSnackbar('Conversation deleted');
    } on CoreError catch (e) {
      if (e.kind == CoreErrorKind.conversationBusy) {
        _showSnackbar('A generation is running. Stop it before deleting.');
      } else {
        _showSnackbar('Could not delete conversation: ${e.userMessage}');
      }
    } on Object catch (e) {
      _showSnackbar('Could not delete conversation: $e');
    }
  }

  void _showSnackbar(String message) {
    if (!mounted) return;
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }

  Future<void> _handleBackup() async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Backup Kevera'),
        content: const Text(
          'Creates a full local backup including conversations, RP library (characters, personas, presets), and attachments.\n\nAPI keys and secure credentials are not included.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Backup'),
          ),
        ],
      ),
    );

    if (confirmed != true || !mounted) return;

    PreparedBackupView? prepared;
    try {
      prepared = await widget.core.prepareFullBackup();
      final saved = await DocumentPlatformBridge.instance.saveDocument(
        sourcePath: prepared.localPath,
        suggestedName: prepared.suggestedFilename,
        mimeType: prepared.mimeType,
      );
      if (saved && mounted) {
        _showSnackbar('Backup saved');
      }
    } on CoreError catch (e) {
      if (!mounted) return;
      if (e.kind == CoreErrorKind.conversationBusy) {
        _showSnackbar('A generation is running. Stop it before backing up.');
      } else {
        _showSnackbar('Could not create backup: ${e.userMessage}');
      }
    } on Object catch (e) {
      if (!mounted) return;
      _showSnackbar('Could not create backup: $e');
    } finally {
      if (prepared != null) {
        unawaited(
          widget.core.cleanupPreparedFile(localPath: prepared.localPath),
        );
      }
    }
  }

  Future<void> _handleRestore() async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Restore Backup'),
        content: const Text(
          'Restoring will replace all current local conversations, RP library items, and attachments with the contents of the backup.\n\nAPI keys and secure credentials are not overwritten.\n\nThis action cannot be undone.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            style: FilledButton.styleFrom(
              backgroundColor: Theme.of(context).colorScheme.error,
              foregroundColor: Theme.of(context).colorScheme.onError,
            ),
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Restore'),
          ),
        ],
      ),
    );

    if (confirmed != true || !mounted) return;

    String? backupPath;
    try {
      backupPath = await DocumentPlatformBridge.instance.openDocument(
        mimeTypes: const ['application/octet-stream', 'application/zip', '*/*'],
      );
      if (backupPath == null || !mounted) return;

      await widget.core.applyRestore(backupPath: backupPath);
      await _loadSummaries();
      _showSnackbar(
        'Backup restored. Reconfigure provider credentials if needed.',
      );
    } on CoreError catch (e) {
      if (!mounted) return;
      if (e.kind == CoreErrorKind.conversationBusy) {
        _showSnackbar('A generation is running. Stop it before restoring.');
      } else {
        _showSnackbar('Could not restore backup: ${e.userMessage}');
      }
    } on Object catch (e) {
      if (!mounted) return;
      _showSnackbar('Could not restore backup: $e');
    } finally {
      if (backupPath != null) {
        unawaited(widget.core.cleanupPreparedFile(localPath: backupPath));
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);

    return Scaffold(
      appBar: AppBar(
        title: const Text('Chats'),
        actions: [
          IconButton(
            tooltip: 'Search',
            onPressed: _openSearch,
            icon: const Icon(Icons.search),
          ),
          IconButton(
            tooltip: 'Archived chats',
            onPressed: _openArchived,
            icon: const Icon(Icons.archive_outlined),
          ),
          IconButton(
            tooltip: 'RP Library',
            onPressed: () {
              Navigator.of(context).push(
                MaterialPageRoute<void>(
                  builder: (_) => RpLibraryPage(core: widget.core),
                ),
              );
            },
            icon: const Icon(Icons.auto_stories_outlined),
          ),
          PopupMenuButton<String>(
            tooltip: 'Backup and restore',
            icon: const Icon(Icons.settings_backup_restore_outlined),
            onSelected: (value) {
              if (value == '__backup__') {
                unawaited(_handleBackup());
              } else if (value == '__restore__') {
                unawaited(_handleRestore());
              }
            },
            itemBuilder: (context) => const [
              PopupMenuItem(
                value: '__backup__',
                child: Row(
                  children: [
                    Icon(Icons.backup_outlined, size: 18),
                    SizedBox(width: 8),
                    Text('Backup'),
                  ],
                ),
              ),
              PopupMenuItem(
                value: '__restore__',
                child: Row(
                  children: [
                    Icon(Icons.restore, size: 18),
                    SizedBox(width: 8),
                    Text('Restore'),
                  ],
                ),
              ),
            ],
          ),
        ],
      ),
      floatingActionButton: FloatingActionButton(
        tooltip: 'New chat',
        onPressed: _createNewChat,
        child: const Icon(Icons.add),
      ),
      body: _buildBody(theme),
    );
  }

  Widget _buildBody(ThemeData theme) {
    if (_loading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (_error != null) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Text(_error!, textAlign: TextAlign.center),
        ),
      );
    }
    if (_summaries.isEmpty) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(
                Icons.chat_bubble_outline,
                size: 48,
                color: theme.colorScheme.outline,
              ),
              const SizedBox(height: 16),
              Text(
                'No conversations yet.',
                style: theme.textTheme.titleMedium?.copyWith(
                  color: theme.colorScheme.onSurfaceVariant,
                ),
              ),
              const SizedBox(height: 12),
              FilledButton.icon(
                onPressed: _createNewChat,
                icon: const Icon(Icons.add),
                label: const Text('New chat'),
              ),
            ],
          ),
        ),
      );
    }

    return ListView.separated(
      itemCount: _summaries.length,
      separatorBuilder: (_, _) => const Divider(height: 1, indent: 72),
      itemBuilder: (context, index) {
        final summary = _summaries[index];
        return ConversationRow(
          summary: summary,
          isArchivedPage: false,
          onTap: () => _openChat(summary.id),
          onPinToggle: () => _togglePin(summary),
          onRename: () => _renameConversation(summary),
          onArchiveToggle: () => _archiveConversation(summary),
          onDelete: () => _deleteConversation(summary),
        );
      },
    );
  }
}

class ArchivedConversationsPage extends StatefulWidget {
  const ArchivedConversationsPage({
    required this.core,
    required this.credentialStore,
    super.key,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;

  @override
  State<ArchivedConversationsPage> createState() =>
      _ArchivedConversationsPageState();
}

class _ArchivedConversationsPageState extends State<ArchivedConversationsPage> {
  List<ConversationSummaryView> _summaries = const [];
  bool _loading = true;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_loadSummaries());
  }

  Future<void> _loadSummaries() async {
    try {
      final summaries = await widget.core.listConversationSummaries(
        archived: true,
      );
      if (!mounted) return;
      setState(() {
        _summaries = summaries;
        _loading = false;
        _error = null;
      });
    } on Object catch (e) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = 'Could not load archived conversations: $e';
      });
    }
  }

  Future<void> _openChat(String conversationId) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ChatPage(
          core: widget.core,
          credentialStore: widget.credentialStore,
          initialConversationId: conversationId,
        ),
      ),
    );
    if (mounted) {
      await _loadSummaries();
    }
  }

  Future<void> _unarchiveConversation(ConversationSummaryView summary) async {
    try {
      await widget.core.setConversationArchived(
        conversationId: summary.id,
        archived: false,
      );
      await _loadSummaries();
      _showSnackbar('Conversation unarchived');
    } on Object catch (e) {
      _showSnackbar('Could not unarchive conversation: $e');
    }
  }

  Future<void> _renameConversation(ConversationSummaryView summary) async {
    final newTitle = await showRenameConversationDialog(context, summary.title);
    if (newTitle == null || newTitle == summary.title || !mounted) return;
    try {
      await widget.core.renameConversation(
        conversationId: summary.id,
        title: newTitle,
      );
      await _loadSummaries();
    } on Object catch (e) {
      _showSnackbar('Could not rename conversation: $e');
    }
  }

  Future<void> _deleteConversation(ConversationSummaryView summary) async {
    final bool hasToolActivity;
    try {
      final impact = await widget.core.inspectMutationImpact(
        conversationId: summary.id,
        fromMessageId: null,
      );
      hasToolActivity = impact.hasToolActivity;
    } on Object catch (e) {
      _showSnackbar(
        e is CoreError
            ? 'Could not verify tool activity: ${e.userMessage}'
            : 'Could not verify tool activity: $e',
      );
      return;
    }
    if (!mounted) return;
    final confirmed = await showDeleteConversationDialog(
      context,
      summary.title,
      hasToolActivity: hasToolActivity,
    );
    if (confirmed != true || !mounted) return;
    try {
      await widget.core.deleteConversation(conversationId: summary.id);
      await _loadSummaries();
      _showSnackbar('Conversation deleted');
    } on CoreError catch (e) {
      if (e.kind == CoreErrorKind.conversationBusy) {
        _showSnackbar('A generation is running. Stop it before deleting.');
      } else {
        _showSnackbar('Could not delete conversation: ${e.userMessage}');
      }
    } on Object catch (e) {
      _showSnackbar('Could not delete conversation: $e');
    }
  }

  void _showSnackbar(String message) {
    if (!mounted) return;
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);

    return Scaffold(
      appBar: AppBar(title: const Text('Archived')),
      body: _buildBody(theme),
    );
  }

  Widget _buildBody(ThemeData theme) {
    if (_loading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (_error != null) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Text(_error!, textAlign: TextAlign.center),
        ),
      );
    }
    if (_summaries.isEmpty) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Text(
            'No archived conversations.',
            style: theme.textTheme.titleMedium?.copyWith(
              color: theme.colorScheme.outline,
            ),
          ),
        ),
      );
    }

    return ListView.separated(
      itemCount: _summaries.length,
      separatorBuilder: (_, _) => const Divider(height: 1, indent: 72),
      itemBuilder: (context, index) {
        final summary = _summaries[index];
        return ConversationRow(
          summary: summary,
          isArchivedPage: true,
          onTap: () => _openChat(summary.id),
          onPinToggle: () {},
          onRename: () => _renameConversation(summary),
          onArchiveToggle: () => _unarchiveConversation(summary),
          onDelete: () => _deleteConversation(summary),
        );
      },
    );
  }
}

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
