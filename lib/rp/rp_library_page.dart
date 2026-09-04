import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/character_home_page.dart';
import 'package:kevera_next/rp/prompt_settings_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class RpLibraryPage extends StatefulWidget {
  RpLibraryPage({
    required this.core,
    this.credentialStore,
    DocumentPlatformBridge? documentBridge,
    this.initialTab = 0,
    this.title,
    super.key,
  }) : documentBridge = documentBridge ?? DocumentPlatformBridge.instance;

  final KeveraCore core;
  final ProviderCredentialStore? credentialStore;
  final DocumentPlatformBridge documentBridge;
  final int initialTab;
  final String? title;

  @override
  State<RpLibraryPage> createState() => _RpLibraryPageState();
}

class _RpLibraryPageState extends State<RpLibraryPage> {
  List<CharacterView> _characters = [];
  List<PersonaView> _personas = [];
  List<PromptPresetSummaryView> _presets = [];

  bool _loading = true;

  @override
  void initState() {
    super.initState();
    _loadAll();
  }

  Future<void> _loadAll() async {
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
        _loading = false;
      });
    } on Object catch (error) {
      if (mounted) {
        setState(() => _loading = false);
        _showError(error, 'Failed to load RP library.');
      }
    }
  }

  void _showError(Object error, String fallback) {
    if (!mounted) {
      return;
    }
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(error is CoreError ? error.userMessage : fallback),
      ),
    );
  }

  // --- Character Handlers ---
  Future<void> _createCharacter() async {
    final result = await _showEntityDialog(
      title: 'New Character',
      nameLabel: 'Character Name',
      contentLabel: 'Character Definition',
    );
    if (result == null) {
      return;
    }
    try {
      await widget.core.createCharacter(name: result.$1, definition: result.$2);
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not create character.');
    }
  }

  Future<void> _editCharacter(CharacterView character) async {
    final result = await _showEntityDialog(
      title: 'Edit Character',
      initialName: character.name,
      initialContent: character.definition,
      nameLabel: 'Character Name',
      contentLabel: 'Character Definition',
    );
    if (result == null) {
      return;
    }
    try {
      await widget.core.updateCharacter(
        id: character.id,
        name: result.$1,
        definition: result.$2,
      );
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not update character.');
    }
  }

  Future<void> _duplicateCharacter(CharacterView character) async {
    try {
      await widget.core.duplicateCharacter(id: character.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not duplicate character.');
    }
  }

  Future<void> _deleteCharacter(CharacterView character) async {
    final confirmed = await _confirmDelete(
      'Delete Character?',
      '“${character.name}” will be removed. Conversations bound to it will fall back to having no character.',
    );
    if (confirmed != true) {
      return;
    }
    try {
      await widget.core.deleteCharacter(id: character.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not delete character.');
    }
  }

  Future<void> _importCharacterCard() async {
    try {
      final path = await widget.documentBridge.openDocument(
        mimeTypes: ['application/json', 'image/png'],
      );
      if (path == null) {
        return;
      }
      try {
        if (!mounted) return;
        final file = File(path);
        // Match the Core payload cap before allocating bytes across the bridge.
        const maxCardBytes = 10 * 1024 * 1024;
        final input = await file.open();
        final Uint8List bytes;
        try {
          if (await input.length() > maxCardBytes) {
            throw const FormatException('Character card exceeds 10 MiB.');
          }
          bytes = await input.read(maxCardBytes + 1);
          if (bytes.length > maxCardBytes) {
            throw const FormatException('Character card exceeds 10 MiB.');
          }
        } finally {
          await input.close();
        }
        // The bridge sniffs the container format from the PNG magic bytes, so
        // content URIs without file extensions work as well.
        final isPng =
            bytes.length >= 8 &&
            bytes[0] == 0x89 &&
            bytes[1] == 0x50 &&
            bytes[2] == 0x4E &&
            bytes[3] == 0x47;
        final character = await widget.core.importCharacterCard(bytes: bytes);
        _loadAll();
        if (mounted) {
          final lostCardImage = isPng && character.cardImageAssetId == null;
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Text(
                lostCardImage
                    ? 'Character "${character.name}" imported '
                          '(card image could not be stored).'
                    : 'Character "${character.name}" imported.',
              ),
            ),
          );
        }
      } finally {
        await widget.documentBridge.deleteImportedDocument(path);
      }
    } on Object catch (error) {
      _showError(error, 'Could not import character card.');
    }
  }

  Future<void> _exportCharacterCard(CharacterView character) async {
    final format = await showDialog<String>(
      context: context,
      builder: (context) => SimpleDialog(
        title: const Text('Export character card'),
        children: [
          SimpleDialogOption(
            onPressed: () => Navigator.of(context).pop('json'),
            child: const Padding(
              padding: EdgeInsets.symmetric(vertical: 8),
              child: Row(
                children: [
                  Icon(Icons.data_object_outlined),
                  SizedBox(width: 12),
                  Text('JSON (.json)'),
                ],
              ),
            ),
          ),
          SimpleDialogOption(
            onPressed: () => Navigator.of(context).pop('png'),
            child: const Padding(
              padding: EdgeInsets.symmetric(vertical: 8),
              child: Row(
                children: [
                  Icon(Icons.image_outlined),
                  SizedBox(width: 12),
                  Text('PNG with embedded card (.png)'),
                ],
              ),
            ),
          ),
        ],
      ),
    );

    if (format == null || !mounted) {
      return;
    }

    String? tempPath;
    try {
      final tempDir = Directory.systemTemp;
      tempPath =
          '${tempDir.path}/export_${character.id}_${DateTime.now().millisecondsSinceEpoch}.$format';
      await widget.core.exportCharacterCard(
        id: character.id,
        format: format,
        destPath: tempPath,
      );

      final mimeType = format == 'png' ? 'image/png' : 'application/json';
      final saved = await widget.documentBridge.saveDocument(
        sourcePath: tempPath,
        suggestedName: '${character.name}.$format',
        mimeType: mimeType,
      );

      if (saved && mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Card exported for "${character.name}".')),
        );
      }
    } on Object catch (error) {
      _showError(error, 'Could not export character card.');
    } finally {
      if (tempPath != null) {
        try {
          final tempFile = File(tempPath);
          if (tempFile.existsSync()) {
            tempFile.deleteSync();
          }
        } on Object {
          // The export result is authoritative; temporary cleanup is best effort.
        }
      }
    }
  }

  // --- Persona Handlers ---
  Future<void> _createPersona() async {
    final result = await _showEntityDialog(
      title: 'New Persona',
      nameLabel: 'Persona Name',
      contentLabel: 'Persona Content',
    );
    if (result == null) {
      return;
    }
    try {
      await widget.core.createPersona(name: result.$1, content: result.$2);
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not create persona.');
    }
  }

  Future<void> _editPersona(PersonaView persona) async {
    final result = await _showEntityDialog(
      title: 'Edit Persona',
      initialName: persona.name,
      initialContent: persona.content,
      nameLabel: 'Persona Name',
      contentLabel: 'Persona Content',
    );
    if (result == null) {
      return;
    }
    try {
      await widget.core.updatePersona(
        id: persona.id,
        name: result.$1,
        content: result.$2,
      );
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not update persona.');
    }
  }

  Future<void> _duplicatePersona(PersonaView persona) async {
    try {
      await widget.core.duplicatePersona(id: persona.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not duplicate persona.');
    }
  }

  Future<void> _deletePersona(PersonaView persona) async {
    final confirmed = await _confirmDelete(
      'Delete Persona?',
      '“${persona.name}” will be removed. Conversations bound to it will fall back to having no persona.',
    );
    if (confirmed != true) {
      return;
    }
    try {
      await widget.core.deletePersona(id: persona.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not delete persona.');
    }
  }

  // --- Preset Handlers ---
  Future<void> _createPreset() async {
    final name = await _showSingleInputDialog(
      title: 'New Prompt Preset',
      label: 'Preset Name',
    );
    if (name == null || name.trim().isEmpty) {
      return;
    }
    try {
      final preset = await widget.core.createPromptPreset(
        input: PromptPresetInput(
          name: name.trim(),
          systemPrompt: 'You are a helpful assistant.',
          scenario: '',
          exampleDialogue: [],
        ),
      );
      await _loadAll();
      if (!mounted) {
        return;
      }
      await Navigator.of(context).push<void>(
        MaterialPageRoute(
          builder: (context) =>
              PromptPresetEditorPage(core: widget.core, presetId: preset.id),
        ),
      );
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not create prompt preset.');
    }
  }

  Future<void> _duplicatePreset(PromptPresetSummaryView preset) async {
    try {
      await widget.core.duplicatePromptPreset(id: preset.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not duplicate prompt preset.');
    }
  }

  Future<void> _deletePreset(PromptPresetSummaryView preset) async {
    final confirmed = await _confirmDelete(
      'Delete Prompt Preset?',
      '“${preset.name}” will be removed. Any conversations using this preset will atomically rebind to the Default preset.',
    );
    if (confirmed != true) {
      return;
    }
    try {
      await widget.core.deletePromptPreset(id: preset.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, 'Could not delete prompt preset.');
    }
  }

  // --- Dialog Helpers ---
  Future<(String, String)?> _showEntityDialog({
    required String title,
    String initialName = '',
    String initialContent = '',
    required String nameLabel,
    required String contentLabel,
  }) async {
    final nameCtrl = TextEditingController(text: initialName);
    final contentCtrl = TextEditingController(text: initialContent);
    final result = await showDialog<(String, String)>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(title),
        content: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextField(
                controller: nameCtrl,
                autofocus: true,
                decoration: InputDecoration(
                  labelText: nameLabel,
                  border: const OutlineInputBorder(),
                ),
              ),
              const SizedBox(height: 12),
              TextField(
                controller: contentCtrl,
                minLines: 3,
                maxLines: 8,
                decoration: InputDecoration(
                  labelText: contentLabel,
                  border: const OutlineInputBorder(),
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
              if (name.isEmpty) {
                return;
              }
              Navigator.pop(context, (name, contentCtrl.text));
            },
            child: const Text('Save'),
          ),
        ],
      ),
    );
    nameCtrl.dispose();
    contentCtrl.dispose();
    return result;
  }

  Future<String?> _showSingleInputDialog({
    required String title,
    required String label,
  }) async {
    final ctrl = TextEditingController();
    final result = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(title),
        content: TextField(
          controller: ctrl,
          autofocus: true,
          decoration: InputDecoration(
            labelText: label,
            border: const OutlineInputBorder(),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () {
              final text = ctrl.text.trim();
              if (text.isEmpty) {
                return;
              }
              Navigator.pop(context, text);
            },
            child: const Text('Create'),
          ),
        ],
      ),
    );
    ctrl.dispose();
    return result;
  }

  Future<bool?> _confirmDelete(String title, String message) {
    return showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(title),
        content: Text(message),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('Delete'),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final isCharactersTab = widget.initialTab == 0;
    final isSecondaryPage = Navigator.of(context).canPop();

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title:
            widget.title ??
            switch (widget.initialTab) {
              0 => 'Characters',
              1 => 'Personas',
              _ => 'Prompt Presets',
            },
        automaticallyImplyLeading: isSecondaryPage,
        actions: [
          if (isCharactersTab)
            PopupMenuButton<String>(
              key: const ValueKey('rp_library_overflow_menu'),
              icon: const Icon(Icons.more_vert),
              onSelected: (value) {
                if (value == 'import_card') {
                  _importCharacterCard();
                }
              },
              itemBuilder: (context) => const [
                PopupMenuItem(
                  value: 'import_card',
                  child: Text('Import character card'),
                ),
              ],
            ),
          if (isSecondaryPage)
            KeIconButton(
              icon: Icons.add,
              tooltip: switch (widget.initialTab) {
                0 => 'Add Character',
                1 => 'Add Persona',
                _ => 'Add Preset',
              },
              onPressed: switch (widget.initialTab) {
                0 => _createCharacter,
                1 => _createPersona,
                _ => _createPreset,
              },
            ),
          if (isSecondaryPage) const SizedBox(width: 8),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : switch (widget.initialTab) {
              0 => _buildCharactersList(tokens),
              1 => _buildPersonasList(tokens),
              _ => _buildPresetsList(tokens),
            },
      floatingActionButton: isSecondaryPage
          ? null
          : Padding(
              padding: EdgeInsets.only(bottom: tokens.sizes.tabHeight + 12),
              child: FloatingActionButton(
                onPressed: _createCharacter,
                tooltip: 'Add Character',
                child: const Icon(Icons.add),
              ),
            ),
    );
  }

  Widget _buildCharactersList(KeTokens tokens) {
    if (_characters.isEmpty) {
      return const Center(
        child: Text(
          'No characters in library.\nTap + to create one.',
          textAlign: TextAlign.center,
        ),
      );
    }
    final topPadding =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 12;
    final bottomPadding =
        (Navigator.of(context).canPop()
            ? MediaQuery.viewPaddingOf(context).bottom
            : tokens.sizes.tabHeight) +
        36;
    return ListView.separated(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.md,
        topPadding,
        tokens.spacing.md,
        bottomPadding,
      ),
      itemCount: _characters.length,
      separatorBuilder: (context, index) => SizedBox(height: tokens.spacing.sm),
      itemBuilder: (context, index) {
        final character = _characters[index];
        return KeCard(
          padding: EdgeInsets.all(tokens.spacing.sm),
          onTap: () {
            Navigator.of(context).push(
              MaterialPageRoute<void>(
                builder: (_) => CharacterHomePage(
                  character: character,
                  core: widget.core,
                  credentialStore: widget.credentialStore,
                  documentBridge: widget.documentBridge,
                  onCharacterChanged: _loadAll,
                ),
              ),
            );
          },
          child: Row(
            children: [
              CharacterAvatar(
                core: widget.core,
                assetId: character.cardImageAssetId,
                name: character.name,
                size: 44,
              ),
              SizedBox(width: tokens.spacing.md),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      character.name,
                      style: tokens.typography.headline.copyWith(
                        color: tokens.colors.textPrimary,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      character.definition.isEmpty
                          ? 'No definition'
                          : character.definition,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: tokens.typography.subheadline.copyWith(
                        color: tokens.colors.textSecondary,
                      ),
                    ),
                  ],
                ),
              ),
              PopupMenuButton<String>(
                key: ValueKey('character_popup_${character.id}'),
                icon: Icon(Icons.more_vert, color: tokens.colors.textTertiary),
                onSelected: (value) {
                  switch (value) {
                    case 'edit':
                      _editCharacter(character);
                    case 'duplicate':
                      _duplicateCharacter(character);
                    case 'export':
                      _exportCharacterCard(character);
                    case 'delete':
                      _deleteCharacter(character);
                  }
                },
                itemBuilder: (context) => const [
                  PopupMenuItem(value: 'edit', child: Text('Edit')),
                  PopupMenuItem(value: 'duplicate', child: Text('Duplicate')),
                  PopupMenuItem(value: 'export', child: Text('Export card')),
                  PopupMenuItem(value: 'delete', child: Text('Delete')),
                ],
              ),
            ],
          ),
        );
      },
    );
  }

  Widget _buildPersonasList(KeTokens tokens) {
    if (_personas.isEmpty) {
      return Padding(
        padding: EdgeInsets.only(
          top: MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight,
        ),
        child: const KeEmptyState(
          icon: Icons.person_outline,
          title: 'No personas in library',
          message: 'Create a persona to define who you are in roleplay chats.',
        ),
      );
    }
    final topPadding =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 12;
    final bottomPadding =
        (Navigator.of(context).canPop()
            ? MediaQuery.viewPaddingOf(context).bottom
            : tokens.sizes.tabHeight) +
        36;
    return ListView(
      padding: EdgeInsets.fromLTRB(0, topPadding, 0, bottomPadding),
      children: [
        KeListGroup(
          header: 'Personas',
          children: [
            for (final persona in _personas)
              KeListRow(
                leading: Container(
                  width: 36,
                  height: 36,
                  decoration: BoxDecoration(
                    color: tokens.colors.surfaceElevated,
                    borderRadius: BorderRadius.circular(tokens.radii.control),
                  ),
                  child: Icon(
                    Icons.person_outline,
                    color: tokens.colors.textSecondary,
                    size: 20,
                  ),
                ),
                title: persona.name,
                titleMaxLines: 1,
                subtitle: persona.content.isEmpty
                    ? 'No content'
                    : persona.content,
                subtitleMaxLines: 2,
                onTap: () => _editPersona(persona),
                trailing: PopupMenuButton<String>(
                  icon: Icon(
                    Icons.more_vert,
                    color: tokens.colors.textTertiary,
                  ),
                  onSelected: (value) {
                    switch (value) {
                      case 'edit':
                        _editPersona(persona);
                      case 'duplicate':
                        _duplicatePersona(persona);
                      case 'delete':
                        _deletePersona(persona);
                    }
                  },
                  itemBuilder: (context) => const [
                    PopupMenuItem(value: 'edit', child: Text('Edit')),
                    PopupMenuItem(value: 'duplicate', child: Text('Duplicate')),
                    PopupMenuItem(value: 'delete', child: Text('Delete')),
                  ],
                ),
              ),
          ],
        ),
      ],
    );
  }

  Widget _buildPresetsList(KeTokens tokens) {
    if (_presets.isEmpty) {
      return Padding(
        padding: EdgeInsets.only(
          top: MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight,
        ),
        child: const KeEmptyState(
          icon: Icons.tune_outlined,
          title: 'No prompt presets in library',
          message: 'Create a preset to control prompt assembly.',
        ),
      );
    }
    final topPadding =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 12;
    final bottomPadding =
        (Navigator.of(context).canPop()
            ? MediaQuery.viewPaddingOf(context).bottom
            : tokens.sizes.tabHeight) +
        36;
    return ListView(
      padding: EdgeInsets.fromLTRB(0, topPadding, 0, bottomPadding),
      children: [
        KeListGroup(
          header: 'Prompt Presets',
          children: [
            for (final preset in _presets)
              KeListRow(
                leading: Container(
                  width: 36,
                  height: 36,
                  decoration: BoxDecoration(
                    color: tokens.colors.surfaceElevated,
                    borderRadius: BorderRadius.circular(tokens.radii.control),
                  ),
                  child: Icon(
                    Icons.tune_outlined,
                    color: tokens.colors.textSecondary,
                    size: 20,
                  ),
                ),
                titleWidget: Row(
                  children: [
                    Expanded(
                      child: Text(
                        preset.name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: tokens.typography.bodyMedium.copyWith(
                          color: tokens.colors.textPrimary,
                        ),
                      ),
                    ),
                    if (preset.isDefault)
                      Text(
                        'Default',
                        style: tokens.typography.caption.copyWith(
                          color: tokens.colors.accent,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                  ],
                ),
                onTap: () async {
                  await Navigator.of(context).push<void>(
                    MaterialPageRoute(
                      builder: (context) => PromptPresetEditorPage(
                        core: widget.core,
                        presetId: preset.id,
                      ),
                    ),
                  );
                  _loadAll();
                },
                trailing: PopupMenuButton<String>(
                  icon: Icon(
                    Icons.more_vert,
                    color: tokens.colors.textTertiary,
                  ),
                  onSelected: (value) async {
                    switch (value) {
                      case 'edit':
                        await Navigator.of(context).push<void>(
                          MaterialPageRoute(
                            builder: (context) => PromptPresetEditorPage(
                              core: widget.core,
                              presetId: preset.id,
                            ),
                          ),
                        );
                        _loadAll();
                      case 'duplicate':
                        _duplicatePreset(preset);
                      case 'delete':
                        _deletePreset(preset);
                    }
                  },
                  itemBuilder: (context) => [
                    const PopupMenuItem(value: 'edit', child: Text('Edit')),
                    const PopupMenuItem(
                      value: 'duplicate',
                      child: Text('Duplicate'),
                    ),
                    if (!preset.isDefault)
                      const PopupMenuItem(
                        value: 'delete',
                        child: Text('Delete'),
                      ),
                  ],
                ),
              ),
          ],
        ),
      ],
    );
  }
}
