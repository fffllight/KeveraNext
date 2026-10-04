import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

/// Lightweight runtime bottom sheet for switching conversation Character, Persona, or PromptPreset in 1 tap.
class PromptContextQuickSwitchSheet extends StatefulWidget {
  const PromptContextQuickSwitchSheet({
    required this.conversation,
    required this.core,
    required this.onProfileUpdated,
    this.onOpenFullProfileDialog,
    this.initialTabIndex = 0,
    super.key,
  });

  final ConversationView conversation;
  final KeveraCore core;
  final ValueChanged<ConversationView> onProfileUpdated;
  final VoidCallback? onOpenFullProfileDialog;
  final int initialTabIndex;

  static Future<void> show({
    required BuildContext context,
    required ConversationView conversation,
    required KeveraCore core,
    required ValueChanged<ConversationView> onProfileUpdated,
    VoidCallback? onOpenFullProfileDialog,
    int initialTabIndex = 0,
  }) {
    return showKeSheet<void>(
      context: context,
      builder: (_) => PromptContextQuickSwitchSheet(
        conversation: conversation,
        core: core,
        onProfileUpdated: onProfileUpdated,
        onOpenFullProfileDialog: onOpenFullProfileDialog,
        initialTabIndex: initialTabIndex,
      ),
    );
  }

  @override
  State<PromptContextQuickSwitchSheet> createState() =>
      _PromptContextQuickSwitchSheetState();
}

