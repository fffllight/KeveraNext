import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/interop_actions.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/interop.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class PromptSettingsPage extends StatefulWidget {
  const PromptSettingsPage({
    required this.core,
    required this.conversationId,
    required this.currentUserInput,
    super.key,
  });

  final KeveraCore core;
  final String conversationId;
  final String currentUserInput;

  @override
  State<PromptSettingsPage> createState() => _PromptSettingsPageState();
}

class _PromptSettingsPageState extends State<PromptSettingsPage> {
  String? _presetId;
  bool _loading = true;
  String? _errorMessage;

  @override
  void initState() {
    super.initState();
    _loadPresetId();
  }

  Future<void> _loadPresetId() async {
    try {
      final conversations = await widget.core.listConversations();
      final current = conversations
          .where((conv) => conv.id == widget.conversationId)
          .firstOrNull;
      if (!mounted) {
        return;
      }
      if (current == null) {
        setState(() {
          _errorMessage = context.l10n.conversationNoLongerExists;
          _loading = false;
        });
        return;
      }
      setState(() {
        _presetId = current.promptPresetId;
        _loading = false;
      });
    } on Object catch (error) {
      if (mounted) {
        setState(() {
          _errorMessage = error is CoreError
              ? coreErrorMessage(context.l10n, error)
              : context.l10n.loadConversationFailed;
          _loading = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    if (_loading) {
      return const Scaffold(body: Center(child: KeActivityIndicator()));
    }
    if (_errorMessage != null || _presetId == null) {
      return Scaffold(
        extendBodyBehindAppBar: true,
        appBar: KeAppBar(title: context.l10n.promptSettings),
        body: Center(
          child: Text(
            _errorMessage ?? context.l10n.conversationNoLongerExists,
            style: TextStyle(color: Theme.of(context).colorScheme.error),
          ),
        ),
      );
    }
    return PromptPresetEditorPage(
      core: widget.core,
      presetId: _presetId!,
      conversationId: widget.conversationId,
      currentUserInput: widget.currentUserInput,
    );
  }
}

class PromptPresetEditorPage extends StatefulWidget {
  const PromptPresetEditorPage({
    required this.core,
    required this.presetId,
    this.conversationId,
    this.currentUserInput,
    super.key,
  });

  final KeveraCore core;
  final String presetId;
  final String? conversationId;
  final String? currentUserInput;

  @override
  State<PromptPresetEditorPage> createState() => _PromptPresetEditorPageState();
}

class _PromptPresetEditorPageState extends State<PromptPresetEditorPage> {
  final _name = TextEditingController();
  final _systemPrompt = TextEditingController();
  final _scenario = TextEditingController();

  List<_ExampleDialogueDraft> _examples = [];
  List<CustomPromptModuleView> _customModules = const [];
  List<PromptLayoutEntryView> _layout = const [];
  bool _isDefault = false;
  bool _samplingEnabled = false;
  bool _loading = true;
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _name.dispose();
    _systemPrompt.dispose();
    _scenario.dispose();
    for (final example in _examples) {
      example.dispose();
    }
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final preset = await widget.core.getPromptPreset(id: widget.presetId);
      if (!mounted) {
        return;
      }
      if (preset == null) {
        setState(() => _loading = false);
        _showError(
          context.l10n.presetNotFound,
          context.l10n.loadPromptPresetFailed,
        );
        return;
      }
      _samplingEnabled = await widget.core.presetSamplingEnabled(
        id: widget.presetId,
      );
      if (!mounted) return;
      _replacePreset(preset);
    } on Object catch (error) {
      if (mounted) {
        setState(() => _loading = false);
        _showError(error, context.l10n.loadPromptPresetFailed);
      }
    }
  }

  void _replacePreset(
    PromptPresetView preset, {
    bool preserveFieldDrafts = false,
  }) {
    if (!preserveFieldDrafts) {
      for (final example in _examples) {
        example.dispose();
      }
    }
    setState(() {
      if (!preserveFieldDrafts) {
        _name.text = preset.name;
        _systemPrompt.text = preset.systemPrompt;
        _scenario.text = preset.scenario;
        _examples = preset.exampleDialogue
            .map(
              (turn) =>
                  _ExampleDialogueDraft(role: turn.role, content: turn.content),
            )
            .toList();
      }
      _customModules = preset.customModules;
      _layout = preset.layout;
      _isDefault = preset.isDefault;
      _loading = false;
    });
  }

  Future<bool> _saveFields({bool notify = true}) async {
    if (_saving) {
      return false;
    }
    setState(() => _saving = true);
    try {
      final preset = await widget.core.updatePromptPreset(
        id: widget.presetId,
        input: PromptPresetInput(
          name: _name.text,
          systemPrompt: _systemPrompt.text,
          scenario: _scenario.text,
          exampleDialogue: [
            for (final example in _examples)
              ExampleDialogueTurnInput(
                role: example.role,
                content: example.content.text,
              ),
          ],
        ),
      );
      if (!mounted) {
        return true;
      }
      _replacePreset(preset);
      setState(() => _saving = false);
      if (notify) {
        showKeNotice(context, context.l10n.promptPresetSaved);
      }
      return true;
    } on Object catch (error) {
      if (mounted) {
        setState(() => _saving = false);
        _showError(error, context.l10n.savePromptPresetFailed);
      }
      return false;
    }
  }

  Future<void> _openPreview() async {
    final convId = widget.conversationId;
    if (convId == null) {
      return;
    }
    FocusManager.instance.primaryFocus?.unfocus();
    if (!await _saveFields(notify: false) || !mounted) {
      return;
    }
    await Navigator.of(context).push<void>(
      MaterialPageRoute(
        builder: (context) => PromptPreviewPage(
          core: widget.core,
          conversationId: convId,
          currentUserInput: widget.currentUserInput ?? '',
        ),
      ),
    );
  }

  Future<void> _reorderLayout(int oldIndex, int newIndex) async {
    final l10n = context.l10n;
    final previous = _layout;
    final reordered = [..._layout];
    final moved = reordered.removeAt(oldIndex);
    reordered.insert(newIndex, moved);
    setState(() => _layout = reordered);
    try {
      final preset = await widget.core.reorderPromptPresetLayout(
        presetId: widget.presetId,
        orderedEntries: reordered,
      );
      if (mounted) {
        _replacePreset(preset, preserveFieldDrafts: true);
      }
    } on Object catch (error) {
      if (mounted) {
        setState(() => _layout = previous);
      }
      _showError(error, l10n.reorderPromptLayoutFailed);
    }
  }

  Future<void> _toggleLayoutEntry(
    PromptLayoutEntryView entry,
    bool enabled,
  ) async {
    final l10n = context.l10n;
    try {
      final preset = await widget.core.toggleLayoutEntry(
        presetId: widget.presetId,
        entryKind: entry.entryKind,
        entryId: entry.entryId,
        enabled: enabled,
      );
      if (mounted) {
        _replacePreset(preset, preserveFieldDrafts: true);
      }
    } on Object catch (error) {
      _showError(error, l10n.togglePromptEntryFailed);
    }
  }

  Future<void> _addCustomPrompt() async {
    final l10n = context.l10n;
    final edit = await showDialog<_CustomPromptEdit>(
      context: context,
      builder: (context) => const _CustomPromptDialog(),
    );
    if (edit == null) {
      return;
    }
    try {
      final preset = await widget.core.addCustomPromptToPresetV2(
        presetId: widget.presetId,
        name: edit.name,
        content: edit.content,
        role: edit.role,
        placement: edit.placement,
        injectionDepth: edit.injectionDepth,
        triggers: edit.triggers,
      );
      if (mounted) {
        _replacePreset(preset, preserveFieldDrafts: true);
      }
    } on Object catch (error) {
      _showError(error, l10n.addCustomPromptFailed);
    }
  }

  Future<void> _editCustomPrompt(CustomPromptModuleView module) async {
    final l10n = context.l10n;
    final edit = await showDialog<_CustomPromptEdit>(
      context: context,
      builder: (context) => _CustomPromptDialog(module: module),
    );
    if (edit == null) {
      return;
    }
    try {
      final preset = module.interop == null
          ? await widget.core.updateCustomPromptInPresetV2(
              presetId: widget.presetId,
              moduleId: module.id,
              name: edit.name,
              content: edit.content,
              enabled: module.enabled,
              role: edit.role,
              placement: edit.placement,
              injectionDepth: edit.injectionDepth,
              triggers: edit.triggers,
            )
          : await widget.core.updatePromptModuleInterop(
              presetId: widget.presetId,
              moduleId: module.id,
              input: PromptModuleEditInput(
                name: edit.name,
                content: edit.content,
                enabled: module.enabled,
                role: edit.role,
                placement: edit.placement,
                injectionDepth: edit.injectionDepth,
                keywordTriggers: edit.triggers,
                injectionOrder: edit.injectionOrder,
                generationTriggers: edit.generationTriggers,
                forbidOverrides: edit.forbidOverrides,
              ),
            );
      if (mounted) {
        _replacePreset(preset, preserveFieldDrafts: true);
      }
    } on Object catch (error) {
      _showError(error, l10n.updateCustomPromptFailed);
    }
  }

  Future<void> _exportPreset() async {
    if (!await _saveFields(notify: false) || !mounted) return;
    try {
      await exportPromptPresetDocument(
        context,
        widget.core,
        DocumentPlatformBridge.instance,
        widget.presetId,
        _name.text,
      );
    } on Object catch (error) {
      if (mounted) _showError(error, context.l10n.interopExportFailed);
    }
  }

  Future<void> _showCompatibility() async {
    try {
      final warnings = await widget.core.previewPromptPresetExport(
        id: widget.presetId,
      );
      if (mounted) await showInteropWarnings(context, warnings);
    } on Object catch (error) {
      if (mounted) _showError(error, context.l10n.loadPromptPresetFailed);
    }
  }

  Future<void> _attach(CustomPromptModuleView module) async {
    try {
      final preset = await widget.core.attachPromptModule(
        presetId: widget.presetId,
        moduleId: module.id,
      );
      if (mounted) _replacePreset(preset, preserveFieldDrafts: true);
    } on Object catch (error) {
      if (mounted) _showError(error, context.l10n.addCustomPromptFailed);
    }
  }

  Future<void> _toggleSampling(bool enabled) async {
    try {
      await widget.core.setPresetSamplingEnabled(
        id: widget.presetId,
        enabled: enabled,
      );
      if (mounted) setState(() => _samplingEnabled = enabled);
    } on Object catch (error) {
      if (mounted) _showError(error, context.l10n.interopSaveFailed);
    }
  }

  Future<void> _deleteCustomPrompt(CustomPromptModuleView module) async {
    final l10n = context.l10n;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => KeDialog(
        title: Text(context.l10n.deleteCustomPromptQuestion),
        content: Text(context.l10n.removeNamedItem(module.name)),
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
    if (confirmed != true) {
      return;
    }
    try {
      final preset = await widget.core.deleteCustomPromptFromPreset(
        presetId: widget.presetId,
        moduleId: module.id,
      );
      if (mounted) {
        _replacePreset(preset, preserveFieldDrafts: true);
      }
    } on Object catch (error) {
      _showError(error, l10n.deleteCustomPromptFailed);
    }
  }

  Future<void> _editSystemPrompt() async {
    final text = await showDialog<String>(
      context: context,
      builder: (context) => _TextContentDialog(
        title: context.l10n.systemPrompt,
        initialText: _systemPrompt.text,
      ),
    );
    if (text != null && text != _systemPrompt.text) {
      _systemPrompt.text = text;
      await _saveFields(notify: false);
    }
  }

  Future<void> _editScenario() async {
    final text = await showDialog<String>(
      context: context,
      builder: (context) => _TextContentDialog(
        title: context.l10n.scenario,
        initialText: _scenario.text,
      ),
    );
    if (text != null && text != _scenario.text) {
      _scenario.text = text;
      await _saveFields(notify: false);
    }
  }

  Future<void> _editExampleDialogue() async {
    final updatedTurns = await showDialog<List<ExampleDialogueTurnInput>>(
      context: context,
      builder: (context) => _ExampleDialogueEditorDialog(
        initialExamples: [
          for (final ex in _examples)
            ExampleDialogueTurnInput(role: ex.role, content: ex.content.text),
        ],
      ),
    );
    if (updatedTurns != null) {
      for (final ex in _examples) {
        ex.dispose();
      }
      _examples = [
        for (final turn in updatedTurns)
          _ExampleDialogueDraft(role: turn.role, content: turn.content),
      ];
      await _saveFields(notify: false);
    }
  }

  void _showError(Object error, String fallback) {
    if (!mounted) {
      return;
    }
    showKeNotice(
      context,
      error is CoreError ? coreErrorMessage(context.l10n, error) : fallback,
    );
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: _isDefault
            ? context.l10n.editDefaultPreset(_name.text)
            : context.l10n.editPreset(_name.text),
        actions: [
          KeIconButton(
            tooltip: context.l10n.interopExportPreset,
            onPressed: _loading || _saving ? null : _exportPreset,
            icon: Icons.file_upload_outlined,
          ),
          KeIconButton(
            tooltip: context.l10n.interopCompatibilityWarnings,
            onPressed: _loading ? null : _showCompatibility,
            icon: Icons.info_outline,
          ),
          if (widget.conversationId != null)
            KeIconButton(
              tooltip: context.l10n.promptPreview,
              onPressed: _loading || _saving ? null : _openPreview,
              icon: Icons.preview_outlined,
            ),
          KeIconButton(
            tooltip: context.l10n.save,
            onPressed: _loading || _saving ? null : _saveFields,
            icon: Icons.save_outlined,
          ),
        ],
      ),
      body: _loading
          ? const Center(child: KeActivityIndicator())
          : ListView(
              padding: EdgeInsets.fromLTRB(
                tokens.spacing.lg,
                MediaQuery.viewPaddingOf(context).top +
                    tokens.sizes.navHeight +
                    8,
                tokens.spacing.lg,
                MediaQuery.viewPaddingOf(context).bottom + 24,
              ),
              children: [
                _PromptSection(
                  title: context.l10n.presetInfo,
                  child: _PromptTextField(
                    controller: _name,
                    label: context.l10n.presetName,
                    maxLines: 1,
                  ),
                ),
                _PromptSection(
                  title: context.l10n.promptLayoutOrdering,
                  action: KeIconButton(
                    tooltip: context.l10n.addCustomPrompt,
                    onPressed: _addCustomPrompt,
                    icon: Icons.add,
                  ),
                  child: _layout.isEmpty
                      ? Align(
                          alignment: Alignment.centerLeft,
                          child: Text(context.l10n.noLayoutEntries),
                        )
                      : ReorderableListView.builder(
                          proxyDecorator: (child, index, animation) => child,
                          shrinkWrap: true,
                          physics: const NeverScrollableScrollPhysics(),
                          buildDefaultDragHandles: false,
                          itemCount: _layout.length,
                          onReorderItem: _reorderLayout,
                          itemBuilder: (context, index) {
                            final entry = _layout[index];
                            return _buildLayoutCard(entry, index);
                          },
                        ),
                ),
                if (_customModules.any((module) => module.interop != null) ||
                    _samplingEnabled)
                  _PromptSection(
                    title: context.l10n.interopSamplingParameters,
                    child: KeSwitchRow(
                      title: Text(context.l10n.interopApplySampling),
                      subtitle: Text(context.l10n.interopSamplingScope),
                      value: _samplingEnabled,
                      onChanged: _toggleSampling,
                    ),
                  ),
                if (_unassignedModules.isNotEmpty)
                  _PromptSection(
                    title: context.l10n.interopUnassignedPrompts,
                    child: Column(
                      children: [
                        for (final module in _unassignedModules)
                          KeCard(
                            margin: const EdgeInsets.only(bottom: 8),
                            padding: EdgeInsets.zero,
                            child: KeListRow(
                              title: module.name,
                              subtitle: module.content,
                              subtitleMaxLines: 1,
                              onTap: () => _editCustomPrompt(module),
                              trailing: KeIconButton(
                                tooltip: context.l10n.add,
                                onPressed: () => _attach(module),
                                icon: Icons.add,
                              ),
                              showChevron: false,
                            ),
                          ),
                      ],
                    ),
                  ),
                if (widget.conversationId != null) ...[
                  const SizedBox(height: 8),
                  KeButton(
                    onPressed: _saving ? null : _openPreview,
                    role: KeButtonRole.primary,
                    icon: Icons.preview_outlined,
                    label: context.l10n.savePreviewCanonicalPrompt,
                  ),
                ],
              ],
            ),
    );
  }

  bool _isMandatoryAnchor(String entryId) =>
      entryId == 'system' || entryId == 'chat_history';

  List<CustomPromptModuleView> get _unassignedModules => _customModules
      .where(
        (module) => !_layout.any(
          (entry) =>
              entry.entryKind == LayoutEntryKindView.module &&
              entry.entryId == module.id,
        ),
      )
      .toList();

  Widget _buildLayoutCard(PromptLayoutEntryView entry, int index) {
    if (entry.entryKind == LayoutEntryKindView.anchor) {
      return _buildAnchorCard(entry, index);
    }
    return _buildModuleCard(entry, index);
  }

  Widget _buildAnchorCard(PromptLayoutEntryView entry, int index) {
    final String title;
    final String preview;
    final VoidCallback? onEdit;
    final bool isEditable;

    switch (entry.entryId) {
      case 'system':
        title = context.l10n.systemPrompt;
        preview = _systemPrompt.text.isEmpty
            ? context.l10n.noSystemPromptConfigured
            : _systemPrompt.text;
        onEdit = _editSystemPrompt;
        isEditable = true;
      case 'character':
        title = context.l10n.characterDefinition;
        preview = context.l10n.configuredInCharacterSettings;
        onEdit = null;
        isEditable = false;
      case 'persona':
        title = context.l10n.userPersona;
        preview = context.l10n.configuredInPersonaSettings;
        onEdit = null;
        isEditable = false;
      case 'scenario':
        title = context.l10n.scenario;
        preview = _scenario.text.isEmpty
            ? context.l10n.noScenarioConfigured
            : _scenario.text;
        onEdit = _editScenario;
        isEditable = true;
      case 'example_dialogue':
        title = context.l10n.exampleDialogue;
        preview = _examples.isEmpty
            ? context.l10n.noExampleTurns
            : context.l10n.exampleTurnPreview(
                _examples.length,
                _examples.map((e) => e.content.text).join(' / '),
              );
        onEdit = _editExampleDialogue;
        isEditable = true;
      case 'chat_history':
        title = context.l10n.chatHistory;
        preview = context.l10n.chatHistoryAnchorDescription;
        onEdit = null;
        isEditable = false;
      default:
        title = context.l10n.namedAnchor(entry.entryId);
        preview = '';
        onEdit = null;
        isEditable = false;
    }

    return KeCard(
      key: ValueKey('anchor_${entry.entryId}'),
      margin: const EdgeInsets.only(bottom: 8),
      padding: EdgeInsets.zero,
      child: KeListRow(
        leading: _isMandatoryAnchor(entry.entryId)
            ? Tooltip(
                message: context.l10n.requiredAnchor,
                child: Icon(
                  Icons.lock_outline,
                  size: 20,
                  color: Theme.of(context).hintColor,
                ),
              )
            : KeSwitch(
                value: entry.enabled,
                onChanged: (val) => _toggleLayoutEntry(entry, val),
              ),
        trailing: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (isEditable)
              KeIconButton(
                tooltip: context.l10n.edit,
                onPressed: onEdit,
                icon: Icons.edit_outlined,
              ),
            ReorderableDragStartListener(
              index: index,
              child: const Padding(
                padding: EdgeInsets.all(8),
                child: Icon(Icons.drag_handle),
              ),
            ),
          ],
        ),
        onTap: onEdit,
        titleWidget: Row(
          children: [
            Flexible(
              child: Text(
                title,
                style: const TextStyle(fontWeight: FontWeight.w600),
              ),
            ),
            const SizedBox(width: 8),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: context.keTokens.colors.surfaceElevated,
                borderRadius: BorderRadius.circular(4),
              ),
              child: Text(
                context.l10n.anchor,
                style: Theme.of(context).textTheme.labelSmall,
              ),
            ),
          ],
        ),
        subtitleWidget: Text(
          preview,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: Theme.of(context).textTheme.bodySmall,
        ),
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
        showChevron: false,
      ),
    );
  }

  Widget _buildModuleCard(PromptLayoutEntryView entry, int index) {
    final module = _customModules
        .where((m) => m.id == entry.entryId)
        .firstOrNull;
    if (module == null) {
      return KeCard(
        key: ValueKey('module_${entry.entryId}'),
        margin: const EdgeInsets.only(bottom: 8),
        padding: EdgeInsets.zero,
        child: KeListRow(
          trailing: ReorderableDragStartListener(
            index: index,
            child: const Icon(Icons.drag_handle),
          ),
          titleWidget: Text(context.l10n.missingModule(entry.entryId)),
          showChevron: false,
        ),
      );
    }

    final roleLabel = switch (module.role) {
      PromptModuleRoleView.system => context.l10n.roleSystem,
      PromptModuleRoleView.user => context.l10n.roleUser,
      PromptModuleRoleView.assistant => context.l10n.roleAssistant,
    };

    final placementLabel = module.placement == PromptModulePlacementView.inChat
        ? context.l10n.placementInChatDepth(module.injectionDepth)
        : context.l10n.placementRelative;

    return KeCard(
      key: ValueKey('module_${entry.entryId}'),
      margin: const EdgeInsets.only(bottom: 8),
      padding: EdgeInsets.zero,
      child: KeListRow(
        leading: KeSwitch(
          value: entry.enabled,
          onChanged: (val) => _toggleLayoutEntry(entry, val),
        ),
        trailing: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            KeIconButton(
              tooltip: context.l10n.edit,
              onPressed: () => _editCustomPrompt(module),
              icon: Icons.edit_outlined,
            ),
            KeIconButton(
              tooltip: context.l10n.delete,
              onPressed: () => _deleteCustomPrompt(module),
              icon: Icons.delete_outline,
            ),
            ReorderableDragStartListener(
              index: index,
              child: const Padding(
                padding: EdgeInsets.all(8),
                child: Icon(Icons.drag_handle),
              ),
            ),
          ],
        ),
        onTap: () => _editCustomPrompt(module),
        titleWidget: Text(
          module.name,
          style: const TextStyle(fontWeight: FontWeight.w600),
          overflow: TextOverflow.ellipsis,
        ),
        subtitleWidget: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            const SizedBox(height: 4),
            Wrap(
              spacing: 6,
              runSpacing: 4,
              children: [
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 2,
                  ),
                  decoration: BoxDecoration(
                    color: context.keTokens.colors.accent.withValues(
                      alpha: 0.14,
                    ),
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: Text(
                    roleLabel,
                    style: context.keTokens.typography.caption.copyWith(
                      color: context.keTokens.colors.textPrimary,
                    ),
                  ),
                ),
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 2,
                  ),
                  decoration: BoxDecoration(
                    color: context.keTokens.colors.secondaryAccent.withValues(
                      alpha: 0.14,
                    ),
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: Text(
                    placementLabel,
                    style: context.keTokens.typography.caption.copyWith(
                      color: context.keTokens.colors.textPrimary,
                    ),
                  ),
                ),
                if (module.triggers.isNotEmpty)
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 6,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: context.keTokens.colors.tertiaryAccent.withValues(
                        alpha: 0.14,
                      ),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(
                      context.l10n.triggerCount(module.triggers.length),
                      style: context.keTokens.typography.caption.copyWith(
                        color: context.keTokens.colors.textPrimary,
                      ),
                    ),
                  ),
              ],
            ),
            const SizedBox(height: 4),
            Text(
              module.content.isEmpty
                  ? context.l10n.emptyPrompt
                  : module.content,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: Theme.of(context).textTheme.bodySmall,
            ),
          ],
        ),
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
        showChevron: false,
      ),
    );
  }
}

