import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/conversations/archived_conversations_page.dart';
import 'package:kevera_next/conversations/backup_restore_dialogs.dart';
import 'package:kevera_next/conversations/conversation_dialogs.dart';
import 'package:kevera_next/conversations/conversation_row.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/search/local_search_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/navigation/ke_app_bar.dart';

class ConversationListPage extends StatefulWidget {
  const ConversationListPage({
    required this.core,
    required this.credentialStore,
    this.documentBridge,
    super.key,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;
  final DocumentPlatformBridge? documentBridge;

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
      _showSnackbar('Could not update pin status: $e');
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

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: 'Chats',
        automaticallyImplyLeading: false,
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
                unawaited(
                  handleBackupDialog(
                    context: context,
                    core: widget.core,
                    onMessage: _showSnackbar,
                  ),
                );
              } else if (value == '__restore__') {
                unawaited(
                  handleRestoreDialog(
                    context: context,
                    core: widget.core,
                    onRestored: _loadSummaries,
                    onMessage: _showSnackbar,
                    documentBridge: widget.documentBridge,
                  ),
                );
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
                    Icon(Icons.restore_outlined, size: 18),
                    SizedBox(width: 8),
                    Text('Restore'),
                  ],
                ),
              ),
            ],
          ),
        ],
      ),
      body: _buildBody(theme, tokens),
      floatingActionButton: Padding(
        padding: EdgeInsets.only(bottom: tokens.sizes.tabHeight + 12),
        child: FloatingActionButton(
          tooltip: 'New chat',
          onPressed: _createNewChat,
          child: const Icon(Icons.add),
        ),
      ),
    );
  }

  Widget _buildBody(ThemeData theme, KeTokens tokens) {
    final topPadding =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 8;

    if (_loading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (_error != null) {
      return Center(
        child: Padding(
          padding: EdgeInsets.fromLTRB(24, topPadding, 24, 24),
          child: Text(_error!, textAlign: TextAlign.center),
        ),
      );
    }
    if (_summaries.isEmpty) {
      return Center(
        child: Padding(
          padding: EdgeInsets.fromLTRB(24, topPadding, 24, 24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(
                Icons.chat_bubble_outline,
                size: 64,
                color: theme.colorScheme.outlineVariant,
              ),
              const SizedBox(height: 16),
              Text(
                'No conversations yet.',
                style: theme.textTheme.titleMedium?.copyWith(
                  color: theme.colorScheme.outline,
                ),
              ),
              const SizedBox(height: 8),
              FilledButton.tonalIcon(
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
      padding: EdgeInsets.fromLTRB(
        0,
        topPadding,
        0,
        tokens.sizes.tabHeight + 36,
      ),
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
