import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';

class ConversationProfileDialog extends StatefulWidget {
  const ConversationProfileDialog({
    required this.core,
    required this.conversation,
    required this.currentUserInput,
    required this.onProfileUpdated,
    super.key,
  });

  final KeveraCore core;
  final ConversationView conversation;
  final String currentUserInput;
  final ValueChanged<ConversationView> onProfileUpdated;

  @override
  State<ConversationProfileDialog> createState() =>
      _ConversationProfileDialogState();
}

class _ConversationProfileDialogState extends State<ConversationProfileDialog> {
  List<CharacterView> _characters = [];
  List<PersonaView> _personas = [];
  List<PromptPresetSummaryView> _presets = [];

  String? _selectedCharacterId;
  String? _selectedPersonaId;
  late String _selectedPresetId;

  bool _loading = true;
  bool _saving = false;
  String? _errorMessage;

  @override
  void initState() {
    super.initState();
    _selectedCharacterId = widget.conversation.characterId;
    _selectedPersonaId = widget.conversation.personaId;
    _selectedPresetId = widget.conversation.promptPresetId;
    _loadEntities();
  }

  Future<void> _loadEntities() async {
    try {
      final characters = await widget.core.listCharacters();
      final personas = await widget.core.listPersonas();
      final presets = await widget.core.listPromptPresets();
      if (!mounted) {
        return;
      }
      setState(() {
        _characters = characters;
        _personas = personas;
        _presets = presets;
        // Verify that selected IDs still exist
        if (_selectedCharacterId != null &&
            !_characters.any((c) => c.id == _selectedCharacterId)) {
          _selectedCharacterId = null;
        }
        if (_selectedPersonaId != null &&
            !_personas.any((p) => p.id == _selectedPersonaId)) {
          _selectedPersonaId = null;
        }
        if (!_presets.any((p) => p.id == _selectedPresetId) &&
            _presets.isNotEmpty) {
          _selectedPresetId = _presets.first.id;
        }
        _loading = false;
      });
    } on Object catch (error) {
      if (mounted) {
        setState(() {
          _loading = false;
          _errorMessage = error is CoreError
              ? coreErrorMessage(context.l10n, error)
              : context.l10n.loadRpEntitiesFailed;
        });
      }
    }
  }

  Future<void> _save() async {
    if (_saving) {
      return;
    }
    setState(() {
      _saving = true;
      _errorMessage = null;
    });
    try {
      await widget.core.updateConversationProfile(
        conversationId: widget.conversation.id,
        characterId: _selectedCharacterId,
        personaId: _selectedPersonaId,
        promptPresetId: _selectedPresetId,
      );
      if (!mounted) {
        return;
      }
      final updated = ConversationView(
        id: widget.conversation.id,
        title: widget.conversation.title,
        isPinned: widget.conversation.isPinned,
        isArchived: widget.conversation.isArchived,
        createdAtMs: widget.conversation.createdAtMs,
        updatedAtMs: widget.conversation.updatedAtMs,
        lastActivityAtMs: widget.conversation.lastActivityAtMs,
        characterId: _selectedCharacterId,
        personaId: _selectedPersonaId,
        promptPresetId: _selectedPresetId,
      );
      widget.onProfileUpdated(updated);
      Navigator.pop(context, true);
    } on Object catch (error) {
      if (mounted) {
        setState(() {
          _saving = false;
          _errorMessage = error is CoreError
              ? coreErrorMessage(context.l10n, error)
              : context.l10n.updateConversationProfileFailed;
        });
      }
    }
  }

  bool get _hasUnsavedChanges =>
      _selectedCharacterId != widget.conversation.characterId ||
      _selectedPersonaId != widget.conversation.personaId ||
      _selectedPresetId != widget.conversation.promptPresetId;

  void _openPreview() {
    if (_hasUnsavedChanges) {
      return;
    }
    Navigator.of(context).push<void>(
      MaterialPageRoute(
        builder: (context) => PromptPreviewPage(
          core: widget.core,
          conversationId: widget.conversation.id,
          currentUserInput: widget.currentUserInput,
        ),
      ),
    );
  }

  Future<void> _openRpLibrary() async {
    await Navigator.of(context).push<void>(
      MaterialPageRoute(builder: (context) => RpLibraryPage(core: widget.core)),
    );
    if (mounted) {
      _loadEntities();
    }
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text(context.l10n.conversationProfile),
      content: _loading
          ? const SizedBox(
              height: 120,
              child: Center(child: CircularProgressIndicator()),
            )
          : SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (_errorMessage != null)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 12),
                      child: Text(
                        _errorMessage!,
                        style: TextStyle(
                          color: Theme.of(context).colorScheme.error,
                        ),
                      ),
                    ),
                  ConversationProfileForm(
                    characters: _characters,
                    personas: _personas,
                    presets: _presets,
                    selectedCharacterId: _selectedCharacterId,
                    selectedPersonaId: _selectedPersonaId,
                    selectedPresetId: _selectedPresetId,
                    hasUnsavedChanges: _hasUnsavedChanges,
                    onCharacterChanged: (val) =>
                        setState(() => _selectedCharacterId = val),
                    onPersonaChanged: (val) =>
                        setState(() => _selectedPersonaId = val),
                    onPresetChanged: (val) {
                      if (val != null) {
                        setState(() => _selectedPresetId = val);
                      }
                    },
                    onPreview: _openPreview,
                    onOpenRpLibrary: _openRpLibrary,
                  ),
                ],
              ),
            ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context, false),
          child: Text(context.l10n.cancel),
        ),
        FilledButton(
          onPressed: _loading || _saving ? null : _save,
          child: Text(context.l10n.saveProfile),
        ),
      ],
    );
  }
}

