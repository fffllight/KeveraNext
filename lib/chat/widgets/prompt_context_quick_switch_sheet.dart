import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/controls/ke_segmented_control.dart';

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
    final tokens = context.keTokens;
    return showModalBottomSheet<void>(
      context: context,
      showDragHandle: true,
      backgroundColor: tokens.colors.surface,
      isScrollControlled: true,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(
          top: Radius.circular(tokens.radii.sheet),
        ),
      ),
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
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            e is CoreError
                ? coreErrorMessage(context.l10n, e)
                : context.l10n.updateContextFailed,
          ),
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return Material(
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
                  style: tokens.typography.caption.copyWith(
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
                    ? const Center(child: CircularProgressIndicator())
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
                  child: TextButton.icon(
                    icon: const Icon(Icons.settings_outlined, size: 18),
                    label: Text(context.l10n.advancedProfileSettings),
                    onPressed: () {
                      Navigator.pop(context);
                      widget.onOpenFullProfileDialog!();
                    },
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
        ListTile(
          leading: Icon(
            widget.conversation.characterId == null
                ? Icons.radio_button_checked
                : Icons.radio_button_unchecked,
            color: widget.conversation.characterId == null
                ? colors.accent
                : colors.textSecondary,
          ),
          title: Text(
            context.l10n.noneDefaultAssistant,
            style: tokens.typography.bodyMedium.copyWith(
              color: colors.textPrimary,
            ),
          ),
          subtitle: Text(
            context.l10n.standardHelpfulAssistant,
            style: tokens.typography.caption.copyWith(
              color: colors.textSecondary,
            ),
          ),
          onTap: () => _selectCharacter(null),
        ),
        for (final char in _characters)
          ListTile(
            leading: Icon(
              widget.conversation.characterId == char.id
                  ? Icons.radio_button_checked
                  : Icons.radio_button_unchecked,
              color: widget.conversation.characterId == char.id
                  ? colors.accent
                  : colors.textSecondary,
            ),
            trailing: CharacterAvatar(
              core: widget.core,
              assetId: char.cardImageAssetId,
              name: char.name,
              size: 36,
            ),
            title: Text(
              char.name,
              style: tokens.typography.bodyMedium.copyWith(
                color: colors.textPrimary,
                fontWeight: char.id == widget.conversation.characterId
                    ? FontWeight.bold
                    : FontWeight.normal,
              ),
            ),
            subtitle: Text(
              char.definition.isEmpty
                  ? context.l10n.noDefinition
                  : char.definition,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: tokens.typography.caption.copyWith(
                color: colors.textSecondary,
              ),
            ),
            onTap: () => _selectCharacter(char.id),
          ),
      ],
    );
  }

  Widget _buildPersonaList(KeTokens tokens, dynamic colors) {
    return ListView(
      children: [
        ListTile(
          leading: Icon(
            widget.conversation.personaId == null
                ? Icons.radio_button_checked
                : Icons.radio_button_unchecked,
            color: widget.conversation.personaId == null
                ? colors.accent
                : colors.textSecondary,
          ),
          title: Text(
            context.l10n.noneDefaultUser,
            style: tokens.typography.bodyMedium.copyWith(
              color: colors.textPrimary,
            ),
          ),
          subtitle: Text(
            context.l10n.standardUserPersona,
            style: tokens.typography.caption.copyWith(
              color: colors.textSecondary,
            ),
          ),
          onTap: () => _selectPersona(null),
        ),
        for (final persona in _personas)
          ListTile(
            leading: Icon(
              widget.conversation.personaId == persona.id
                  ? Icons.radio_button_checked
                  : Icons.radio_button_unchecked,
              color: widget.conversation.personaId == persona.id
                  ? colors.accent
                  : colors.textSecondary,
            ),
            title: Text(
              persona.name,
              style: tokens.typography.bodyMedium.copyWith(
                color: colors.textPrimary,
                fontWeight: persona.id == widget.conversation.personaId
                    ? FontWeight.bold
                    : FontWeight.normal,
              ),
            ),
            subtitle: Text(
              persona.content.isEmpty
                  ? context.l10n.noPersonaContent
                  : persona.content,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: tokens.typography.caption.copyWith(
                color: colors.textSecondary,
              ),
            ),
            onTap: () => _selectPersona(persona.id),
          ),
      ],
    );
  }

  Widget _buildPresetList(KeTokens tokens, dynamic colors) {
    return ListView(
      children: [
        for (final preset in _presets)
          ListTile(
            leading: Icon(
              widget.conversation.promptPresetId == preset.id
                  ? Icons.radio_button_checked
                  : Icons.radio_button_unchecked,
              color: widget.conversation.promptPresetId == preset.id
                  ? colors.accent
                  : colors.textSecondary,
            ),
            title: Text(
              preset.name,
              style: tokens.typography.bodyMedium.copyWith(
                color: colors.textPrimary,
                fontWeight: preset.id == widget.conversation.promptPresetId
                    ? FontWeight.bold
                    : FontWeight.normal,
              ),
            ),
            subtitle: Text(
              preset.isDefault
                  ? context.l10n.defaultPreset
                  : context.l10n.customPreset,
              style: tokens.typography.caption.copyWith(
                color: colors.textSecondary,
              ),
            ),
            onTap: () => _selectPreset(preset.id),
          ),
      ],
    );
  }
}
