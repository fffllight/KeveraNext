import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/conversations/format_time.dart';
import 'package:kevera_next/moments/moment_feed_page.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/rp/album/album_shelf_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

/// Character Home page — the dedicated destination for "using" a Character.
/// Provides 1-tap Continue Chat, New Chat, Media (Gallery/Moments), and Edit.
class CharacterHomePage extends StatefulWidget {
  const CharacterHomePage({
    required this.character,
    required this.core,
    this.credentialStore,
    this.documentBridge,
    this.onCharacterChanged,
    super.key,
  });

  final CharacterView character;
  final KeveraCore core;
  final ProviderCredentialStore? credentialStore;
  final DocumentPlatformBridge? documentBridge;
  final VoidCallback? onCharacterChanged;

  @override
  State<CharacterHomePage> createState() => _CharacterHomePageState();
}

class _CharacterHomePageState extends State<CharacterHomePage> {
  late CharacterView _character;
  List<ConversationSummaryView> _characterConversations = [];
  bool _loading = true;
  bool _expandedDescription = false;

  @override
  void initState() {
    super.initState();
    _character = widget.character;
    unawaited(_loadData());
  }

  Future<void> _loadData() async {
    try {
      final updatedChar = await widget.core.getCharacter(id: _character.id);
      final allSummaries = await widget.core.listConversationSummaries(
        archived: false,
      );
      if (!mounted) return;
      setState(() {
        if (updatedChar != null) {
          _character = updatedChar;
        }
        _characterConversations =
            allSummaries.where((s) => s.characterId == _character.id).toList()
              ..sort(
                (a, b) => b.lastActivityAtMs.compareTo(a.lastActivityAtMs),
              );
        _loading = false;
      });
    } on Object catch (_) {
      if (mounted) {
        setState(() => _loading = false);
      }
    }
  }

  Future<void> _continueRecentChat() async {
    if (_characterConversations.isNotEmpty) {
      await _openChat(_characterConversations.first.id);
    } else {
      await _startNewChat();
    }
  }

