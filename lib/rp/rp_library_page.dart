import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/character_card_editor_page.dart';
import 'package:kevera_next/rp/character_home_page.dart';
import 'package:kevera_next/rp/interop_actions.dart';
import 'package:kevera_next/rp/prompt_settings_page.dart';
import 'package:kevera_next/rp/rp_entity_editor_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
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

class _CharacterCardTooLargeException implements Exception {
  const _CharacterCardTooLargeException();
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
        _showError(error, context.l10n.loadRpLibraryFailed);
      }
    }
  }

  void _showError(Object error, String fallback) {
    if (!mounted) {
      return;
    }
    showKeNotice(
      context,
      error is CoreError
          ? coreErrorMessage(context.l10n, error)
          : error is _CharacterCardTooLargeException
          ? context.l10n.characterCardTooLarge
          : fallback,
    );
  }

  // --- Character Handlers ---
  Future<void> _createCharacter() async {
    await RpEntityEditorPage.show(
      context: context,
      title: context.l10n.newCharacter,
      nameLabel: context.l10n.characterName,
      contentLabel: context.l10n.characterDefinition,
      onSave: (name, content) async {
        await widget.core.createCharacter(name: name, definition: content);
        _loadAll();
      },
    );
  }

  Future<void> _editCharacter(CharacterView character) async {
    await CharacterCardEditorPage.show(context, widget.core, character.id);
    await _loadAll();
  }

  Future<void> _duplicateCharacter(CharacterView character) async {
    final l10n = context.l10n;
    try {
      await widget.core.duplicateCharacter(id: character.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, l10n.duplicateCharacterFailed);
    }
  }

  Future<void> _deleteCharacter(CharacterView character) async {
    final l10n = context.l10n;
    final confirmed = await _confirmDelete(
      l10n.deleteCharacterQuestion,
      l10n.deleteCharacterMessage(character.name),
    );
    if (confirmed != true) {
      return;
    }
    try {
      await widget.core.deleteCharacter(id: character.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, l10n.deleteCharacterFailed);
    }
  }

  Future<void> _importCharacterCard() async {
    final l10n = context.l10n;
    const maxCardBytes = 10 * 1024 * 1024;
    try {
      final path = await widget.documentBridge.openDocument(
        maxBytes: maxCardBytes,
        mimeTypes: ['application/json', 'image/png'],
      );
      if (path == null) {
        return;
      }
      try {
        if (!mounted) return;
        final file = File(path);
        // Match the Core payload cap before allocating bytes across the bridge.
        final input = await file.open();
        final Uint8List bytes;
        try {
          if (await input.length() > maxCardBytes) {
            throw const _CharacterCardTooLargeException();
          }
          bytes = await input.read(maxCardBytes + 1);
          if (bytes.length > maxCardBytes) {
            throw const _CharacterCardTooLargeException();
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
        final preview = await widget.core.previewCharacterCardImport(
          bytes: bytes,
        );
        if (!mounted) return;
        if (await showInteropImportPreview(context, preview) == null) return;
        final character = await widget.core.importCharacterCard(bytes: bytes);
        _loadAll();
        if (mounted) {
          final lostCardImage = isPng && character.cardImageAssetId == null;
          showKeNotice(
            context,
            lostCardImage
                ? l10n.characterImportedWithoutImage(character.name)
                : l10n.characterImported(character.name),
          );
        }
      } finally {
        await widget.documentBridge.deleteImportedDocument(path);
      }
    } on Object catch (error) {
      _showError(error, l10n.importCharacterCardFailed);
    }
  }

  Future<void> _exportCharacterCard(CharacterView character) async {
    final l10n = context.l10n;
    final format = await showDialog<String>(
      context: context,
      builder: (context) => KeDialog(
        title: Text(context.l10n.exportCharacterCard),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            KeListRow(
              onTap: () => Navigator.of(context).pop('json'),
              leading: const Icon(Icons.data_object_outlined),
              title: context.l10n.jsonFileFormat,
              showChevron: false,
            ),
            KeListRow(
              onTap: () => Navigator.of(context).pop('png'),
              leading: const Icon(Icons.image_outlined),
              title: context.l10n.pngCharacterCardFormat,
              showChevron: false,
            ),
          ],
        ),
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
        showKeNotice(context, l10n.characterCardExported(character.name));
      }
    } on Object catch (error) {
      _showError(error, l10n.exportCharacterCardFailed);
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
    await RpEntityEditorPage.show(
      context: context,
      title: context.l10n.newPersona,
      nameLabel: context.l10n.personaName,
      contentLabel: context.l10n.personaContent,
      onSave: (name, content) async {
        await widget.core.createPersona(name: name, content: content);
        _loadAll();
      },
    );
  }

  Future<void> _editPersona(PersonaView persona) async {
    await RpEntityEditorPage.show(
      context: context,
      title: context.l10n.editPersona,
      initialName: persona.name,
      initialContent: persona.content,
      nameLabel: context.l10n.personaName,
      contentLabel: context.l10n.personaContent,
      onSave: (name, content) async {
        await widget.core.updatePersona(
          id: persona.id,
          name: name,
          content: content,
        );
        _loadAll();
      },
    );
  }

  Future<void> _duplicatePersona(PersonaView persona) async {
    final l10n = context.l10n;
    try {
      await widget.core.duplicatePersona(id: persona.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, l10n.duplicatePersonaFailed);
    }
  }

  Future<void> _deletePersona(PersonaView persona) async {
    final l10n = context.l10n;
    final confirmed = await _confirmDelete(
      l10n.deletePersonaQuestion,
      l10n.deletePersonaMessage(persona.name),
    );
    if (confirmed != true) {
      return;
    }
    try {
      await widget.core.deletePersona(id: persona.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, l10n.deletePersonaFailed);
    }
  }

  // --- Preset Handlers ---
  Future<void> _importPreset() async {
    try {
      if (await importPromptPresetDocument(
        context,
        widget.core,
        widget.documentBridge,
      )) {
        await _loadAll();
      }
    } on Object catch (error) {
      if (mounted) _showError(error, context.l10n.interopImportFailed);
    }
  }

  Future<void> _exportPreset(PromptPresetSummaryView preset) async {
    try {
      await exportPromptPresetDocument(
        context,
        widget.core,
        widget.documentBridge,
        preset.id,
        preset.name,
      );
    } on Object catch (error) {
      if (mounted) _showError(error, context.l10n.interopExportFailed);
    }
  }

  Future<void> _createPreset() async {
    final l10n = context.l10n;
    final name = await _showSingleInputDialog(
      title: context.l10n.newPromptPreset,
      label: context.l10n.presetName,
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
      _showError(error, l10n.createPromptPresetFailed);
    }
  }

  Future<void> _duplicatePreset(PromptPresetSummaryView preset) async {
    final l10n = context.l10n;
    try {
      await widget.core.duplicatePromptPreset(id: preset.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, l10n.duplicatePromptPresetFailed);
    }
  }

  Future<void> _deletePreset(PromptPresetSummaryView preset) async {
    final l10n = context.l10n;
    final confirmed = await _confirmDelete(
      l10n.deletePromptPresetQuestion,
      l10n.deletePromptPresetMessage(preset.name),
    );
    if (confirmed != true) {
      return;
    }
    try {
      await widget.core.deletePromptPreset(id: preset.id);
      _loadAll();
    } on Object catch (error) {
      _showError(error, l10n.deletePromptPresetFailed);
    }
  }

  // --- Dialog Helpers ---
  Future<String?> _showSingleInputDialog({
    required String title,
    required String label,
  }) async {
    final ctrl = TextEditingController();
    final result = await showDialog<String>(
      context: context,
      builder: (context) => KeDialog(
        title: Text(title),
        content: KeTextField(controller: ctrl, autofocus: true, label: label),
        actions: [
          KeButton(
            onPressed: () => Navigator.pop(context),
            role: KeButtonRole.plain,
            label: context.l10n.cancel,
          ),
          KeButton(
            onPressed: () {
              final text = ctrl.text.trim();
              if (text.isEmpty) {
                return;
              }
              Navigator.pop(context, text);
            },
            role: KeButtonRole.primary,
            label: context.l10n.create,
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
      builder: (context) => KeDialog(
        title: Text(title),
        content: Text(message),
        actions: [
          KeButton(
            onPressed: () => Navigator.pop(context, false),
            role: KeButtonRole.plain,
            label: context.l10n.cancel,
          ),
          KeButton(
            onPressed: () => Navigator.pop(context, true),
            role: KeButtonRole.primary,
            label: context.l10n.delete,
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

    final title =
        widget.title ??
        switch (widget.initialTab) {
          0 => context.l10n.characters,
          1 => context.l10n.personas,
          _ => context.l10n.promptPresets,
        };
    final addButton = KeIconButton(
      icon: Icons.add,
      tooltip: switch (widget.initialTab) {
        0 => context.l10n.addCharacter,
        1 => context.l10n.addPersona,
        _ => context.l10n.addPreset,
      },
      onPressed: switch (widget.initialTab) {
        0 => _createCharacter,
        1 => _createPersona,
        _ => _createPreset,
      },
    );
    final overflowMenu = isCharactersTab || widget.initialTab == 2
        ? KeMenuButton<String>(
            key: const ValueKey('rp_library_overflow_menu'),
            icon: const Icon(Icons.more_vert),
            onSelected: (value) {
              if (value == 'import_card') {
                _importCharacterCard();
              } else if (value == 'import_preset') {
                _importPreset();
              }
            },
            itemBuilder: (context) => [
              KeMenuItem(
                value: isCharactersTab ? 'import_card' : 'import_preset',
                child: Text(
                  isCharactersTab
                      ? context.l10n.importCharacterCard
                      : context.l10n.interopImportPreset,
                ),
              ),
            ],
          )
        : null;
    final bottomPadding =
        (isSecondaryPage
            ? MediaQuery.viewPaddingOf(context).bottom
            : tokens.sizes.tabHeight) +
        36;

    return Scaffold(
      extendBodyBehindAppBar: isSecondaryPage,
      appBar: isSecondaryPage
          ? KeAppBar(
              title: title,
              actions: [addButton, ?overflowMenu, const SizedBox(width: 8)],
            )
          : null,
      body: CustomScrollView(
        slivers: [
          if (isSecondaryPage)
            SliverToBoxAdapter(
              child: SizedBox(
                height:
                    MediaQuery.viewPaddingOf(context).top +
                    tokens.sizes.navHeight +
                    12,
              ),
            )
          else
            KeLargeTitleHeader(
              title: title,
              actions: [
                KeLargeTitleAction.custom(child: addButton),
                if (overflowMenu != null)
                  KeLargeTitleAction.custom(child: overflowMenu),
              ],
            ),
          if (_loading)
            const SliverFillRemaining(
              hasScrollBody: false,
              child: Center(child: KeActivityIndicator()),
            )
          else
            SliverPadding(
              padding: EdgeInsets.only(bottom: bottomPadding),
              sliver: switch (widget.initialTab) {
                0 => _buildCharactersList(tokens, isSecondaryPage),
                1 => _buildPersonasList(tokens),
                _ => _buildPresetsList(tokens),
              },
            ),
        ],
      ),
    );
  }

  Widget _buildCharactersList(KeTokens tokens, bool isSecondaryPage) {
    if (_characters.isEmpty) {
      return SliverFillRemaining(
        hasScrollBody: false,
        child: Center(
          child: Text(
            context.l10n.noCharactersInLibrary,
            textAlign: TextAlign.center,
          ),
        ),
      );
    }
    return SliverPadding(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.md,
        isSecondaryPage ? 0 : tokens.spacing.sm,
        tokens.spacing.md,
        0,
      ),
      sliver: SliverList.separated(
        itemCount: _characters.length,
        separatorBuilder: (context, index) =>
            SizedBox(height: tokens.spacing.sm),
        itemBuilder: (context, index) {
          final character = _characters[index];
          return KePressable(
            onPressed: () {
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
            child: Padding(
              padding: EdgeInsets.all(tokens.spacing.sm),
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
                    child: Text(
                      character.name,
                      style: tokens.typography.headline.copyWith(
                        color: tokens.colors.textPrimary,
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  KeMenuButton<String>(
                    key: ValueKey('character_popup_${character.id}'),
                    icon: Icon(
                      Icons.more_vert,
                      color: tokens.colors.textTertiary,
                    ),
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
                    itemBuilder: (context) => [
                      KeMenuItem(value: 'edit', child: Text(context.l10n.edit)),
                      KeMenuItem(
                        value: 'duplicate',
                        child: Text(context.l10n.duplicate),
                      ),
                      KeMenuItem(
                        value: 'export',
                        child: Text(context.l10n.exportCard),
                      ),
                      KeMenuItem(
                        value: 'delete',
                        child: Text(context.l10n.delete),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
  }

  Widget _buildPersonasList(KeTokens tokens) {
    if (_personas.isEmpty) {
      return SliverFillRemaining(
        hasScrollBody: false,
        child: KeEmptyState(
          icon: Icons.person_outline,
          title: context.l10n.noPersonasInLibrary,
          message: context.l10n.noPersonasInLibraryHint,
        ),
      );
    }
    return SliverList.list(
      children: [
        KeListGroup(
          header: context.l10n.personas,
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
                    ? context.l10n.noContent
                    : persona.content,
                subtitleMaxLines: 2,
                onTap: () => _editPersona(persona),
                trailing: KeMenuButton<String>(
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
                  itemBuilder: (context) => [
                    KeMenuItem(value: 'edit', child: Text(context.l10n.edit)),
                    KeMenuItem(
                      value: 'duplicate',
                      child: Text(context.l10n.duplicate),
                    ),
                    KeMenuItem(
                      value: 'delete',
                      child: Text(context.l10n.delete),
                    ),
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
      return SliverFillRemaining(
        hasScrollBody: false,
        child: KeEmptyState(
          icon: Icons.tune_outlined,
          title: context.l10n.noPromptPresetsInLibrary,
          message: context.l10n.noPromptPresetsInLibraryHint,
        ),
      );
    }
    return SliverList.list(
      children: [
        KeListGroup(
          header: context.l10n.promptPresets,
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
                        context.l10n.defaultLabel,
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
                trailing: KeMenuButton<String>(
                  key: ValueKey('preset_popup_${preset.id}'),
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
                      case 'export':
                        await _exportPreset(preset);
                      case 'delete':
                        _deletePreset(preset);
                    }
                  },
                  itemBuilder: (context) => [
                    KeMenuItem(value: 'edit', child: Text(context.l10n.edit)),
                    KeMenuItem(
                      value: 'duplicate',
                      child: Text(context.l10n.duplicate),
                    ),
                    KeMenuItem(
                      value: 'export',
                      child: Text(context.l10n.interopExportPreset),
                    ),
                    if (!preset.isDefault)
                      KeMenuItem(
                        value: 'delete',
                        child: Text(context.l10n.delete),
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
