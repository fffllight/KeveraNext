import 'package:flutter/material.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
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
          _errorMessage = 'Conversation no longer exists.';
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
              ? error.userMessage
              : 'Failed to load conversation.';
          _loading = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    if (_loading) {
      return const Scaffold(body: Center(child: CircularProgressIndicator()));
    }
    if (_errorMessage != null || _presetId == null) {
      return Scaffold(
        extendBodyBehindAppBar: true,
        appBar: const KeAppBar(title: 'Prompt Settings'),
        body: Center(
          child: Text(
            _errorMessage ?? 'Conversation no longer exists.',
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
        _showError('Preset not found.', 'Could not load preset.');
        return;
      }
      _replacePreset(preset);
    } on Object catch (error) {
      if (mounted) {
        setState(() => _loading = false);
        _showError(error, 'Could not load prompt preset.');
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
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(const SnackBar(content: Text('Prompt preset saved.')));
      }
      return true;
    } on Object catch (error) {
      if (mounted) {
        setState(() => _saving = false);
        _showError(error, 'Could not save prompt preset.');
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
      _showError(error, 'Could not reorder layout.');
    }
  }

  Future<void> _toggleLayoutEntry(
    PromptLayoutEntryView entry,
    bool enabled,
  ) async {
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
      _showError(error, 'Could not toggle layout entry.');
    }
  }

  Future<void> _addCustomPrompt() async {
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
      _showError(error, 'Could not add custom prompt.');
    }
  }

  Future<void> _editCustomPrompt(CustomPromptModuleView module) async {
    final edit = await showDialog<_CustomPromptEdit>(
      context: context,
      builder: (context) => _CustomPromptDialog(module: module),
    );
    if (edit == null) {
      return;
    }
    try {
      final preset = await widget.core.updateCustomPromptInPresetV2(
        presetId: widget.presetId,
        moduleId: module.id,
        name: edit.name,
        content: edit.content,
        enabled: module.enabled,
        role: edit.role,
        placement: edit.placement,
        injectionDepth: edit.injectionDepth,
        triggers: edit.triggers,
      );
      if (mounted) {
        _replacePreset(preset, preserveFieldDrafts: true);
      }
    } on Object catch (error) {
      _showError(error, 'Could not update custom prompt.');
    }
  }

  Future<void> _deleteCustomPrompt(CustomPromptModuleView module) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Delete custom prompt?'),
        content: Text('“${module.name}” will be removed.'),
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
      _showError(error, 'Could not delete custom prompt.');
    }
  }

  Future<void> _editSystemPrompt() async {
    final text = await showDialog<String>(
      context: context,
      builder: (context) => _TextContentDialog(
        title: 'System Prompt',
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
      builder: (context) =>
          _TextContentDialog(title: 'Scenario', initialText: _scenario.text),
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
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(error is CoreError ? error.userMessage : fallback),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: _isDefault
            ? 'Edit Preset: ${_name.text} (Default)'
            : 'Edit Preset: ${_name.text}',
        actions: [
          if (widget.conversationId != null)
            IconButton(
              tooltip: 'Prompt preview',
              onPressed: _loading || _saving ? null : _openPreview,
              icon: const Icon(Icons.preview_outlined),
            ),
          IconButton(
            tooltip: 'Save',
            onPressed: _loading || _saving ? null : _saveFields,
            icon: const Icon(Icons.save_outlined),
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
                    8,
                tokens.spacing.md,
                MediaQuery.viewPaddingOf(context).bottom + 24,
              ),
              children: [
                _PromptSection(
                  title: 'Preset info',
                  child: _PromptTextField(
                    controller: _name,
                    label: 'Preset name',
                    maxLines: 1,
                  ),
                ),
                _PromptSection(
                  title: 'Prompt layout & ordering',
                  action: IconButton(
                    tooltip: 'Add custom prompt',
                    onPressed: _addCustomPrompt,
                    icon: const Icon(Icons.add),
                  ),
                  child: _layout.isEmpty
                      ? const Align(
                          alignment: Alignment.centerLeft,
                          child: Text('No layout entries.'),
                        )
                      : ReorderableListView.builder(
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
                if (widget.conversationId != null) ...[
                  const SizedBox(height: 8),
                  FilledButton.icon(
                    onPressed: _saving ? null : _openPreview,
                    icon: const Icon(Icons.preview_outlined),
                    label: const Text('Save and preview canonical prompt'),
                  ),
                ],
              ],
            ),
    );
  }

  bool _isMandatoryAnchor(String entryId) =>
      entryId == 'system' || entryId == 'chat_history';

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
        title = 'System Prompt';
        preview = _systemPrompt.text.isEmpty
            ? 'No system prompt configured'
            : _systemPrompt.text;
        onEdit = _editSystemPrompt;
        isEditable = true;
      case 'character':
        title = 'Character Definition';
        preview = 'Configured in Character Settings';
        onEdit = null;
        isEditable = false;
      case 'persona':
        title = 'User Persona';
        preview = 'Configured in Persona Settings';
        onEdit = null;
        isEditable = false;
      case 'scenario':
        title = 'Scenario';
        preview = _scenario.text.isEmpty
            ? 'No scenario configured'
            : _scenario.text;
        onEdit = _editScenario;
        isEditable = true;
      case 'example_dialogue':
        title = 'Example Dialogue';
        preview = _examples.isEmpty
            ? 'No example turns'
            : '${_examples.length} turn(s): ${_examples.map((e) => e.content.text).join(' / ')}';
        onEdit = _editExampleDialogue;
        isEditable = true;
      case 'chat_history':
        title = 'Chat History';
        preview = 'Previous turns and current user turn insert here';
        onEdit = null;
        isEditable = false;
      default:
        title = 'Anchor: ${entry.entryId}';
        preview = '';
        onEdit = null;
        isEditable = false;
    }

    return Card(
      key: ValueKey('anchor_${entry.entryId}'),
      margin: const EdgeInsets.only(bottom: 8),
      child: ListTile(
        contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
        leading: _isMandatoryAnchor(entry.entryId)
            ? Tooltip(
                message: 'Required anchor — cannot be disabled',
                child: Icon(
                  Icons.lock_outline,
                  size: 20,
                  color: Theme.of(context).hintColor,
                ),
              )
            : Switch(
                value: entry.enabled,
                onChanged: (val) => _toggleLayoutEntry(entry, val),
              ),
        title: Row(
          children: [
            Text(title, style: const TextStyle(fontWeight: FontWeight.w600)),
            const SizedBox(width: 8),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: Theme.of(context).colorScheme.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(4),
              ),
              child: Text(
                'Anchor',
                style: Theme.of(context).textTheme.labelSmall,
              ),
            ),
          ],
        ),
        subtitle: Text(
          preview,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: Theme.of(context).textTheme.bodySmall,
        ),
        trailing: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (isEditable)
              IconButton(
                tooltip: 'Edit',
                icon: const Icon(Icons.edit_outlined),
                onPressed: onEdit,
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
      ),
    );
  }

  Widget _buildModuleCard(PromptLayoutEntryView entry, int index) {
    final module = _customModules
        .where((m) => m.id == entry.entryId)
        .firstOrNull;
    if (module == null) {
      return Card(
        key: ValueKey('module_${entry.entryId}'),
        margin: const EdgeInsets.only(bottom: 8),
        child: ListTile(
          title: Text('Module: ${entry.entryId} (Missing)'),
          trailing: ReorderableDragStartListener(
            index: index,
            child: const Icon(Icons.drag_handle),
          ),
        ),
      );
    }

    final roleLabel = switch (module.role) {
      PromptModuleRoleView.system => 'System',
      PromptModuleRoleView.user => 'User',
      PromptModuleRoleView.assistant => 'Assistant',
    };

    final placementLabel = module.placement == PromptModulePlacementView.inChat
        ? 'In-Chat (D=${module.injectionDepth})'
        : 'Relative';

    return Card(
      key: ValueKey('module_${entry.entryId}'),
      margin: const EdgeInsets.only(bottom: 8),
      child: ListTile(
        contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
        leading: Switch(
          value: entry.enabled,
          onChanged: (val) => _toggleLayoutEntry(entry, val),
        ),
        title: Text(
          module.name,
          style: const TextStyle(fontWeight: FontWeight.w600),
          overflow: TextOverflow.ellipsis,
        ),
        subtitle: Column(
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
                    color: Theme.of(context).colorScheme.primaryContainer,
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: Text(
                    roleLabel,
                    style: TextStyle(
                      fontSize: 11,
                      color: Theme.of(context).colorScheme.onPrimaryContainer,
                    ),
                  ),
                ),
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 2,
                  ),
                  decoration: BoxDecoration(
                    color: Theme.of(context).colorScheme.secondaryContainer,
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: Text(
                    placementLabel,
                    style: TextStyle(
                      fontSize: 11,
                      color: Theme.of(context).colorScheme.onSecondaryContainer,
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
                      color: Theme.of(context).colorScheme.tertiaryContainer,
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(
                      'Triggers (${module.triggers.length})',
                      style: TextStyle(
                        fontSize: 11,
                        color: Theme.of(context)
                            .colorScheme
                            .onTertiaryContainer,
                      ),
                    ),
                  ),
              ],
            ),
            const SizedBox(height: 4),
            Text(
              module.content.isEmpty ? 'Empty prompt' : module.content,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: Theme.of(context).textTheme.bodySmall,
            ),
          ],
        ),
        trailing: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            IconButton(
              tooltip: 'Edit',
              icon: const Icon(Icons.edit_outlined),
              onPressed: () => _editCustomPrompt(module),
            ),
            IconButton(
              tooltip: 'Delete',
              icon: const Icon(Icons.delete_outline),
              onPressed: () => _deleteCustomPrompt(module),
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
    return TextField(
      controller: controller,
      minLines: maxLines == 1 ? 1 : 3,
      maxLines: maxLines,
      decoration: InputDecoration(
        labelText: label,
        alignLabelWithHint: maxLines != 1,
        border: const OutlineInputBorder(),
      ),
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
    return AlertDialog(
      title: Text(widget.title),
      content: SizedBox(
        width: 480,
        child: TextField(
          controller: _controller,
          minLines: 5,
          maxLines: 15,
          autofocus: true,
          decoration: const InputDecoration(border: OutlineInputBorder()),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, _controller.text),
          child: const Text('Save'),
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
    return AlertDialog(
      title: Row(
        children: [
          const Expanded(child: Text('Example Dialogue')),
          IconButton(
            tooltip: 'Add turn',
            icon: const Icon(Icons.add),
            onPressed: _addTurn,
          ),
        ],
      ),
      content: SizedBox(
        width: 520,
        height: 380,
        child: _drafts.isEmpty
            ? const Center(child: Text('No example turns yet. Tap + to add.'))
            : ListView.builder(
                itemCount: _drafts.length,
                itemBuilder: (context, index) {
                  final draft = _drafts[index];
                  return Padding(
                    padding: const EdgeInsets.only(bottom: 12),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        DropdownButton<ExampleDialogueRoleView>(
                          value: draft.role,
                          items: const [
                            DropdownMenuItem(
                              value: ExampleDialogueRoleView.user,
                              child: Text('User'),
                            ),
                            DropdownMenuItem(
                              value: ExampleDialogueRoleView.assistant,
                              child: Text('Assistant'),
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
                          child: TextField(
                            controller: draft.content,
                            minLines: 2,
                            maxLines: 4,
                            decoration: const InputDecoration(
                              labelText: 'Content',
                              border: OutlineInputBorder(),
                            ),
                          ),
                        ),
                        IconButton(
                          tooltip: 'Delete turn',
                          icon: const Icon(Icons.delete_outline),
                          onPressed: () => _removeTurn(index),
                        ),
                      ],
                    ),
                  );
                },
              ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () {
            final result = [
              for (final d in _drafts)
                ExampleDialogueTurnInput(role: d.role, content: d.content.text),
            ];
            Navigator.pop(context, result);
          },
          child: const Text('Save'),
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
  });

  final String name;
  final String content;
  final PromptModuleRoleView role;
  final PromptModulePlacementView placement;
  final int injectionDepth;
  final List<String> triggers;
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

  late PromptModuleRoleView _role;
  late PromptModulePlacementView _placement;

  @override
  void initState() {
    super.initState();
    _name = TextEditingController(text: widget.module?.name ?? 'New prompt');
    _content = TextEditingController(text: widget.module?.content ?? '');
    _depthController = TextEditingController(
      text: (widget.module?.injectionDepth ?? 4).toString(),
    );
    _triggersController = TextEditingController(
      text: widget.module?.triggers.join(', ') ?? '',
    );
    _role = widget.module?.role ?? PromptModuleRoleView.system;
    _placement = widget.module?.placement ?? PromptModulePlacementView.relative;
  }

  @override
  void dispose() {
    _name.dispose();
    _content.dispose();
    _depthController.dispose();
    _triggersController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text(
        widget.module == null ? 'Add custom prompt' : 'Edit custom prompt',
      ),
      content: SizedBox(
        width: 460,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              TextField(
                controller: _name,
                autofocus: true,
                onChanged: (_) => setState(() {}),
                decoration: const InputDecoration(
                  labelText: 'Name',
                  border: OutlineInputBorder(),
                ),
              ),
              const SizedBox(height: 12),
              Row(
                children: [
                  Expanded(
                    child: DropdownButtonFormField<PromptModuleRoleView>(
                      initialValue: _role,
                      isExpanded: true,
                      decoration: const InputDecoration(
                        labelText: 'Role',
                        border: OutlineInputBorder(),
                      ),
                      items: const [
                        DropdownMenuItem(
                          value: PromptModuleRoleView.system,
                          child: Text('System'),
                        ),
                        DropdownMenuItem(
                          value: PromptModuleRoleView.user,
                          child: Text('User'),
                        ),
                        DropdownMenuItem(
                          value: PromptModuleRoleView.assistant,
                          child: Text('Assistant'),
                        ),
                      ],
                      onChanged: (val) {
                        if (val != null) {
                          setState(() => _role = val);
                        }
                      },
                    ),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: DropdownButtonFormField<PromptModulePlacementView>(
                      initialValue: _placement,
                      isExpanded: true,
                      decoration: const InputDecoration(
                        labelText: 'Placement',
                        border: OutlineInputBorder(),
                      ),
                      items: const [
                        DropdownMenuItem(
                          value: PromptModulePlacementView.relative,
                          child: Text('Relative'),
                        ),
                        DropdownMenuItem(
                          value: PromptModulePlacementView.inChat,
                          child: Text('In-Chat'),
                        ),
                      ],
                      onChanged: (val) {
                        if (val != null) {
                          setState(() => _placement = val);
                        }
                      },
                    ),
                  ),
                ],
              ),
              if (_placement == PromptModulePlacementView.inChat) ...[
                const SizedBox(height: 12),
                TextField(
                  controller: _depthController,
                  keyboardType: TextInputType.number,
                  decoration: const InputDecoration(
                    labelText: 'Injection depth',
                    hintText: 'e.g. 4 (turns from end, 0-64)',
                    border: OutlineInputBorder(),
                  ),
                ),
              ],
              const SizedBox(height: 12),
              TextField(
                controller: _triggersController,
                decoration: const InputDecoration(
                  labelText: 'Trigger words (optional)',
                  hintText: 'e.g. sword, blade (comma-separated)',
                  helperText: 'Leave empty to always activate',
                  border: OutlineInputBorder(),
                ),
              ),
              const SizedBox(height: 12),
              TextField(
                controller: _content,
                minLines: 4,
                maxLines: 10,
                decoration: const InputDecoration(
                  labelText: 'Prompt content',
                  alignLabelWithHint: true,
                  border: OutlineInputBorder(),
                ),
              ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
        FilledButton(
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
                      injectionDepth: depth.clamp(0, 64).toInt(),
                      triggers: triggers,
                    ),
                  );
                },
          child: const Text('Save'),
        ),
      ],
    );
  }
}