  Future<void> _startNewChat() async {
    try {
      final newConv = await widget.core.createConversationWithProfile(
        title: _character.name,
        characterId: _character.id,
      );
      if (!mounted) return;
      await _openChat(newConv.id);
    } on Object catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            e is CoreError
                ? e.userMessage
                : 'Could not create conversation: $e',
          ),
        ),
      );
    }
  }

  Future<void> _openChat(String conversationId) async {
    final credStore = widget.credentialStore ?? ProviderCredentialStore();
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ChatPage(
          core: widget.core,
          credentialStore: credStore,
          initialConversationId: conversationId,
        ),
      ),
    );
    if (mounted) {
      await _loadData();
    }
  }

  Future<void> _editCharacter() async {
    final nameCtrl = TextEditingController(text: _character.name);
    final defCtrl = TextEditingController(text: _character.definition);

    final result = await showDialog<(String, String)>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Edit Character'),
        content: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextField(
                controller: nameCtrl,
                autofocus: true,
                decoration: const InputDecoration(
                  labelText: 'Character Name',
                  border: OutlineInputBorder(),
                ),
              ),
              const SizedBox(height: 12),
              TextField(
                controller: defCtrl,
                minLines: 3,
                maxLines: 8,
                decoration: const InputDecoration(
                  labelText: 'Character Definition',
                  border: OutlineInputBorder(),
                ),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () {
              final name = nameCtrl.text.trim();
              if (name.isEmpty) return;
              Navigator.pop(context, (name, defCtrl.text));
            },
            child: const Text('Save'),
          ),
        ],
      ),
    );

    nameCtrl.dispose();
    defCtrl.dispose();

    if (result == null || !mounted) return;

    try {
      await widget.core.updateCharacter(
        id: _character.id,
        name: result.$1,
        definition: result.$2,
      );
      widget.onCharacterChanged?.call();
      await _loadData();
    } on Object catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              error is CoreError
                  ? error.userMessage
                  : 'Could not update character.',
            ),
          ),
        );
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: _character.name,
        actions: [
          IconButton(
            tooltip: 'Edit Character',
            icon: const Icon(Icons.edit_outlined),
            onPressed: _editCharacter,
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              padding: EdgeInsets.fromLTRB(
                tokens.spacing.md,
                MediaQuery.viewPaddingOf(context).top +
                    tokens.sizes.navHeight +
                    12,
                tokens.spacing.md,
                MediaQuery.viewPaddingOf(context).bottom + 32,
              ),
              children: [
                // Hero Card
                KeCard(
                  padding: EdgeInsets.all(tokens.spacing.lg),
                  child: Column(
                    children: [
                      CharacterAvatar(
                        core: widget.core,
                        assetId: _character.cardImageAssetId,
                        name: _character.name,
                        size: 72,
                      ),
                      SizedBox(height: tokens.spacing.md),
                      Text(
                        _character.name,
                        style: tokens.typography.headline.copyWith(
                          color: colors.textPrimary,
                          fontWeight: FontWeight.bold,
                        ),
                        textAlign: TextAlign.center,
                      ),
                      SizedBox(height: tokens.spacing.xs),
                      if (_character.definition.isNotEmpty) ...[
                        Text(
                          _character.definition,
                          style: tokens.typography.subheadline.copyWith(
                            color: colors.textSecondary,
                            height: 1.4,
                          ),
                          maxLines: _expandedDescription ? null : 3,
                          overflow: _expandedDescription
                              ? TextOverflow.visible
                              : TextOverflow.ellipsis,
                          textAlign: TextAlign.center,
                        ),
                        if (_character.definition.length > 120) ...[
                          const SizedBox(height: 4),
                          GestureDetector(
                            onTap: () {
                              setState(() {
                                _expandedDescription = !_expandedDescription;
                              });
                            },
                            child: Text(
                              _expandedDescription ? 'Show less' : 'Read more',
                              style: tokens.typography.caption.copyWith(
                                color: colors.accent,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ),
                        ],
                      ] else ...[
                        Text(
                          'No definition provided.',
                          style: tokens.typography.caption.copyWith(
                            color: colors.textTertiary,
                            fontStyle: FontStyle.italic,
                          ),
                        ),
                      ],
                      SizedBox(height: tokens.spacing.lg),

                      // Primary Action Buttons
                      Row(
                        children: [
                          Expanded(
                            child: FilledButton.icon(
                              style: FilledButton.styleFrom(
                                padding: const EdgeInsets.symmetric(
                                  vertical: 12,
                                ),
                              ),
                              onPressed: _continueRecentChat,
                              icon: const Icon(
                                Icons.chat_bubble_outline,
                                size: 18,
                              ),
                              label: Text(
                                _characterConversations.isNotEmpty
                                    ? 'Continue Chat'
                                    : 'Start Chat',
                              ),
                            ),
                          ),
                          SizedBox(width: tokens.spacing.sm),
                          Expanded(
                            child: FilledButton.tonalIcon(
                              style: FilledButton.styleFrom(
                                padding: const EdgeInsets.symmetric(
                                  vertical: 12,
                                ),
                              ),
                              onPressed: _startNewChat,
                              icon: const Icon(
                                Icons.add_comment_outlined,
                                size: 18,
                              ),
                              label: const Text('New Chat'),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),

                SizedBox(height: tokens.spacing.md),

                // Media & Discover Section
                KeListGroup(
                  header: 'Media & Discover',
                  children: [
                    KeListRow(
                      leading: Icon(
                        Icons.photo_library_outlined,
                        color: colors.accent,
                      ),
                      title: 'Gallery',
                      subtitle: 'Visual assets & generated pictures',
                      trailing: const Icon(Icons.chevron_right),
                      onTap: () {
                        Navigator.of(context).push(
                          MaterialPageRoute(
                            builder: (_) => AlbumShelfPage(
                              repository: CoreAlbumRepository(widget.core),
                              documentBridge:
                                  widget.documentBridge ??
                                  DocumentPlatformBridge.instance,
                            ),
                          ),
                        );
                      },
                    ),
                    KeListRow(
                      leading: Icon(
                        Icons.bubble_chart_outlined,
                        color: colors.accent,
                      ),
                      title: 'Moments',
                      subtitle: 'Character updates and shared stories',
                      trailing: const Icon(Icons.chevron_right),
                      onTap: () {
                        final credStore =
                            widget.credentialStore ?? ProviderCredentialStore();
                        Navigator.of(context).push(
                          MaterialPageRoute(
                            builder: (_) => MomentFeedPage(
                              core: widget.core,
                              credentialStore: credStore,
                            ),
                          ),
                        );
                      },
                    ),
                  ],
                ),

                SizedBox(height: tokens.spacing.md),

                // Recent Chats Section
                KeListGroup(
                  header: 'Recent Chats',
                  children: [
                    if (_characterConversations.isEmpty)
                      Padding(
                        padding: EdgeInsets.symmetric(
                          horizontal: tokens.spacing.lg,
                          vertical: tokens.spacing.md,
                        ),
                        child: Text(
                          'No conversations with ${_character.name} yet.',
                          style: tokens.typography.subheadline.copyWith(
                            color: colors.textTertiary,
                          ),
                        ),
                      )
                    else
                      for (final summary in _characterConversations)
                        KeListRow(
                          title: summary.title,
                          subtitle:
                              summary.lastMessagePreview ?? 'No messages yet',
                          trailing: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Text(
                                formatActivityTime(summary.lastActivityAtMs),
                                style: tokens.typography.caption.copyWith(
                                  color: colors.textTertiary,
                                ),
                              ),
                              const SizedBox(width: 4),
                              const Icon(Icons.chevron_right),
                            ],
                          ),
                          onTap: () => _openChat(summary.id),
                        ),
                  ],
                ),
              ],
            ),
    );
  }
}
