import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/settings_icon.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/model_tasks.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

class ModelTasksPage extends StatefulWidget {
  const ModelTasksPage({
    super.key,
    required this.core,
    required this.credentialStore,
  });
  final KeveraCore core;
  final ProviderProfileCredentialStore credentialStore;
  @override
  State<ModelTasksPage> createState() => _ModelTasksPageState();
}

class _ModelTasksPageState extends State<ModelTasksPage> {
  final Map<ModelTask, ModelTaskSettings> _settings = {};
  List<ProviderProfileView> _profiles = [];
  bool _busy = true;
  bool _summaryEnabled = false;
  String? _error;
  String _label(ModelTask task) => switch (task) {
    ModelTask.chat => context.l10n.modelTaskChat,
    ModelTask.title => context.l10n.modelTaskTitle,
    ModelTask.suggestions => context.l10n.modelTaskSuggestions,
    ModelTask.sceneState => context.l10n.modelTaskSceneState,
    ModelTask.contextSummary => context.l10n.contextSummary,
  };
  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final enabled = await widget.core.getContextSummaryEnabled();
      final profiles = await widget.core.listProviderProfiles();
      final settings = <ModelTask, ModelTaskSettings>{};
      for (final task in ModelTask.values) {
        settings[task] = await widget.core.getModelTaskSettings(task: task);
      }
      if (!mounted) return;
      setState(() {
        _summaryEnabled = enabled;
        _profiles = profiles;
        _settings.addAll(settings);
        _busy = false;
      });
    } on Object catch (e) {
      _failed(e);
    }
  }

  void _failed(Object e) {
    if (mounted) {
      setState(() {
        _busy = false;
        _error = e is CoreError
            ? coreErrorMessage(context.l10n, e)
            : context.l10n.modelSettingsLoadFailed;
      });
    }
  }

  Future<void> _select(ModelTask task) async {
    final current = _settings[task]!;
    final id = await showKeSheet<String>(
      context: context,
      builder: (context) => _TaskModelPicker(
        profiles: _profiles,
        selected: current.modelId,
        emptyLabel: task == ModelTask.chat
            ? null
            : (task == ModelTask.sceneState || task == ModelTask.contextSummary)
            ? context.l10n.followChatModel
            : context.l10n.off,
      ),
    );
    if (id == null || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      if (task == ModelTask.chat) {
        await widget.credentialStore.activate(
          widget.core,
          _profiles.firstWhere((p) => p.id == id),
        );
      } else {
        await widget.core.saveModelTaskSettings(
          settings: ModelTaskSettings(
            task: task,
            modelId: id.isEmpty ? null : id,
            prompt: current.prompt,
          ),
        );
      }
      await _load();
    } on Object catch (e) {
      _failed(e);
    }
  }

  Future<void> _editPrompt(ModelTask task) async {
    final current = _settings[task]!;
    final preset = await defaultTaskPrompt(task: task);
    if (!mounted) return;
    final prompt = await Navigator.of(context).push<String>(
      MaterialPageRoute(
        builder: (_) => _TaskPromptEditor(
          title: _label(task),
          prompt: current.prompt,
          preset: preset,
        ),
      ),
    );
    if (prompt == null || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.core.saveModelTaskSettings(
        settings: ModelTaskSettings(
          task: task,
          modelId: current.modelId,
          prompt: prompt,
        ),
      );
      await _load();
    } on Object catch (e) {
      _failed(e);
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: KeAppBar(title: context.l10n.modelSettings),
    body: _settings.isEmpty && _busy
        ? const Center(child: KeActivityIndicator())
        : ListView(
            children: [
              if (_error != null)
                Padding(
                  padding: const EdgeInsets.all(16),
                  child: Text(
                    _error!,
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.error,
                    ),
                  ),
                ),
              for (final task in ModelTask.values)
                if (_settings[task] case final settings?)
                  KeListGroup(
                    header: _label(task),
                    children: [
                      if (task == ModelTask.contextSummary)
                        KeListRow(
                          leading: SettingsIcon(
                            LucideIcons.fileText,
                            enabled: !_busy,
                          ),
                          title: context.l10n.contextSummary,
                          subtitle: context.l10n.contextSummaryExplanation,
                          trailing: KeSwitch(
                            semanticLabel: context.l10n.contextSummary,
                            value: _summaryEnabled,
                            onChanged: _busy
                                ? null
                                : (enabled) async {
                                    setState(() => _busy = true);
                                    try {
                                      await widget.core
                                          .setContextSummaryEnabled(
                                            enabled: enabled,
                                          );
                                      await _load();
                                    } on Object catch (e) {
                                      _failed(e);
                                    }
                                  },
                          ),
                        ),
                      KeListRow(
                        leading: SettingsIcon(LucideIcons.bot, enabled: !_busy),
                        title: context.l10n.selectModel,
                        subtitle:
                            _profiles
                                .where((p) => p.id == settings.modelId)
                                .map(
                                  (p) =>
                                      '${p.providerName ?? p.displayName} · ${p.model}',
                                )
                                .firstOrNull ??
                            (settings.modelId != null
                                ? context.l10n.modelUnavailable
                                : (task == ModelTask.sceneState ||
                                      task == ModelTask.contextSummary)
                                ? context.l10n.followChatModel
                                : task == ModelTask.chat
                                ? context.l10n.modelNotSelected
                                : context.l10n.off),
                        onTap: _busy ? null : () => _select(task),
                      ),
                      KeListRow(
                        leading: SettingsIcon(
                          LucideIcons.filePenLine,
                          enabled: !_busy,
                        ),
                        title: context.l10n.prompt,
                        subtitle: settings.prompt,
                        onTap: _busy ? null : () => _editPrompt(task),
                      ),
                    ],
                  ),
              Padding(
                padding: const EdgeInsets.all(16),
                child: Text(context.l10n.modelTasksExplanation),
              ),
            ],
          ),
  );
}

