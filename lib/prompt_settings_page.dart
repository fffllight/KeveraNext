import 'package:flutter/material.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';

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
        appBar: AppBar(title: const Text('Prompt Settings')),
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

  void _replacePreset(PromptPresetView preset) {
    for (final example in _examples) {
      example.dispose();
    }
    setState(() {
      _name.text = preset.name;
      _systemPrompt.text = preset.systemPrompt;
      _scenario.text = preset.scenario;
      _examples = preset.exampleDialogue
          .map(
            (turn) =>
                _ExampleDialogueDraft(role: turn.role, content: turn.content),
          )
          .toList();
      _customModules = preset.customModules;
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
      setState(() {
        _customModules = preset.customModules;
        _saving = false;
      });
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

  void _addExample() {
    setState(() {
      _examples = [
        ..._examples,
        _ExampleDialogueDraft(role: ExampleDialogueRoleView.user, content: ''),
      ];
    });
  }

  void _deleteExample(int index) {
    final removed = _examples[index];
    setState(() => _examples = [..._examples]..removeAt(index));
    removed.dispose();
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
      final preset = await widget.core.addCustomPromptToPreset(
        presetId: widget.presetId,
        name: edit.name,
        content: edit.content,
      );
      if (mounted) {
        setState(() => _customModules = preset.customModules);
      }
    } on Object catch (error) {
      _showError(error, 'Could not add the custom prompt.');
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
    await _updateCustomPrompt(
      module,
      name: edit.name,
      content: edit.content,
      enabled: module.enabled,
    );
  }

  Future<void> _updateCustomPrompt(
    CustomPromptModuleView module, {
    required String name,
    required String content,
    required bool enabled,
  }) async {
    try {
      final preset = await widget.core.updateCustomPromptInPreset(
        presetId: widget.presetId,
        moduleId: module.id,
        name: name,
        content: content,
        enabled: enabled,
      );
      if (mounted) {
        setState(() => _customModules = preset.customModules);
      }
    } on Object catch (error) {
      _showError(error, 'Could not update the custom prompt.');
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
        setState(() => _customModules = preset.customModules);
      }
    } on Object catch (error) {
      _showError(error, 'Could not delete the custom prompt.');
    }
  }

  Future<void> _reorderCustomPrompts(int oldIndex, int newIndex) async {
    final previous = _customModules;
    final reordered = [..._customModules];
    final moved = reordered.removeAt(oldIndex);
    reordered.insert(newIndex, moved);
    setState(() => _customModules = reordered);
    try {
      final preset = await widget.core.reorderCustomPromptsInPreset(
        presetId: widget.presetId,
        orderedIds: reordered.map((module) => module.id).toList(),
      );
      if (mounted) {
        setState(() => _customModules = preset.customModules);
      }
    } on Object catch (error) {
      if (mounted) {
        setState(() => _customModules = previous);
      }
      _showError(error, 'Could not reorder custom prompts.');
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
    return Scaffold(
      appBar: AppBar(
        title: Text(
          _isDefault
              ? 'Edit Preset: ${_name.text} (Default)'
              : 'Edit Preset: ${_name.text}',
        ),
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
              padding: const EdgeInsets.all(16),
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
                  title: 'System',
                  child: _PromptTextField(
                    controller: _systemPrompt,
                    label: 'System prompt',
                  ),
                ),
                _PromptSection(
                  title: 'Scenario',
                  child: _PromptTextField(
                    controller: _scenario,
                    label: 'Scenario',
                  ),
                ),
                _PromptSection(
                  title: 'Example dialogue',
                  action: IconButton(
                    tooltip: 'Add example turn',
                    onPressed: _addExample,
                    icon: const Icon(Icons.add),
                  ),
                  child: Column(
                    children: [
                      if (_examples.isEmpty)
                        const Align(
                          alignment: Alignment.centerLeft,
                          child: Text('No example turns.'),
                        ),
                      for (var index = 0; index < _examples.length; index++)
                        Padding(
                          padding: const EdgeInsets.only(bottom: 12),
                          child: Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              DropdownButton<ExampleDialogueRoleView>(
                                value: _examples[index].role,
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
                                    setState(
                                      () => _examples[index].role = role,
                                    );
                                  }
                                },
                              ),
                              const SizedBox(width: 12),
                              Expanded(
                                child: TextField(
                                  controller: _examples[index].content,
                                  minLines: 2,
                                  maxLines: 5,
                                  decoration: const InputDecoration(
                                    labelText: 'Content',
                                    border: OutlineInputBorder(),
                                  ),
                                ),
                              ),
                              IconButton(
                                tooltip: 'Delete example turn',
                                onPressed: () => _deleteExample(index),
                                icon: const Icon(Icons.delete_outline),
                              ),
                            ],
                          ),
                        ),
                    ],
                  ),
                ),
                _PromptSection(
                  title: 'Custom prompts',
                  action: IconButton(
                    tooltip: 'Add custom prompt',
                    onPressed: _addCustomPrompt,
                    icon: const Icon(Icons.add),
                  ),
                  child: _customModules.isEmpty
                      ? const Align(
                          alignment: Alignment.centerLeft,
                          child: Text('No custom prompts.'),
                        )
                      : ReorderableListView.builder(
                          shrinkWrap: true,
                          physics: const NeverScrollableScrollPhysics(),
                          buildDefaultDragHandles: false,
                          itemCount: _customModules.length,
                          onReorderItem: _reorderCustomPrompts,
                          itemBuilder: (context, index) {
                            final module = _customModules[index];
                            return ListTile(
                              key: ValueKey(module.id),
                              contentPadding: EdgeInsets.zero,
                              leading: Switch(
                                value: module.enabled,
                                onChanged: (enabled) => _updateCustomPrompt(
                                  module,
                                  name: module.name,
                                  content: module.content,
                                  enabled: enabled,
                                ),
                              ),
                              title: Text(module.name),
                              subtitle: Text(
                                module.content.isEmpty
                                    ? 'Empty prompt'
                                    : module.content,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                              ),
                              trailing: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  IconButton(
                                    tooltip: 'Edit',
                                    onPressed: () => _editCustomPrompt(module),
                                    icon: const Icon(Icons.edit_outlined),
                                  ),
                                  IconButton(
                                    tooltip: 'Delete',
                                    onPressed: () =>
                                        _deleteCustomPrompt(module),
                                    icon: const Icon(Icons.delete_outline),
                                  ),
                                  ReorderableDragStartListener(
                                    index: index,
                                    child: const Padding(
                                      padding: EdgeInsets.all(12),
                                      child: Icon(Icons.drag_handle),
                                    ),
                                  ),
                                ],
                              ),
                            );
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
}

class PromptPreviewPage extends StatelessWidget {
  const PromptPreviewPage({
    required this.core,
    required this.conversationId,
    required this.currentUserInput,
    super.key,
  });

  final KeveraCore core;
  final String conversationId;
  final String currentUserInput;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Prompt preview')),
      body: FutureBuilder<PromptInspectionView>(
        future: core.previewPrompt(
          conversationId: conversationId,
          currentUserInput: currentUserInput,
        ),
        builder: (context, snapshot) {
          if (snapshot.connectionState != ConnectionState.done) {
            return const Center(child: CircularProgressIndicator());
          }
          if (snapshot.hasError) {
            return const Center(child: Text('Could not build prompt preview.'));
          }
          final entries = snapshot.data!.entries;
          return PromptPreviewEntriesView(entries: entries);
        },
      ),
    );
  }
}

