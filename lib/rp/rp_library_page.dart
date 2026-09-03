import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/rp/album/album_shelf_page.dart';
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
    super.key,
  }) : documentBridge = documentBridge ?? DocumentPlatformBridge.instance;

  final KeveraCore core;
  final ProviderCredentialStore? credentialStore;
  final DocumentPlatformBridge documentBridge;

  @override
  State<RpLibraryPage> createState() => _RpLibraryPageState();
}

class _RpLibraryPageState extends State<RpLibraryPage>
    with SingleTickerProviderStateMixin {
  late final TabController _tabController;
  late final AlbumRepository _albumRepository;

  List<CharacterView> _characters = [];
  List<PersonaView> _personas = [];
  List<PromptPresetSummaryView> _presets = [];

  bool _loading = true;

  @override
  void initState() {
    super.initState();
    _albumRepository = CoreAlbumRepository(widget.core);
    _tabController = TabController(length: 4, vsync: this);
    _tabController.addListener(() {
      setState(() {});
    });
    _loadAll();
  }

  @override
  void dispose() {
    _tabController.dispose();
    super.dispose();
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
      if (path == null || !mounted) {
        return;
      }
      try {
        final file = File(path);
        // Synchronous read: flutter_test runs in a fake async zone where the
        // microtask from an async read would not be flushed by pumpAndSettle,
        // and the 10 MiB import cap keeps the read cheap on the UI isolate.
        final bytes = file.readAsBytesSync();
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

    try {
      final tempDir = Directory.systemTemp;
      final tempPath =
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

      try {
        final tempFile = File(tempPath);
        if (tempFile.existsSync()) {
          tempFile.deleteSync();
        }
      } catch (_) {}

      if (saved && mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Card exported for "${character.name}".')),
        );
      }
    } on Object catch (error) {
      _showError(error, 'Could not export character card.');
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

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: 'RP Library',
        automaticallyImplyLeading: false,
        actions: [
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
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : Column(
              children: [
                Padding(
                  padding: EdgeInsets.fromLTRB(
                    tokens.spacing.md,
                    MediaQuery.viewPaddingOf(context).top +
                        tokens.sizes.navHeight +
                        8,
                    tokens.spacing.md,
                    tokens.spacing.xs,
                  ),
                  child: KeSegmentedControl<int>(
                    segments: const [
                      KeSegment(
                        value: 0,
                        label: 'Characters',
                        icon: Icons.face_outlined,
                      ),
                      KeSegment(
                        value: 1,
                        label: 'Personas',
                        icon: Icons.person_outline,
                      ),
                      KeSegment(
                        value: 2,
                        label: 'Presets',
                        icon: Icons.tune_outlined,
                      ),
                      KeSegment(
                        value: 3,
                        label: 'Album',
                        icon: Icons.photo_library_outlined,
                      ),
                    ],
                    selected: _tabController.index,
                    onChanged: (index) {
                      _tabController.animateTo(index);
                      setState(() {});
                    },
                  ),
                ),
                Expanded(
                  child: TabBarView(
                    controller: _tabController,
                    children: [
                      _buildCharactersList(tokens),
                      _buildPersonasList(tokens),
                      _buildPresetsList(tokens),
                      AlbumShelfPage(
                        repository: _albumRepository,
                        onNavigateToMessage: _navigateToMessage,
                        documentBridge: widget.documentBridge,
                      ),
                    ],
                  ),
                ),
              ],
            ),
      floatingActionButton: _tabController.index == 3
          ? null
          : Padding(
              padding: EdgeInsets.only(bottom: tokens.sizes.tabHeight + 12),
              child: FloatingActionButton(
                onPressed: switch (_tabController.index) {
                  0 => _createCharacter,
                  1 => _createPersona,
                  _ => _createPreset,
                },
                tooltip: switch (_tabController.index) {
                  0 => 'Add Character',
                  1 => 'Add Persona',
                  _ => 'Add Preset',
                },
                child: const Icon(Icons.add),
              ),
            ),
    );
  }

  void _navigateToMessage(String conversationId, String messageId) {
    if (widget.credentialStore != null) {
      Navigator.of(context).push(
        MaterialPageRoute<void>(
          builder: (_) => ChatPage(
            core: widget.core,
            credentialStore: widget.credentialStore!,
            initialConversationId: conversationId,
            initialMessageId: messageId,
          ),
        ),
      );
    }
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
    return ListView.separated(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.md,
        tokens.spacing.sm,
        tokens.spacing.md,
        tokens.sizes.tabHeight + 36,
      ),
      itemCount: _characters.length,
      separatorBuilder: (context, index) => SizedBox(height: tokens.spacing.sm),
      itemBuilder: (context, index) {
        final character = _characters[index];
        return KeCard(
          padding: EdgeInsets.all(tokens.spacing.sm),
          onTap: () => _editCharacter(character),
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
      return const Center(
        child: Text(
          'No personas in library.\nTap + to create one.',
          textAlign: TextAlign.center,
        ),
      );
    }
    return ListView.separated(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.md,
        tokens.spacing.sm,
        tokens.spacing.md,
        tokens.sizes.tabHeight + 36,
      ),
      itemCount: _personas.length,
      separatorBuilder: (context, index) => SizedBox(height: tokens.spacing.sm),
      itemBuilder: (context, index) {
        final persona = _personas[index];
        return KeCard(
          padding: EdgeInsets.all(tokens.spacing.sm),
          onTap: () => _editPersona(persona),
          child: Row(
            children: [
              Container(
                width: 44,
                height: 44,
                decoration: BoxDecoration(
                  color: tokens.colors.accent.withValues(alpha: 0.12),
                  shape: BoxShape.circle,
                ),
                child: Icon(
                  Icons.person_outline,
                  color: tokens.colors.accent,
                  size: 24,
                ),
              ),
              SizedBox(width: tokens.spacing.md),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      persona.name,
                      style: tokens.typography.headline.copyWith(
                        color: tokens.colors.textPrimary,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      persona.content.isEmpty ? 'No content' : persona.content,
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
                icon: Icon(Icons.more_vert, color: tokens.colors.textTertiary),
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
            ],
          ),
        );
      },
    );
  }

  Widget _buildPresetsList(KeTokens tokens) {
    if (_presets.isEmpty) {
      return const Center(child: Text('No prompt presets in library.'));
    }
    return ListView.separated(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.md,
        tokens.spacing.sm,
        tokens.spacing.md,
        tokens.sizes.tabHeight + 36,
      ),
      itemCount: _presets.length,
      separatorBuilder: (context, index) => SizedBox(height: tokens.spacing.sm),
      itemBuilder: (context, index) {
        final preset = _presets[index];
        return KeCard(
          padding: EdgeInsets.all(tokens.spacing.sm),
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
          child: Row(
            children: [
              Container(
                width: 44,
                height: 44,
                decoration: BoxDecoration(
                  color: tokens.colors.accent.withValues(alpha: 0.12),
                  shape: BoxShape.circle,
                ),
                child: Icon(
                  Icons.tune_outlined,
                  color: tokens.colors.accent,
                  size: 24,
                ),
              ),
              SizedBox(width: tokens.spacing.md),
              Expanded(
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        preset.name,
                        style: tokens.typography.headline.copyWith(
                          color: tokens.colors.textPrimary,
                        ),
                      ),
                    ),
                    if (preset.isDefault)
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 8,
                          vertical: 2,
                        ),
                        decoration: BoxDecoration(
                          color: tokens.colors.accent.withValues(alpha: 0.15),
                          borderRadius: BorderRadius.circular(
                            tokens.radii.full,
                          ),
                        ),
                        child: Text(
                          'Default',
                          style: TextStyle(
                            fontSize: 12,
                            fontWeight: FontWeight.w600,
                            color: tokens.colors.accent,
                          ),
                        ),
                      ),
                  ],
                ),
              ),
              PopupMenuButton<String>(
                icon: Icon(Icons.more_vert, color: tokens.colors.textTertiary),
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
                    const PopupMenuItem(value: 'delete', child: Text('Delete')),
                ],
              ),
            ],
          ),
        );
      },
    );
  }
}
