import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/conversations/conversation_preview.dart';
import 'package:kevera_next/conversations/format_time.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/moments/moment_feed_page.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_detail_page.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/rp/character_card_editor_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/album.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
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
      final greetings = [
        ?_character.firstMessage,
        ..._character.alternateGreetings,
      ];
      int? greetingIndex;
      if (greetings.length > 1) {
        greetingIndex = await _chooseGreeting(greetings);
        if (greetingIndex == null) return;
      } else if (greetings.isNotEmpty) {
        greetingIndex = 0;
      }
      final newConv = await widget.core.createCharacterChat(
        characterId: _character.id,
        greetingIndex: greetingIndex,
      );
      if (!mounted) return;
      await _openChat(newConv.id);
    } on Object catch (e) {
      if (!mounted) return;
      showKeNotice(
        context,
        e is CoreError
            ? coreErrorMessage(context.l10n, e)
            : context.l10n.createConversationFailed,
      );
    }
  }

  Future<int?> _chooseGreeting(List<String> greetings) {
    var selected = 0;
    return showDialog<int>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, setState) => KeDialog(
          title: Text(context.l10n.interopFirstMessage),
          content: KeSelect<int>(
            key: const ValueKey('character_greeting_selector'),
            value: selected,
            items: [
              for (var index = 0; index < greetings.length; index++)
                KeSelectItem(value: index, label: greetings[index]),
            ],
            onChanged: (value) {
              if (value != null) setState(() => selected = value);
            },
            label: context.l10n.interopFirstMessage,
            isExpanded: true,
          ),
          actions: [
            KeButton(
              onPressed: () => Navigator.pop(context),
              role: KeButtonRole.plain,
              label: context.l10n.cancel,
            ),
            KeButton(
              onPressed: () => Navigator.pop(context, selected),
              role: KeButtonRole.primary,
              label: context.l10n.startChat,
            ),
          ],
        ),
      ),
    );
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
    await CharacterCardEditorPage.show(context, widget.core, _character.id);
    widget.onCharacterChanged?.call();
    await _loadData();
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final hasConversations = _characterConversations.isNotEmpty;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(title: _character.name),
      body: _loading
          ? const Center(child: KeActivityIndicator())
          : ListView(
              padding: EdgeInsets.fromLTRB(
                tokens.spacing.lg,
                MediaQuery.viewPaddingOf(context).top +
                    tokens.sizes.navHeight +
                    12,
                tokens.spacing.lg,
                MediaQuery.viewPaddingOf(context).bottom + 32,
              ),
              children: [
                // Unboxed Hero Section
                Center(
                  child: CharacterAvatar(
                    core: widget.core,
                    assetId: _character.cardImageAssetId,
                    name: _character.name,
                    size: 80,
                  ),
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
                    Center(
                      child: GestureDetector(
                        onTap: () {
                          setState(() {
                            _expandedDescription = !_expandedDescription;
                          });
                        },
                        child: Text(
                          _expandedDescription
                              ? context.l10n.showLess
                              : context.l10n.readMore,
                          style: tokens.typography.caption.copyWith(
                            color: colors.accent,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                    ),
                  ],
                ] else ...[
                  Text(
                    context.l10n.noDefinitionProvided,
                    style: tokens.typography.caption.copyWith(
                      color: colors.textTertiary,
                      fontStyle: FontStyle.italic,
                    ),
                    textAlign: TextAlign.center,
                  ),
                ],

                SizedBox(height: tokens.spacing.lg),

                // Primary Action Buttons
                if (hasConversations)
                  Row(
                    children: [
                      Expanded(
                        child: KeButton(
                          onPressed: _continueRecentChat,
                          icon: Icons.chat_bubble_outline,
                          label: context.l10n.continueChat,
                        ),
                      ),
                      SizedBox(width: tokens.spacing.sm),
                      Expanded(
                        child: KeButton(
                          onPressed: _startNewChat,
                          icon: Icons.add_comment_outlined,
                          label: context.l10n.newChat,
                          role: KeButtonRole.secondary,
                        ),
                      ),
                    ],
                  )
                else
                  SizedBox(
                    width: double.infinity,
                    child: KeButton(
                      onPressed: _startNewChat,
                      icon: Icons.chat_bubble_outline,
                      label: context.l10n.startChat,
                    ),
                  ),

                SizedBox(height: tokens.spacing.sm),

                // Media quick links
                Wrap(
                  alignment: WrapAlignment.center,
                  spacing: tokens.spacing.sm,
                  children: [
                    KeButton(
                      onPressed: () {
                        Navigator.of(context).push(
                          MaterialPageRoute(
                            builder: (_) => AlbumDetailPage(
                              repository: CoreAlbumRepository(widget.core),
                              bucket: AlbumBucketView(
                                characterId: _character.id,
                                characterName: _character.name,
                                coverAssetId: '',
                                photoCount: 0,
                                latestPhotoAtMs: 0,
                              ),
                              documentBridge:
                                  widget.documentBridge ??
                                  DocumentPlatformBridge.instance,
                            ),
                          ),
                        );
                      },
                      role: KeButtonRole.plain,
                      icon: Icons.photo_library_outlined,
                      label: context.l10n.galleryTitle,
                      minWidth: 48,
                      minHeight: 48,
                      foregroundColor: colors.textSecondary,
                    ),
                    KeButton(
                      onPressed: () {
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
                      role: KeButtonRole.plain,
                      icon: Icons.bubble_chart_outlined,
                      label: context.l10n.moments,
                      minWidth: 48,
                      minHeight: 48,
                      foregroundColor: colors.textSecondary,
                    ),
                  ],
                ),

                // Recent Chats Section (Capped at 3, lightweight, no management actions)
                if (hasConversations) ...[
                  SizedBox(height: tokens.spacing.xl),
                  KeListGroup(
                    header: context.l10n.recentChats,
                    margin: EdgeInsets.zero,
                    children: [
                      for (final summary in _characterConversations.take(3))
                        KeListRow(
                          leading: Icon(
                            Icons.chat_bubble_outline,
                            size: 20,
                            color: colors.textSecondary,
                          ),
                          title: summary.title,
                          titleMaxLines: 1,
                          subtitle: localizedConversationPreview(
                            context.l10n,
                            summary,
                          ),
                          subtitleMaxLines: 1,
                          trailing: Text(
                            formatActivityTime(
                              summary.lastActivityAtMs,
                              context.l10n,
                            ),
                            style: tokens.typography.caption.copyWith(
                              color: colors.textTertiary,
                            ),
                          ),
                          onTap: () => _openChat(summary.id),
                        ),
                    ],
                  ),
                ],

                SizedBox(height: tokens.spacing.xl),
                Center(
                  child: KeButton(
                    icon: Icons.edit_outlined,
                    label: context.l10n.editCharacter,
                    role: KeButtonRole.secondary,
                    onPressed: _editCharacter,
                  ),
                ),
              ],
            ),
    );
  }
}