class PromptPreviewEntriesView extends StatelessWidget {
  const PromptPreviewEntriesView({required this.entries, super.key});

  final List<PromptInspectionEntryView> entries;

  @override
  Widget build(BuildContext context) {
    if (entries.isEmpty) {
      return const Center(child: Text('The canonical prompt is empty.'));
    }
    return ListView.separated(
      padding: const EdgeInsets.all(16),
      itemCount: entries.length,
      separatorBuilder: (context, index) => const SizedBox(height: 12),
      itemBuilder: (context, index) {
        final entry = entries[index];
        return Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    Chip(label: Text(_roleLabel(entry.role))),
                    Chip(label: Text(_sourceLabel(entry))),
                  ],
                ),
                const SizedBox(height: 8),
                SelectableText(entry.content),
              ],
            ),
          ),
        );
      },
    );
  }

  static String _roleLabel(PromptMessageRoleView role) => switch (role) {
    PromptMessageRoleView.system => 'System',
    PromptMessageRoleView.user => 'User',
    PromptMessageRoleView.assistant => 'Assistant',
  };

  static String _sourceLabel(PromptInspectionEntryView entry) {
    final source = switch (entry.source) {
      'system' => 'System',
      'character' => 'Character',
      'persona' => 'Persona',
      'scenario' => 'Scenario',
      'custom' => 'Custom prompt',
      'example_dialogue' => 'Example dialogue',
      'conversation' => 'Conversation',
      'current_user' => 'Current user',
      _ => entry.source,
    };
    return entry.sourceName == null ? source : '$source · ${entry.sourceName}';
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

class _CustomPromptEdit {
  const _CustomPromptEdit({required this.name, required this.content});

  final String name;
  final String content;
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

  @override
  void initState() {
    super.initState();
    _name = TextEditingController(text: widget.module?.name ?? 'New prompt');
    _content = TextEditingController(text: widget.module?.content ?? '');
  }

  @override
  void dispose() {
    _name.dispose();
    _content.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text(
        widget.module == null ? 'Add custom prompt' : 'Edit custom prompt',
      ),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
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
            TextField(
              controller: _content,
              minLines: 4,
              maxLines: 10,
              decoration: const InputDecoration(
                labelText: 'Prompt',
                alignLabelWithHint: true,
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
          onPressed: _name.text.trim().isEmpty
              ? null
              : () => Navigator.pop(
                  context,
                  _CustomPromptEdit(
                    name: _name.text.trim(),
                    content: _content.text,
                  ),
                ),
          child: const Text('Save'),
        ),
      ],
    );
  }
}