class _PromptSection extends StatelessWidget {
  const _PromptSection({required this.title, required this.child, this.action});

  final String title;
  final Widget child;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  title,
                  style: Theme.of(context).textTheme.titleMedium,
                ),
              ),
              ?action,
            ],
          ),
          const SizedBox(height: 8),
          child,
        ],
      ),
    );
  }
}

class _PromptTextField extends StatelessWidget {
  const _PromptTextField({
    required this.controller,
    required this.label,
    this.maxLines = 5,
  });

  final TextEditingController controller;
  final String label;
  final int maxLines;

  @override
  Widget build(BuildContext context) {
    return KeTextField(
      controller: controller,
      minLines: maxLines == 1 ? 1 : 3,
      maxLines: maxLines,
      label: label,
    );
  }
}

class _ExampleDialogueDraft {
  _ExampleDialogueDraft({required this.role, required String content})
    : content = TextEditingController(text: content);

  ExampleDialogueRoleView role;
  final TextEditingController content;

  void dispose() => content.dispose();
}

class _TextContentDialog extends StatefulWidget {
  const _TextContentDialog({required this.title, required this.initialText});

  final String title;
  final String initialText;

  @override
  State<_TextContentDialog> createState() => _TextContentDialogState();
}

class _TextContentDialogState extends State<_TextContentDialog> {
  late final TextEditingController _controller;