class _TaskModelPicker extends StatefulWidget {
  const _TaskModelPicker({
    required this.profiles,
    this.selected,
    this.emptyLabel,
  });
  final List<ProviderProfileView> profiles;
  final String? selected;
  final String? emptyLabel;
  @override
  State<_TaskModelPicker> createState() => _TaskModelPickerState();
}

class _TaskModelPickerState extends State<_TaskModelPicker> {
  String query = '';
  @override
  Widget build(BuildContext context) => SafeArea(
    child: SizedBox(
      height: MediaQuery.sizeOf(context).height * .65,
      child: Column(
        children: [
          Padding(
            padding: const EdgeInsets.all(16),
            child: KeTextField(
              onChanged: (v) => setState(() => query = v.toLowerCase()),
              label: context.l10n.searchProviderOrModel,
              prefixIcon: const Icon(LucideIcons.search),
            ),
          ),
          Expanded(
            child: ListView(
              children: [
                if (widget.emptyLabel != null)
                  KeListRow(
                    selected: widget.selected == null,
                    onTap: () => Navigator.pop(context, ''),
                    titleWidget: Text(widget.emptyLabel!),
                    showChevron: false,
                  ),
                for (final p in widget.profiles.where(
                  (p) => '${p.providerName} ${p.displayName} ${p.model}'
                      .toLowerCase()
                      .contains(query),
                ))
                  KeListRow(
                    selected: p.id == widget.selected,
                    trailing: p.id == widget.selected
                        ? const Icon(LucideIcons.check)
                        : null,
                    onTap: () => Navigator.pop(context, p.id),
                    titleWidget: Text(
                      '${p.favorite == true ? '★ ' : ''}${p.displayName}',
                    ),
                    subtitleWidget: Text(
                      '${p.providerName ?? ''} · ${p.model}',
                    ),
                    showChevron: false,
                  ),
                if (widget.profiles.isEmpty)
                  KeListRow(
                    titleWidget: Text(context.l10n.addModelFirst),
                    showChevron: false,
                  ),
              ],
            ),
          ),
        ],
      ),
    ),
  );
}

class _TaskPromptEditor extends StatefulWidget {
  const _TaskPromptEditor({
    required this.title,
    required this.prompt,
    required this.preset,
  });
  final String title, prompt, preset;
  @override
  State<_TaskPromptEditor> createState() => _TaskPromptEditorState();
}

class _TaskPromptEditorState extends State<_TaskPromptEditor> {
  late final _controller = TextEditingController(text: widget.prompt);
  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: KeAppBar(
      title: context.l10n.promptEditorTitle(widget.title),
      actions: [
        KeButton(
          onPressed: () => setState(() => _controller.text = widget.preset),
          role: KeButtonRole.plain,
          label: context.l10n.restorePreset,
        ),
        KeButton(
          onPressed: () {
            if (_controller.text.trim().isNotEmpty) {
              Navigator.pop(context, _controller.text);
            }
          },
          role: KeButtonRole.plain,
          label: context.l10n.save,
        ),
      ],
    ),
    body: Padding(
      padding: const EdgeInsets.all(16),
      child: KeTextField(
        controller: _controller,
        expands: true,
        maxLines: null,
        minLines: null,
        maxLength: 16000,
        textAlignVertical: TextAlignVertical.top,
        hintText: context.l10n.taskPromptHint,
      ),
    ),
  );
}