class _PromptContextQuickSwitchSheetState
    extends State<PromptContextQuickSwitchSheet> {
  late int _selectedTab;
  List<CharacterView> _characters = [];
  List<PersonaView> _personas = [];
  List<PromptPresetSummaryView> _presets = [];
  bool _loading = true;

  @override
  void initState() {
    super.initState();
    _selectedTab = widget.initialTabIndex;
    _loadEntities();
  }

  Future<void> _loadEntities() async {
    try {
      final results = await Future.wait([
        widget.core.listCharacters(),
        widget.core.listPersonas(),
        widget.core.listPromptPresets(),
      ]);
      if (!mounted) return;
      setState(() {
        _characters = results[0] as List<CharacterView>;
        _personas = results[1] as List<PersonaView>;
        _presets = results[2] as List<PromptPresetSummaryView>;
        _loading = false;
      });
    } on Object catch (_) {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _selectCharacter(String? characterId) async {
    await _updateProfile(
      characterId: characterId,
      personaId: widget.conversation.personaId,
      promptPresetId: widget.conversation.promptPresetId,
    );
  }

  Future<void> _selectPersona(String? personaId) async {
    await _updateProfile(
      characterId: widget.conversation.characterId,
      personaId: personaId,
      promptPresetId: widget.conversation.promptPresetId,
    );
  }

  Future<void> _selectPreset(String promptPresetId) async {
    await _updateProfile(
      characterId: widget.conversation.characterId,
      personaId: widget.conversation.personaId,
      promptPresetId: promptPresetId,
    );
  }

  Future<void> _updateProfile({
    required String? characterId,
    required String? personaId,
    required String promptPresetId,
  }) async {
    try {
      await widget.core.updateConversationProfile(
        conversationId: widget.conversation.id,
        characterId: characterId,
        personaId: personaId,
        promptPresetId: promptPresetId,
      );
      HapticFeedback.selectionClick();
      if (!mounted) return;
      final updated = ConversationView(
        id: widget.conversation.id,
        title: widget.conversation.title,
        isPinned: widget.conversation.isPinned,
        isArchived: widget.conversation.isArchived,
        createdAtMs: widget.conversation.createdAtMs,
        updatedAtMs: widget.conversation.updatedAtMs,
        lastActivityAtMs: widget.conversation.lastActivityAtMs,
        characterId: characterId,
        personaId: personaId,
        promptPresetId: promptPresetId,
      );
      widget.onProfileUpdated(updated);
      Navigator.pop(context);
    } on Object catch (e) {
      if (!mounted) return;
      showKeNotice(
        context,
        e is CoreError
            ? coreErrorMessage(context.l10n, e)
            : context.l10n.updateContextFailed,
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return ColoredBox(
      color: colors.surface,
      child: SafeArea(
        child: ConstrainedBox(
          constraints: BoxConstraints(
            maxHeight: MediaQuery.sizeOf(context).height * 0.65,
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: EdgeInsets.symmetric(horizontal: tokens.spacing.lg),
                child: Row(
                  children: [
                    Icon(
                      Icons.tune_outlined,
                      color: colors.textSecondary,
                      size: 20,
                    ),
                    SizedBox(width: tokens.spacing.sm),
                    Text(
                      context.l10n.chatPromptContext,
                      style: tokens.typography.headline.copyWith(
                        color: colors.textPrimary,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                  ],
                ),
              ),
              SizedBox(height: tokens.spacing.xs),
              Padding(
                padding: EdgeInsets.symmetric(horizontal: tokens.spacing.lg),
                child: Text(
                  context.l10n.chatPromptContextHint,
                  style: tokens.typography.subheadline.copyWith(
                    color: colors.textTertiary,
                  ),
                ),
              ),
              SizedBox(height: tokens.spacing.md),
              Padding(
                padding: EdgeInsets.symmetric(horizontal: tokens.spacing.md),
                child: KeSegmentedControl<int>(
                  segments: [
                    KeSegment(
                      value: 0,
                      label: context.l10n.character,
                      icon: Icons.face_outlined,
                    ),
                    KeSegment(
                      value: 1,
                      label: context.l10n.persona,
                      icon: Icons.person_outline,
                    ),
                    KeSegment(
                      value: 2,
                      label: context.l10n.preset,
                      icon: Icons.tune_outlined,
                    ),
                  ],
                  selected: _selectedTab,
                  onChanged: (val) => setState(() => _selectedTab = val),
                ),
              ),
              SizedBox(height: tokens.spacing.sm),
              const Divider(height: 1),
              Expanded(
                child: _loading
                    ? const Center(child: KeActivityIndicator())
                    : switch (_selectedTab) {
                        0 => _buildCharacterList(tokens, colors),
                        1 => _buildPersonaList(tokens, colors),
                        _ => _buildPresetList(tokens, colors),
                      },
              ),
              if (widget.onOpenFullProfileDialog != null) ...[
                const Divider(height: 1),
                Padding(
                  padding: EdgeInsets.symmetric(
                    horizontal: tokens.spacing.md,
                    vertical: tokens.spacing.xs,
                  ),
                  child: KeButton(
                    onPressed: () {
                      Navigator.pop(context);
                      widget.onOpenFullProfileDialog!();
                    },
                    role: KeButtonRole.plain,
                    icon: Icons.settings_outlined,
                    label: context.l10n.advancedProfileSettings,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildCharacterList(KeTokens tokens, dynamic colors) {
    return ListView(
      children: [
        KeListRow(
          onTap: () => _selectCharacter(null),
          titleWidget: Text(
            context.l10n.noneDefaultAssistant,
            style: tokens.typography.bodyMedium.copyWith(
              color: colors.textPrimary,
            ),
          ),
          subtitleWidget: Text(
            context.l10n.standardHelpfulAssistant,
            style: tokens.typography.subheadline.copyWith(
              color: colors.textSecondary,
            ),
          ),
          showChevron: false,
          selected: widget.conversation.characterId == null,
          trailing: widget.conversation.characterId == null
              ? Icon(Icons.check, size: 20, color: colors.accent)
              : null,
        ),
        for (final char in _characters)
          KeListRow(
            onTap: () => _selectCharacter(char.id),
            titleWidget: Text(
              char.name,
              style: tokens.typography.bodyMedium.copyWith(
                color: colors.textPrimary,
                fontWeight: char.id == widget.conversation.characterId
                    ? FontWeight.bold
                    : FontWeight.normal,
              ),
            ),
            subtitleWidget: Text(
              char.definition.isEmpty
                  ? context.l10n.noDefinition
                  : char.definition,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: tokens.typography.subheadline.copyWith(
                color: colors.textSecondary,
              ),
            ),
            showChevron: false,
            leading: CharacterAvatar(
              core: widget.core,
              assetId: char.cardImageAssetId,
              name: char.name,
              size: 36,
            ),
            selected: widget.conversation.characterId == char.id,
            trailing: widget.conversation.characterId == char.id
                ? Icon(Icons.check, size: 20, color: colors.accent)
                : null,
          ),
      ],
    );
  }

  Widget _buildPersonaList(KeTokens tokens, dynamic colors) {
    return ListView(
      children: [
        KeListRow(
          onTap: () => _selectPersona(null),
          titleWidget: Text(
            context.l10n.noneDefaultUser,
            style: tokens.typography.bodyMedium.copyWith(
              color: colors.textPrimary,
            ),
          ),
          subtitleWidget: Text(
            context.l10n.standardUserPersona,
            style: tokens.typography.subheadline.copyWith(
              color: colors.textSecondary,
            ),
          ),
          showChevron: false,
          selected: widget.conversation.personaId == null,
          trailing: widget.conversation.personaId == null
              ? Icon(Icons.check, size: 20, color: colors.accent)
              : null,
        ),
        for (final persona in _personas)
          KeListRow(
            onTap: () => _selectPersona(persona.id),
            titleWidget: Text(
              persona.name,
              style: tokens.typography.bodyMedium.copyWith(
                color: colors.textPrimary,
                fontWeight: persona.id == widget.conversation.personaId
                    ? FontWeight.bold
                    : FontWeight.normal,
              ),
            ),
            subtitleWidget: Text(
              persona.content.isEmpty
                  ? context.l10n.noPersonaContent
                  : persona.content,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: tokens.typography.subheadline.copyWith(
                color: colors.textSecondary,
              ),
            ),
            showChevron: false,
            selected: widget.conversation.personaId == persona.id,
            trailing: widget.conversation.personaId == persona.id
                ? Icon(Icons.check, size: 20, color: colors.accent)
                : null,
          ),
      ],
    );
  }

  Widget _buildPresetList(KeTokens tokens, dynamic colors) {
    return ListView(
      children: [
        for (final preset in _presets)
          KeListRow(
            onTap: () => _selectPreset(preset.id),
            titleWidget: Text(
              preset.name,
              style: tokens.typography.bodyMedium.copyWith(
                color: colors.textPrimary,
                fontWeight: preset.id == widget.conversation.promptPresetId
                    ? FontWeight.bold
                    : FontWeight.normal,
              ),
            ),
            subtitleWidget: Text(
              preset.isDefault
                  ? context.l10n.defaultPreset
                  : context.l10n.customPreset,
              style: tokens.typography.subheadline.copyWith(
                color: colors.textSecondary,
              ),
            ),
            showChevron: false,
            selected: widget.conversation.promptPresetId == preset.id,
            trailing: widget.conversation.promptPresetId == preset.id
                ? Icon(Icons.check, size: 20, color: colors.accent)
                : null,
          ),
      ],
    );
  }
}