  @override
  void initState() {
    super.initState();
    _controller = TextEditingController(text: widget.initialText);
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return KeDialog(
      title: Text(widget.title),
      content: SizedBox(
        width: 480,
        child: KeTextField(
          controller: _controller,
          minLines: 5,
          maxLines: 15,
          autofocus: true,
        ),
      ),
      actions: [
        KeButton(
          onPressed: () => Navigator.pop(context),
          role: KeButtonRole.plain,
          label: context.l10n.cancel,
        ),
        KeButton(
          onPressed: () => Navigator.pop(context, _controller.text),
          role: KeButtonRole.primary,
          label: context.l10n.save,
        ),
      ],
    );
  }
}

class _ExampleDialogueEditorDialog extends StatefulWidget {
  const _ExampleDialogueEditorDialog({required this.initialExamples});

  final List<ExampleDialogueTurnInput> initialExamples;

  @override
  State<_ExampleDialogueEditorDialog> createState() =>
      _ExampleDialogueEditorDialogState();
}

class _ExampleDialogueEditorDialogState
    extends State<_ExampleDialogueEditorDialog> {
  late final List<_ExampleDialogueDraft> _drafts;

  @override
  void initState() {
    super.initState();
    _drafts = [
      for (final turn in widget.initialExamples)
        _ExampleDialogueDraft(role: turn.role, content: turn.content),
    ];
  }

  @override
  void dispose() {
    for (final draft in _drafts) {
      draft.dispose();
    }
    super.dispose();
  }

  void _addTurn() {
    setState(() {
      _drafts.add(
        _ExampleDialogueDraft(role: ExampleDialogueRoleView.user, content: ''),
      );
    });
  }

  void _removeTurn(int index) {
    final removed = _drafts.removeAt(index);
    setState(() {});
    removed.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return KeDialog(
      title: Row(
        children: [
          Expanded(child: Text(context.l10n.exampleDialogue)),
          KeIconButton(
            tooltip: context.l10n.addTurn,
            onPressed: _addTurn,
            icon: Icons.add,
          ),
        ],
      ),
      content: SizedBox(
        width: 520,
        height: 380,
        child: _drafts.isEmpty
            ? Center(child: Text(context.l10n.noExampleTurnsHint))
            : ListView.builder(
                itemCount: _drafts.length,
                itemBuilder: (context, index) {
                  final draft = _drafts[index];
                  return Padding(
                    padding: const EdgeInsets.only(bottom: 12),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        KeSelect<ExampleDialogueRoleView>(
                          value: draft.role,
                          items: [
                            KeSelectItem(
                              value: ExampleDialogueRoleView.user,
                              label: context.l10n.roleUser,
                            ),
                            KeSelectItem(
                              value: ExampleDialogueRoleView.assistant,
                              label: context.l10n.roleAssistant,
                            ),
                          ],
                          onChanged: (role) {
                            if (role != null) {
                              setState(() => draft.role = role);
                            }
                          },
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: KeTextField(
                            controller: draft.content,
                            minLines: 2,
                            maxLines: 4,
                            label: context.l10n.contentLabel,
                          ),
                        ),
                        KeIconButton(
                          tooltip: context.l10n.deleteTurn,
                          onPressed: () => _removeTurn(index),
                          icon: Icons.delete_outline,
                        ),
                      ],
                    ),
                  );
                },
              ),
      ),
      actions: [
        KeButton(
          onPressed: () => Navigator.pop(context),
          role: KeButtonRole.plain,
          label: context.l10n.cancel,
        ),
        KeButton(
          onPressed: () {
            final result = [
              for (final d in _drafts)
                ExampleDialogueTurnInput(role: d.role, content: d.content.text),
            ];
            Navigator.pop(context, result);
          },
          role: KeButtonRole.primary,
          label: context.l10n.save,
        ),
      ],
    );
  }
}

