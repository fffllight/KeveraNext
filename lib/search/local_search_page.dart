import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/conversations/format_time.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class LocalSearchPage extends StatefulWidget {
  const LocalSearchPage({
    required this.core,
    required this.credentialStore,
    super.key,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;

  @override
  State<LocalSearchPage> createState() => _LocalSearchPageState();
}

class _LocalSearchPageState extends State<LocalSearchPage> {
  final TextEditingController _controller = TextEditingController();
  final FocusNode _focusNode = FocusNode();
  Timer? _debounceTimer;
  int _searchGeneration = 0;

  bool _loading = false;
  String? _error;
  List<SearchResultView> _results = const [];
  String _currentQuery = '';

  @override
  void dispose() {
    _debounceTimer?.cancel();
    _controller.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  void _onQueryChanged(String query) {
    _debounceTimer?.cancel();
    _searchGeneration++;
    _debounceTimer = Timer(const Duration(milliseconds: 300), () {
      _performSearch(query);
    });
    setState(() {});
  }

  Future<void> _performSearch(String rawQuery) async {
    _debounceTimer?.cancel();
    final query = rawQuery.trim();
    final generation = ++_searchGeneration;
    if (query.isEmpty) {
      setState(() {
        _currentQuery = '';
        _results = const [];
        _loading = false;
        _error = null;
      });
      return;
    }

    setState(() {
      _currentQuery = query;
      _loading = true;
      _error = null;
    });

    try {
      final results = await widget.core.search(query: query);
      if (!mounted || generation != _searchGeneration) return;
      setState(() {
        _results = results;
        _loading = false;
        _error = null;
      });
    } on Object {
      if (!mounted || generation != _searchGeneration) return;
      setState(() {
        _loading = false;
        _error = context.l10n.searchFailed;
      });
    }
  }

  Future<void> _openResult(SearchResultView result) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ChatPage(
          core: widget.core,
          credentialStore: widget.credentialStore,
          initialConversationId: result.conversationId,
          initialMessageId: result.messageId,
        ),
      ),
    );
  }

  (String, IconData) _sourceMetadata(SearchResultView result) {
    final String label;
    final IconData icon;

    switch (result.source) {
      case SearchResultSourceView.conversationTitle:
        label = context.l10n.titleSource;
        icon = Icons.title_outlined;
        break;
      case SearchResultSourceView.character:
        label = result.characterName != null
            ? context.l10n.characterSource(result.characterName!)
            : context.l10n.character;
        icon = Icons.face_outlined;
        break;
      case SearchResultSourceView.userMessage:
        label = context.l10n.you;
        icon = Icons.person_outline;
        break;
      case SearchResultSourceView.assistantMessage:
        label = context.l10n.assistant;
        icon = Icons.smart_toy_outlined;
        break;
    }
    return (label, icon);
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final topInset =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: context.l10n.search,
        titleWidget: Container(
          height: 40,
          decoration: BoxDecoration(
            color: tokens.colors.surfaceElevated,
            borderRadius: BorderRadius.circular(tokens.radii.full),
            border: Border.all(color: tokens.colors.separator, width: 0.5),
          ),
          child: TextField(
            controller: _controller,
            focusNode: _focusNode,
            autofocus: true,
            style: tokens.typography.body.copyWith(
              color: tokens.colors.textPrimary,
            ),
            decoration: InputDecoration(
              hintText: context.l10n.search,
              hintStyle: tokens.typography.body.copyWith(
                color: tokens.colors.textTertiary,
              ),
              border: InputBorder.none,
              isDense: true,
              contentPadding: const EdgeInsets.symmetric(vertical: 9),
              prefixIcon: Icon(
                Icons.search,
                size: 18,
                color: tokens.colors.textSecondary,
              ),
              prefixIconConstraints: const BoxConstraints(minWidth: 40),
              suffixIcon: _controller.text.isNotEmpty
                  ? IconButton(
                      icon: const Icon(Icons.cancel, size: 18),
                      color: tokens.colors.textTertiary,
                      tooltip: context.l10n.clearSearch,
                      onPressed: () {
                        _controller.clear();
                        _performSearch('');
                      },
                    )
                  : null,
            ),
            onChanged: _onQueryChanged,
            onSubmitted: _performSearch,
          ),
        ),
      ),
      body: Stack(
        children: [
          _buildBody(tokens, topInset),
          if (_loading)
            Positioned(
              top: topInset,
              left: tokens.spacing.lg,
              right: tokens.spacing.lg,
              child: ClipRRect(
                borderRadius: BorderRadius.circular(tokens.radii.full),
                child: const LinearProgressIndicator(minHeight: 2),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildBody(KeTokens tokens, double topInset) {
    if (_error != null) {
      return Padding(
        padding: EdgeInsets.only(top: topInset),
        child: KeEmptyState(
          icon: Icons.error_outline,
          title: context.l10n.searchUnavailable,
          message: _error!,
          iconColor: tokens.colors.danger,
        ),
      );
    }

    if (_currentQuery.isEmpty) {
      return Padding(
        padding: EdgeInsets.only(top: topInset),
        child: KeEmptyState(
          icon: Icons.search,
          title: context.l10n.searchConversationsMessages,
          message: context.l10n.searchDescription,
        ),
      );
    }

    if (!_loading && _results.isEmpty) {
      return Padding(
        padding: EdgeInsets.only(top: topInset),
        child: KeEmptyState(
          icon: Icons.search_off,
          title: context.l10n.noMatchesFound,
          message: context.l10n.noMatchesHint,
        ),
      );
    }

    return ListView(
      padding: EdgeInsets.fromLTRB(
        0,
        topInset + tokens.spacing.md,
        0,
        MediaQuery.viewPaddingOf(context).bottom + tokens.spacing.lg,
      ),
      children: [
        KeListGroup(
          header: context.l10n.results,
          children: [
            for (final result in _results)
              Builder(
                builder: (context) {
                  final (sourceLabel, sourceIcon) = _sourceMetadata(result);
                  final timeStr = formatActivityTime(
                    result.timestampMs,
                    context.l10n,
                  );
                  final showSnippet =
                      result.snippet.isNotEmpty &&
                      (result.source !=
                              SearchResultSourceView.conversationTitle ||
                          result.snippet != result.conversationTitle);

                  return KeListRow(
                    leading: Container(
                      width: 36,
                      height: 36,
                      decoration: BoxDecoration(
                        color: tokens.colors.surfaceElevated,
                        borderRadius: BorderRadius.circular(
                          tokens.radii.control,
                        ),
                      ),
                      child: Icon(
                        sourceIcon,
                        size: 18,
                        color: tokens.colors.textSecondary,
                      ),
                    ),
                    title: result.conversationTitle,
                    titleMaxLines: 1,
                    subtitleWidget: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          sourceLabel,
                          style: tokens.typography.caption.copyWith(
                            color: tokens.colors.accent,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        if (showSnippet)
                          Text(
                            result.snippet,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: tokens.typography.subheadline.copyWith(
                              color: tokens.colors.textSecondary,
                            ),
                          ),
                      ],
                    ),
                    trailing: Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.end,
                      children: [
                        if (timeStr.isNotEmpty)
                          Text(
                            timeStr,
                            style: tokens.typography.caption.copyWith(
                              color: tokens.colors.textTertiary,
                            ),
                          ),
                        if (result.isArchived)
                          Text(
                            context.l10n.archived,
                            style: tokens.typography.caption.copyWith(
                              color: tokens.colors.textSecondary,
                            ),
                          ),
                      ],
                    ),
                    onTap: () => _openResult(result),
                  );
                },
              ),
          ],
        ),
      ],
    );
  }
}
