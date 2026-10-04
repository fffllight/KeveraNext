import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/conversations/conversation_dialogs.dart';
import 'package:kevera_next/conversations/conversation_row.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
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
  bool _initialLoadStarted = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_initialLoadStarted) {
      _initialLoadStarted = true;
      unawaited(_loadSummaries());
    }
  }

  Future<void> _loadSummaries() async {
    final l10n = context.l10n;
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
    } on Object {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = l10n.loadArchivedConversationsFailed;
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
    final l10n = context.l10n;
    try {
      await widget.core.setConversationArchived(
        conversationId: summary.id,
        archived: false,
      );
      await _loadSummaries();
      _showSnackbar(l10n.conversationUnarchived);
    } on Object {
      _showSnackbar(l10n.unarchiveConversationFailed);
    }
  }

  Future<void> _togglePin(ConversationSummaryView summary) async {
    final l10n = context.l10n;
    try {
      await widget.core.setConversationPinned(
        conversationId: summary.id,
        pinned: !summary.isPinned,
      );
      await _loadSummaries();
    } on Object {
      _showSnackbar(l10n.updatePinFailed);
    }
  }

  Future<void> _renameConversation(ConversationSummaryView summary) async {
    final l10n = context.l10n;
    final newTitle = await showRenameConversationDialog(context, summary.title);
    if (newTitle == null || newTitle == summary.title || !mounted) return;
    try {
      await widget.core.renameConversation(
        conversationId: summary.id,
        title: newTitle,
      );
      await _loadSummaries();
    } on Object {
      _showSnackbar(l10n.renameConversationFailed);
    }
  }

  Future<void> _deleteConversation(ConversationSummaryView summary) async {
    final l10n = context.l10n;
    final bool hasToolActivity;
    try {
      final impact = await widget.core.inspectMutationImpact(
        conversationId: summary.id,
        fromMessageId: null,
      );
      hasToolActivity = impact.hasToolActivity;
    } on Object {
      _showSnackbar(l10n.verifyToolActivityFailed);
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
      _showSnackbar(l10n.conversationDeleted);
    } on CoreError catch (e) {
      if (e.kind == CoreErrorKind.conversationBusy) {
        _showSnackbar(l10n.generationMustStopBeforeDelete);
      } else {
        _showSnackbar(coreErrorMessage(l10n, e));
      }
    } on Object {
      _showSnackbar(l10n.deleteConversationFailed);
    }
  }

  void _showSnackbar(String message) {
    if (!mounted) return;
    showKeNotice(context, message);
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(title: context.l10n.archived),
      body: _buildBody(tokens),
    );
  }

  Widget _buildBody(KeTokens tokens) {
    final topPadding =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 8;
    final bottomPadding = MediaQuery.viewPaddingOf(context).bottom + 24;

    if (_loading) {
      return const Center(child: KeActivityIndicator());
    }
    if (_error != null) {
      return Padding(
        padding: EdgeInsets.only(top: topPadding),
        child: KeEmptyState(
          icon: Icons.error_outline,
          title: context.l10n.loadArchivedConversationsFailed,
          message: _error,
          iconColor: tokens.colors.danger,
        ),
      );
    }
    if (_summaries.isEmpty) {
      return Padding(
        padding: EdgeInsets.only(top: topPadding),
        child: KeEmptyState(
          icon: Icons.archive_outlined,
          title: context.l10n.noArchivedConversations,
          message: context.l10n.archivedConversationsHint,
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