class _CustomPromptEdit {
  const _CustomPromptEdit({
    required this.name,
    required this.content,
    required this.role,
    required this.placement,
    required this.injectionDepth,
    required this.triggers,
    this.injectionOrder = 100,
    this.generationTriggers = const [],
    this.forbidOverrides = false,
  });

  final String name;
  final String content;
  final PromptModuleRoleView role;
  final PromptModulePlacementView placement;
  final int injectionDepth;
  final List<String> triggers;
  final int injectionOrder;
  final List<String> generationTriggers;
  final bool forbidOverrides;
}

class _CustomPromptDialog extends StatefulWidget {
  const _CustomPromptDialog({this.module});

  final CustomPromptModuleView? module;

  @override
  State<_CustomPromptDialog> createState() => _CustomPromptDialogState();
}

class _CustomPromptDialogState extends State<_CustomPromptDialog> {
  late final TextEditingController _name;
  late final TextEditingController _content;
  late final TextEditingController _depthController;
  late final TextEditingController _triggersController;
  late final TextEditingController _injectionOrderController;
  late final TextEditingController _generationTriggersController;
  bool _forbidOverrides = false;

  late PromptModuleRoleView _role;
  late PromptModulePlacementView _placement;
  bool _initializedDefaultName = false;

  @override
  void initState() {
    super.initState();
    _name = TextEditingController(text: widget.module?.name);
    _content = TextEditingController(text: widget.module?.content ?? '');
    _depthController = TextEditingController(
      text: (widget.module?.injectionDepth ?? 4).toString(),
    );
    _triggersController = TextEditingController(
      text: widget.module?.triggers.join(', ') ?? '',
    );
    _injectionOrderController = TextEditingController(
      text: (widget.module?.interop?.injectionOrder ?? 100).toString(),
    );
    _generationTriggersController = TextEditingController(
      text: widget.module?.interop?.generationTriggers.join(', ') ?? '',
    );
    _forbidOverrides = widget.module?.interop?.forbidOverrides ?? false;
    _role = widget.module?.role ?? PromptModuleRoleView.system;
    _placement = widget.module?.placement ?? PromptModulePlacementView.relative;
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (widget.module == null && !_initializedDefaultName) {
      _name.text = context.l10n.newPrompt;
      _initializedDefaultName = true;
    }
  }

