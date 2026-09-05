import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/conversations/conversation_dialogs.dart';
import 'package:kevera_next/conversations/conversation_row.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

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
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: const KeAppBar(title: 'Archived'),
      body: _buildBody(tokens),
    );
  }

  Widget _buildBody(KeTokens tokens) {
    final topPadding =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 8;
    final bottomPadding = MediaQuery.viewPaddingOf(context).bottom + 24;

    if (_loading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (_error != null) {
      return Padding(
        padding: EdgeInsets.only(top: topPadding),
        child: KeEmptyState(
          icon: Icons.error_outline,
          title: 'Could not load archived chats',
          message: _error,
          iconColor: tokens.colors.danger,
        ),
      );
    }
    if (_summaries.isEmpty) {
      return Padding(
        padding: EdgeInsets.only(top: topPadding),
        child: const KeEmptyState(
          icon: Icons.archive_outlined,
          title: 'No archived conversations.',
          message: 'Chats you archive will appear here.',
        ),
      );
    }

    return ListView.separated(
      padding: EdgeInsets.fromLTRB(0, topPadding, 0, bottomPadding),
      itemCount: _summaries.length,
      separatorBuilder: (_, _) => const Divider(height: 1, indent: 72),
      itemBuilder: (context, index) {
        final summary = _summaries[index];
        return ConversationRow(
          summary: summary,
          core: widget.core,
          isArchivedPage: true,
          onTap: () => _openChat(summary.id),
          onPinToggle: () => _togglePin(summary),
          onRename: () => _renameConversation(summary),
          onArchiveToggle: () => _unarchiveConversation(summary),
          onDelete: () => _deleteConversation(summary),
        );
      },
    );
  }
}