class ConversationProfileForm extends StatelessWidget {
  const ConversationProfileForm({
    required this.characters,
    required this.personas,
    required this.presets,
    required this.selectedCharacterId,
    required this.selectedPersonaId,
    required this.selectedPresetId,
    required this.hasUnsavedChanges,
    required this.onCharacterChanged,
    required this.onPersonaChanged,
    required this.onPresetChanged,
    required this.onPreview,
    required this.onOpenRpLibrary,
    super.key,
  });

  final List<CharacterView> characters;
  final List<PersonaView> personas;
  final List<PromptPresetSummaryView> presets;
  final String? selectedCharacterId;
  final String? selectedPersonaId;
  final String selectedPresetId;
  final bool hasUnsavedChanges;
  final ValueChanged<String?> onCharacterChanged;
  final ValueChanged<String?> onPersonaChanged;
  final ValueChanged<String?> onPresetChanged;
  final VoidCallback onPreview;
  final VoidCallback onOpenRpLibrary;

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // Character selector
        InputDecorator(
          decoration: InputDecoration(
            labelText: context.l10n.characterAiPersona,
            border: const OutlineInputBorder(),
          ),
          child: DropdownButtonHideUnderline(
            child: DropdownButton<String?>(
              isExpanded: true,
              value: selectedCharacterId,
              items: [
                DropdownMenuItem<String?>(
                  value: null,
                  child: Text(context.l10n.noneDefaultAssistant),
                ),
                for (final character in characters)
                  DropdownMenuItem<String?>(
                    value: character.id,
                    child: Text(character.name),
                  ),
              ],
              onChanged: onCharacterChanged,
            ),
          ),
        ),
        const SizedBox(height: 16),
        // Persona selector
        InputDecorator(
          decoration: InputDecoration(
            labelText: context.l10n.personaUserPersona,
            border: const OutlineInputBorder(),
          ),
          child: DropdownButtonHideUnderline(
            child: DropdownButton<String?>(
              isExpanded: true,
              value: selectedPersonaId,
              items: [
                DropdownMenuItem<String?>(
                  value: null,
                  child: Text(context.l10n.noneDefaultUser),
                ),
                for (final persona in personas)
                  DropdownMenuItem<String?>(
                    value: persona.id,
                    child: Text(persona.name),
                  ),
              ],
              onChanged: onPersonaChanged,
            ),
          ),
        ),
        const SizedBox(height: 16),
        // Prompt Preset selector
        InputDecorator(
          decoration: InputDecoration(
            labelText: context.l10n.promptPreset,
            border: const OutlineInputBorder(),
          ),
          child: DropdownButtonHideUnderline(
            child: DropdownButton<String>(
              isExpanded: true,
              value: selectedPresetId,
              items: [
                for (final preset in presets)
                  DropdownMenuItem<String>(
                    value: preset.id,
                    child: Text(
                      preset.isDefault
                          ? context.l10n.namedDefault(preset.name)
                          : preset.name,
                    ),
                  ),
              ],
              onChanged: onPresetChanged,
            ),
          ),
        ),
        const SizedBox(height: 16),
        Row(
          children: [
            Expanded(
              child: Tooltip(
                message: hasUnsavedChanges
                    ? context.l10n.saveProfileBeforePreview
                    : '',
                child: OutlinedButton.icon(
                  onPressed: hasUnsavedChanges ? null : onPreview,
                  icon: const Icon(Icons.preview_outlined, size: 18),
                  label: Text(context.l10n.preview),
                ),
              ),
            ),
            const SizedBox(width: 8),
            Expanded(
              child: OutlinedButton.icon(
                onPressed: onOpenRpLibrary,
                icon: const Icon(Icons.auto_stories_outlined, size: 18),
                label: Text(context.l10n.rpLibrary),
              ),
            ),
          ],
        ),
        if (hasUnsavedChanges)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(
              context.l10n.saveProfileBeforePreview,
              style: TextStyle(
                fontSize: 12,
                color: Theme.of(context).colorScheme.onSurfaceVariant,
              ),
              textAlign: TextAlign.center,
            ),
          ),
      ],
    );
  }
}