  @override
  void dispose() {
    _name.dispose();
    _content.dispose();
    _depthController.dispose();
    _triggersController.dispose();
    _injectionOrderController.dispose();
    _generationTriggersController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return KeDialog(
      title: Text(
        widget.module == null
            ? context.l10n.addCustomPrompt
            : context.l10n.editCustomPrompt,
      ),
      content: SizedBox(
        width: 460,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              KeTextField(
                controller: _name,
                autofocus: true,
                onChanged: (_) => setState(() {}),
                label: context.l10n.nameLabel,
              ),
              const SizedBox(height: 12),
              Row(
                children: [
                  Expanded(
                    child: KeSelect<PromptModuleRoleView>(
                      isExpanded: true,
                      items: [
                        KeSelectItem(
                          value: PromptModuleRoleView.system,
                          label: context.l10n.roleSystem,
                        ),
                        KeSelectItem(
                          value: PromptModuleRoleView.user,
                          label: context.l10n.roleUser,
                        ),
                        KeSelectItem(
                          value: PromptModuleRoleView.assistant,
                          label: context.l10n.roleAssistant,
                        ),
                      ],
                      onChanged: (val) {
                        if (val != null) {
                          setState(() => _role = val);
                        }
                      },
                      label: context.l10n.roleLabel,
                      value: _role,
                    ),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: KeSelect<PromptModulePlacementView>(
                      isExpanded: true,
                      items: [
                        KeSelectItem(
                          value: PromptModulePlacementView.relative,
                          label: context.l10n.placementRelative,
                        ),
                        KeSelectItem(
                          value: PromptModulePlacementView.inChat,
                          label: context.l10n.placementInChat,
                        ),
                      ],
                      onChanged: (val) {
                        if (val != null) {
                          setState(() => _placement = val);
                        }
                      },
                      label: context.l10n.placementLabel,
                      value: _placement,
                    ),
                  ),
                ],
              ),
              if (_placement == PromptModulePlacementView.inChat) ...[
                const SizedBox(height: 12),
                KeTextField(
                  controller: _depthController,
                  keyboardType: TextInputType.number,
                  label: context.l10n.injectionDepth,
                  hintText: context.l10n.injectionDepthHint,
                ),
              ],
              const SizedBox(height: 12),
              KeTextField(
                controller: _triggersController,
                label: context.l10n.triggerWordsOptional,
                hintText: context.l10n.triggerWordsHint,
                helperText: context.l10n.triggerWordsHelp,
              ),
              const SizedBox(height: 12),
              if (widget.module?.interop case final metadata?) ...[
                Text(metadata.identifier),
                if (metadata.marker || metadata.extension_)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: Text(context.l10n.interopRuntimeSlot),
                  ),
                const SizedBox(height: 12),
                KeTextField(
                  controller: _injectionOrderController,
                  keyboardType: TextInputType.number,
                  label: context.l10n.interopInjectionOrder,
                ),
                const SizedBox(height: 12),
                KeTextField(
                  controller: _generationTriggersController,
                  label: context.l10n.interopGenerationTriggers,
                  helperText: context.l10n.interopGenerationTriggersHelp,
                ),
                const SizedBox(height: 12),
                KeSwitchRow(
                  title: Text(context.l10n.interopForbidOverrides),
                  value: _forbidOverrides,
                  onChanged: (value) =>
                      setState(() => _forbidOverrides = value),
                ),
                const SizedBox(height: 12),
              ],
              KeTextField(
                controller: _content,
                enabled:
                    widget.module?.interop?.marker != true &&
                    widget.module?.interop?.extension_ != true,
                minLines: 4,
                maxLines: 10,
                label: context.l10n.promptContent,
              ),
            ],
          ),
        ),
      ),
      actions: [
        KeButton(
          onPressed: () => Navigator.pop(context),
          role: KeButtonRole.plain,
          label: context.l10n.cancel,
        ),
        KeButton(
          onPressed: _name.text.trim().isEmpty
              ? null
              : () {
                  final depth = int.tryParse(_depthController.text.trim()) ?? 4;
                  final triggers = _triggersController.text
                      .split(RegExp(r'[,，\n]'))
                      .map((s) => s.trim())
                      .where((s) => s.isNotEmpty)
                      .toList();
                  Navigator.pop(
                    context,
                    _CustomPromptEdit(
                      name: _name.text.trim(),
                      content: _content.text,
                      role: _role,
                      placement: _placement,
                      injectionDepth: depth
                          .clamp(0, widget.module?.interop == null ? 64 : 9999)
                          .toInt(),
                      triggers: triggers,
                      injectionOrder:
                          int.tryParse(_injectionOrderController.text) ?? 100,
                      generationTriggers: _generationTriggersController.text
                          .split(RegExp(r'[,，\n]'))
                          .map((item) => item.trim())
                          .where((item) => item.isNotEmpty)
                          .toList(),
                      forbidOverrides: _forbidOverrides,
                    ),
                  );
                },
          role: KeButtonRole.primary,
          label: context.l10n.save,
        ),
      ],
    );
  }
}
