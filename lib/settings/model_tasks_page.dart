import 'package:kevera_next/src/rust/error.dart';
import 'package:flutter/material.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/model_tasks.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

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
  String? _error;
  static const labels = {
    ModelTask.chat: '全局默认聊天模型',
    ModelTask.title: '标题总结',
    ModelTask.suggestions: '聊天建议',
    ModelTask.sceneState: 'Scene State',
  };
  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final profiles = await widget.core.listProviderProfiles();
      final settings = <ModelTask, ModelTaskSettings>{};
      for (final task in ModelTask.values) {
        settings[task] = await widget.core.getModelTaskSettings(task: task);
      }
      if (!mounted) return;
      setState(() {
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
        _error = e is CoreError ? e.userMessage : '无法保存或加载模型设置。';
      });
    }
  }

  Future<void> _select(ModelTask task) async {
    final current = _settings[task]!;
    final id = await showModalBottomSheet<String>(
      context: context,
      isScrollControlled: true,
      showDragHandle: true,
      builder: (context) => _TaskModelPicker(
        profiles: _profiles,
        selected: current.modelId,
        emptyLabel: task == ModelTask.chat
            ? null
            : task == ModelTask.sceneState
            ? '跟随聊天模型（工具更新）'
            : '关闭',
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
          title: labels[task]!,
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
    appBar: const KeAppBar(title: '模型设置'),
    body: _settings.isEmpty && _busy
        ? const Center(child: CircularProgressIndicator())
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
                    header: labels[task],
                    children: [
                      KeListRow(
                        title: '选择模型',
                        subtitle:
                            _profiles
                                .where((p) => p.id == settings.modelId)
                                .map(
                                  (p) =>
                                      '${p.providerName ?? p.displayName} · ${p.model}',
                                )
                                .firstOrNull ??
                            (settings.modelId != null
                                ? '模型不可用，请重新选择'
                                : task == ModelTask.sceneState
                                ? '跟随聊天模型（工具更新）'
                                : task == ModelTask.chat
                                ? '尚未选择'
                                : '关闭'),
                        onTap: _busy ? null : () => _select(task),
                      ),
                      KeListRow(
                        title: '提示词',
                        subtitle: settings.prompt,
                        onTap: _busy ? null : () => _editPrompt(task),
                      ),
                    ],
                  ),
              const Padding(
                padding: EdgeInsets.all(16),
                child: Text(
                  '标题在首轮回复成功后自动生成。聊天建议在回复成功后生成，点击可依次加入草稿。Scene State 独立模型在回复后更新，保留字段锁与回复分支。全局聊天提示词与角色、会话预设一起由 Core 组装。',
                ),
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
            child: TextField(
              decoration: const InputDecoration(
                labelText: '搜索供应商或模型',
                prefixIcon: Icon(Icons.search),
              ),
              onChanged: (v) => setState(() => query = v.toLowerCase()),
            ),
          ),
          Expanded(
            child: ListView(
              children: [
                if (widget.emptyLabel != null)
                  ListTile(
                    title: Text(widget.emptyLabel!),
                    selected: widget.selected == null,
                    onTap: () => Navigator.pop(context, ''),
                  ),
                for (final p in widget.profiles.where(
                  (p) => '${p.providerName} ${p.displayName} ${p.model}'
                      .toLowerCase()
                      .contains(query),
                ))
                  ListTile(
                    title: Text(
                      '${p.favorite == true ? '★ ' : ''}${p.displayName}',
                    ),
                    subtitle: Text('${p.providerName ?? ''} · ${p.model}'),
                    selected: p.id == widget.selected,
                    trailing: p.id == widget.selected
                        ? const Icon(Icons.check)
                        : null,
                    onTap: () => Navigator.pop(context, p.id),
                  ),
                if (widget.profiles.isEmpty)
                  const ListTile(title: Text('请先在供应商设置中添加模型')),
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
      title: '${widget.title}提示词',
      actions: [
        TextButton(
          onPressed: () => setState(() => _controller.text = widget.preset),
          child: const Text('恢复预设'),
        ),
        TextButton(
          onPressed: () {
            if (_controller.text.trim().isNotEmpty) {
              Navigator.pop(context, _controller.text);
            }
          },
          child: const Text('保存'),
        ),
      ],
    ),
    body: Padding(
      padding: const EdgeInsets.all(16),
      child: TextField(
        controller: _controller,
        expands: true,
        maxLines: null,
        minLines: null,
        maxLength: 16000,
        textAlignVertical: TextAlignVertical.top,
        decoration: const InputDecoration(
          hintText: '输入提示词。对话上下文和结构化输出约束由 Core 自动附加。',
          border: OutlineInputBorder(),
        ),
      ),
    ),
  );
}
