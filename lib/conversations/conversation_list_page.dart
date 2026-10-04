import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/conversations/conversation_dialogs.dart';
import 'package:kevera_next/conversations/conversation_row.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/search/local_search_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class ConversationListPage extends StatefulWidget {
  const ConversationListPage({
    required this.core,
    required this.credentialStore,
    this.documentBridge,
    this.isActive = true,
    super.key,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;
  final DocumentPlatformBridge? documentBridge;
  final bool isActive;

  @override
  State<ConversationListPage> createState() => _ConversationListPageState();
}

class _ConversationListPageState extends State<ConversationListPage> {
  List<ConversationSummaryView> _summaries = const [];
  bool _loading = true;
  String? _error;
  int _loadRevision = 0;
  bool _initialLoadStarted = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_initialLoadStarted) {
      _initialLoadStarted = true;
      unawaited(_loadSummaries());
    }
  }

  @override
  void didUpdateWidget(covariant ConversationListPage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.isActive && !oldWidget.isActive) {
      unawaited(_loadSummaries());
    }
  }

  Future<void> _loadSummaries() async {
    final l10n = context.l10n;
    final revision = ++_loadRevision;
    try {
      final summaries = await widget.core.listConversationSummaries(
        archived: false,
      );
      if (!mounted || revision != _loadRevision) return;
      setState(() {
        _summaries = summaries;
        _loading = false;
        _error = null;
      });
    } on Object {
      if (!mounted || revision != _loadRevision) return;
      setState(() {
        _loading = false;
        _error = l10n.loadConversationsFailed;
      });
    }
  }

  Future<void> _createNewChat() async {
    final l10n = context.l10n;
    try {
      final conv = await widget.core.createConversation(
        title: l10n.newChat,
        autoTitle: true,
      );
      if (!mounted) return;
      await _openChat(conv.id);
    } on Object catch (e) {
      _showSnackbar(coreErrorMessage(l10n, e));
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

  Future<void> _archiveConversation(ConversationSummaryView summary) async {
    final l10n = context.l10n;
    try {
      await widget.core.setConversationArchived(
        conversationId: summary.id,
        archived: true,
      );
      await _loadSummaries();
      _showSnackbar(l10n.conversationArchived);
    } on CoreError catch (e) {
      if (e.kind == CoreErrorKind.conversationBusy) {
        _showSnackbar(l10n.generationMustStopBeforeArchive);
      } else {
        _showSnackbar(coreErrorMessage(l10n, e));
      }
    } on Object {
      _showSnackbar(l10n.archiveConversationFailed);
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
    final media = MediaQuery.of(context);
    final bottomPadding =
        math.max(
          media.padding.bottom,
          tokens.sizes.tabHeight + math.max(24, media.viewPadding.bottom + 6),
        ) +
        16;

    return Scaffold(
      body: CustomScrollView(
        key: const PageStorageKey('chats-scroll'),
        slivers: [
          SliverPersistentHeader(
            pinned: true,
            delegate: _ChatsHeader(
              topInset: media.viewPadding.top,
              textScaler: media.textScaler,
              count: !_loading && _error == null ? _summaries.length : null,
              onSearch: _openSearch,
              onCreate: _createNewChat,
            ),
          ),
          if (_loading || _error != null || _summaries.isEmpty)
            SliverFillRemaining(
              hasScrollBody: false,
              child: Padding(
                padding: EdgeInsets.fromLTRB(24, 24, 24, bottomPadding),
                child: Center(child: _buildStatus(context)),
              ),
            )
          else ...[
            SliverToBoxAdapter(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(20, 8, 20, 8),
                child: Wrap(
                  alignment: WrapAlignment.spaceBetween,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  spacing: 16,
                  runSpacing: 4,
                  children: [
                    Text(
                      context.l10n.recent,
                      style: tokens.typography.subheadline.copyWith(
                        color: tokens.colors.textSecondary,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    Text(
                      context.l10n.longPressForActions,
                      style: tokens.typography.caption.copyWith(
                        color: tokens.colors.textTertiary,
                      ),
                    ),
                  ],
                ),
              ),
            ),
            SliverPadding(
              padding: EdgeInsets.fromLTRB(4, 0, 4, bottomPadding),
              sliver: SliverList.separated(
                itemCount: _summaries.length,
                separatorBuilder: (_, _) => Divider(
                  height: 1,
                  indent: 16,
                  endIndent: 16,
                  color: tokens.colors.separator,
                ),
                itemBuilder: (context, index) {
                  final summary = _summaries[index];
                  return ConversationRow(
                    summary: summary,
                    core: widget.core,
                    isArchivedPage: false,
                    onTap: () => _openChat(summary.id),
                    onPinToggle: () => _togglePin(summary),
                    onRename: () => _renameConversation(summary),
                    onArchiveToggle: () => _archiveConversation(summary),
                    onDelete: () => _deleteConversation(summary),
                  );
                },
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildStatus(BuildContext context) {
    final theme = Theme.of(context);
    if (_loading) return const KeActivityIndicator();
    if (_error != null) return Text(_error!, textAlign: TextAlign.center);
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(
          Icons.chat_bubble_outline,
          size: 64,
          color: theme.colorScheme.outlineVariant,
        ),
        const SizedBox(height: 16),
        Text(
          context.l10n.noConversations,
          style: theme.textTheme.titleMedium?.copyWith(
            color: theme.colorScheme.outline,
          ),
        ),
        const SizedBox(height: 8),
        KeButton(
          onPressed: _createNewChat,
          role: KeButtonRole.secondary,
          icon: Icons.add,
          label: context.l10n.newChat,
        ),
      ],
    );
  }
}

class _ChatsHeader extends SliverPersistentHeaderDelegate {
  _ChatsHeader({
    required this.topInset,
    required this.textScaler,
    required this.count,
    required this.onSearch,
    required this.onCreate,
  });

  final double topInset;
  final TextScaler textScaler;
  final int? count;
  final VoidCallback onSearch;
  final VoidCallback onCreate;

  @override
  double get minExtent =>
      topInset + math.max(64, textScaler.scale(18) * 1.3 + 16);

  @override
  double get maxExtent =>
      minExtent + textScaler.scale(31) * 1.2 + textScaler.scale(11) * 1.3;

  @override
  Widget build(
    BuildContext context,
    double shrinkOffset,
    bool overlapsContent,
  ) {
    final tokens = context.keTokens;
    final progress = (shrinkOffset / (maxExtent - minExtent)).clamp(0.0, 1.0);
    return ColoredBox(
      color: tokens.colors.page,
      child: Padding(
        padding: EdgeInsets.fromLTRB(20, topInset + 8, 16, 8),
        child: Row(
          children: [
            Expanded(
              child: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    context.l10n.chats,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: tokens.typography.title.copyWith(
                      fontSize: 31 - 13 * progress,
                      height: 1.2,
                      fontWeight: FontWeight.w700,
                      color: tokens.colors.textPrimary,
                    ),
                  ),
                  if (count != null)
                    ClipRect(
                      child: Align(
                        alignment: Alignment.centerLeft,
                        heightFactor: 1 - progress,
                        child: Opacity(
                          opacity: 1 - progress,
                          child: Padding(
                            padding: const EdgeInsets.only(top: 7),
                            child: Text(
                              context.l10n.conversationCount(count!),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: tokens.typography.caption.copyWith(
                                fontSize: 11,
                                height: 1.3,
                                color: tokens.colors.textTertiary,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ),
            const SizedBox(width: 12),
            _action(
              context,
              Icons.search,
              context.l10n.searchConversations,
              onSearch,
            ),
            const SizedBox(width: 8),
            _action(context, Icons.add, context.l10n.newChat, onCreate),
          ],
        ),
      ),
    );
  }

  Widget _action(
    BuildContext context,
    IconData icon,
    String label,
    VoidCallback onPressed,
  ) {
    return KeGlassSurface(
      role: KeGlassRole.shortInteractionControls,
      borderRadius: BorderRadius.circular(24),
      child: KeIconButton(
        tooltip: label,
        onPressed: onPressed,
        extent: 48,
        icon: icon,
        size: 20,
      ),
    );
  }

  @override
  bool shouldRebuild(covariant _ChatsHeader oldDelegate) =>
      topInset != oldDelegate.topInset ||
      textScaler != oldDelegate.textScaler ||
      count != oldDelegate.count ||
      onSearch != oldDelegate.onSearch ||
      onCreate != oldDelegate.onCreate;
}
