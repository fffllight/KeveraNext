import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:kevera_next/moments/moment_repository.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/mcp_servers_page.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class MomentSettingsPage extends StatefulWidget {
  const MomentSettingsPage({
    super.key,
    required this.repository,
    this.credentialStore,
  });

  final MomentRepository repository;
  final ProviderCredentialStore? credentialStore;

  @override
  State<MomentSettingsPage> createState() => _MomentSettingsPageState();
}

class _MomentSettingsPageState extends State<MomentSettingsPage> {
  bool _loading = true;
  bool _saving = false;
  bool _settingsLoaded = false;

  late TextEditingController _nameController;
  late TextEditingController _postPromptController;
  late TextEditingController _commentPromptController;
  late TextEditingController _replyPromptController;
  late TextEditingController _outreachPromptController;
  late TextEditingController _imageArgumentsController;

  // Preset selection state
  bool _useCustomPreset = false;
  List<ProviderProfileView> _profiles = [];
  String? _selectedProfileId;

  bool _useImageTool = false;
  bool _loadingImageTools = false;
  List<McpServerView> _mcpServers = [];
  List<McpToolView> _mcpTools = [];
  String? _selectedMcpServerId;
  String? _selectedMcpToolName;
  int _imageToolsEpoch = 0;

  int _concurrency = 2;
  bool _autoReply = true;
  bool _staggerEnabled = true;
  bool _pullToPost = false;
  String _banterLevel = 'normal';

  @override
  void initState() {
    super.initState();
    _nameController = TextEditingController();
    _postPromptController = TextEditingController();
    _commentPromptController = TextEditingController();
    _replyPromptController = TextEditingController();
    _outreachPromptController = TextEditingController();
    _imageArgumentsController = TextEditingController(
      text: const JsonEncoder.withIndent('  ')
          .convert({'prompt': '{{prompt}}'}),
    );

    _loadSettings();
  }

  @override
  void dispose() {
    _nameController.dispose();
    _postPromptController.dispose();
    _commentPromptController.dispose();
    _replyPromptController.dispose();
    _outreachPromptController.dispose();
    _imageArgumentsController.dispose();
    super.dispose();
  }

  Future<void> _loadSettings() async {
    setState(() {
      _loading = true;
      _settingsLoaded = false;
    });
    try {
      final s = await widget.repository.core.getMomentSettings();
      if (!mounted) return;
      _nameController.text = s.userDisplayName;
      _postPromptController.text = s.postPrompt;
      _commentPromptController.text = s.commentPrompt;
      _replyPromptController.text = s.replyPrompt;
      _outreachPromptController.text = s.outreachPrompt;
      _concurrency = s.concurrency;
      _autoReply = s.autoReply;
      _staggerEnabled = s.staggerEnabled;
      _pullToPost = s.pullToPost;
      _banterLevel = s.banterLevel;

      final profiles = await widget.repository.core.listProviderProfiles();
      _profiles = profiles;
      _mcpServers = await widget.repository.core.listMcpServers();
      if (!mounted) return;

      if (s.imageTool != null) {
        _useImageTool = true;
        _selectedMcpServerId = s.imageTool!.serverId;
        _selectedMcpToolName = s.imageTool!.toolName;
        _imageArgumentsController.text = const JsonEncoder.withIndent('  ')
            .convert(jsonDecode(s.imageTool!.argumentsJson));
        await _loadImageTools(
          s.imageTool!.serverId,
          preserveToolName: s.imageTool!.toolName,
          notify: false,
        );
      } else {
        _useImageTool = false;
        final connected = _mcpServers
            .where((server) => server.state == McpConnectionStateView.connected)
            .firstOrNull;
        _selectedMcpServerId = connected?.id;
        if (connected != null) {
          await _loadImageTools(connected.id, notify: false);
        }
      }

      if (s.modelPreset != null) {
        _useCustomPreset = true;
        final preset = s.modelPreset!;
        if (preset.profileId != null &&
            profiles.any((p) => p.id == preset.profileId)) {
          _selectedProfileId = preset.profileId;
        } else {
          final match = profiles.where((p) {
            final kindStr = p.kind == ProviderKindView.openAiCompatible
                ? 'openai_compatible'
                : p.kind == ProviderKindView.claude
                ? 'claude'
                : 'gemini';
            return p.model == preset.model && kindStr == preset.kind;
          }).firstOrNull;
          _selectedProfileId =
              match?.id ?? (profiles.isNotEmpty ? profiles.first.id : null);
        }
      } else {
        _useCustomPreset = false;
        final active = profiles.where((p) => p.isActive).firstOrNull;
        _selectedProfileId =
            active?.id ?? (profiles.isNotEmpty ? profiles.first.id : null);
      }
      _settingsLoaded = true;
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('加载设置失败: $e')));
      }
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _loadImageTools(
    String serverId, {
    String? preserveToolName,
    bool notify = true,
  }) async {
    final epoch = ++_imageToolsEpoch;
    if (notify && mounted) setState(() => _loadingImageTools = true);
    try {
      final tools = await widget.repository.core.listMcpServerTools(
        id: serverId,
      );
      if (!mounted ||
          epoch != _imageToolsEpoch ||
          _selectedMcpServerId != serverId) {
        return;
      }
      _mcpTools = tools;
      final wanted = preserveToolName ?? _selectedMcpToolName;
      _selectedMcpToolName = tools.any((tool) => tool.name == wanted)
          ? wanted
          : preserveToolName ?? tools.firstOrNull?.name;
      if (preserveToolName == null && _selectedMcpToolName != null) {
        final selected = tools.firstWhere(
          (tool) => tool.name == _selectedMcpToolName,
        );
        _imageArgumentsController.text = const JsonEncoder.withIndent('  ')
            .convert(jsonDecode(selected.suggestedArgumentsJson));
      }
    } on Object catch (error) {
      if (!notify) {
        rethrow;
      }
      if (mounted && epoch == _imageToolsEpoch) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('加载 MCP 工具失败: $error')));
      }
    } finally {
      if (notify && mounted && epoch == _imageToolsEpoch) {
        setState(() => _loadingImageTools = false);
      }
    }
  }

  bool _containsPromptPlaceholder(Object? value) {
    if (value is String) return value.contains('{{prompt}}');
    if (value is List) return value.any(_containsPromptPlaceholder);
    if (value is Map) {
      return value.values.any(_containsPromptPlaceholder);
    }
    return false;
  }

  Future<void> _saveSettings() async {
    if (_saving || _loading || !_settingsLoaded) return;
    setState(() => _saving = true);
    try {
      final patch = <String, dynamic>{
        'user_display_name': _nameController.text.trim(),
        'concurrency': _concurrency,
        'auto_reply': _autoReply,
        'stagger_enabled': _staggerEnabled,
        'pull_to_post': _pullToPost,
        'banter_level': _banterLevel,
        'post_prompt': _postPromptController.text,
        'comment_prompt': _commentPromptController.text,
        'reply_prompt': _replyPromptController.text,
        'outreach_prompt': _outreachPromptController.text,
      };

      final secureStore = widget.credentialStore ?? ProviderCredentialStore();
      String? nextApiKey;
      String? nextCredentialTarget;

      if (_useCustomPreset) {
        final profile = _profiles
            .where((p) => p.id == _selectedProfileId)
            .firstOrNull;
        if (profile == null) {
          throw Exception('请先选择一个供应商模型');
        }
        final apiKey =
            await secureStore.readApiKey(
              profile.providerId ?? profile.id,
              target: ProviderProfileCredentialStore.profileCredentialTarget(
                profile.kind,
                profile.baseUrl,
              ),
            ) ??
            '';
        nextApiKey = apiKey;

        final kindStr = profile.kind == ProviderKindView.openAiCompatible
            ? 'openai_compatible'
            : profile.kind == ProviderKindView.claude
            ? 'claude'
            : 'gemini';

        nextCredentialTarget =
            ProviderProfileCredentialStore.momentsCredentialTarget(
              ProviderPresetView(
                profileId: profile.id,
                kind: kindStr,
                baseUrl: profile.baseUrl.trim().isEmpty
                    ? null
                    : profile.baseUrl.trim(),
                model: profile.model,
                apiKey: '',
                allowInsecureHttp: profile.allowInsecureHttp,
              ),
            );

        patch['model_preset'] = {
          'profile_id': profile.id,
          'kind': kindStr,
          'model': profile.model,
          'base_url': profile.baseUrl.trim().isEmpty
              ? null
              : profile.baseUrl.trim(),
          'api_key': apiKey,
          'allow_insecure_http': profile.allowInsecureHttp,
        };
      } else {
        patch['model_preset'] = null;
      }

      if (_useImageTool) {
        if (_selectedMcpServerId == null || _selectedMcpToolName == null) {
          throw Exception('请先选择已连接的 MCP 图片工具');
        }
        final arguments = jsonDecode(_imageArgumentsController.text);
        if (arguments is! Map<String, dynamic>) {
          throw const FormatException('图片工具参数必须是 JSON 对象');
        }
        if (!_containsPromptPlaceholder(arguments)) {
          throw const FormatException('图片工具参数必须包含 {{prompt}}');
        }
        patch['image_tool'] = {
          'server_id': _selectedMcpServerId,
          'tool_name': _selectedMcpToolName,
          'arguments_json': jsonEncode(arguments),
        };
      } else {
        patch['image_tool'] = null;
      }

      final previousApiKey = await secureStore.getMomentsApiKey();
      final previousCredentialTarget = await secureStore
          .getMomentsApiKeyTarget();
      var credentialUpdated = false;
      try {
        await secureStore.saveMomentsApiKey(
          nextApiKey ?? '',
          target: nextCredentialTarget,
        );
        credentialUpdated = true;
        await widget.repository.core.updateMomentSettings(
          patchJson: jsonEncode(patch),
        );
      } catch (error) {
        if (credentialUpdated) {
          try {
            await secureStore.saveMomentsApiKey(
              previousApiKey ?? '',
              target: previousCredentialTarget,
            );
          } on Object catch (rollbackError) {
            throw Exception('设置保存失败，且无法恢复原凭据: $error; $rollbackError');
          }
        }
        rethrow;
      }
      await secureStore.refreshMomentsCredentials(widget.repository.core);
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(const SnackBar(content: Text('设置已保存')));
        Navigator.of(context).pop();
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('保存设置失败: $e')));
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: '朋友圈设置',
        actions: [
          KeButton(
            label: _saving ? '保存中...' : '保存',
            role: KeButtonRole.primary,
            onPressed: _saving || _loading || !_settingsLoaded
                ? null
                : _saveSettings,
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : !_settingsLoaded
          ? KeEmptyState(
              icon: Icons.error_outline,
              title: '加载设置失败',
              action: KeButton(label: '重试', onPressed: _loadSettings),
            )
          : ListView(
              padding: EdgeInsets.fromLTRB(
                16,
                MediaQuery.viewPaddingOf(context).top +
                    tokens.sizes.navHeight +
                    12,
                16,
                32,
              ),
              children: [
                KeListGroup(
                  header: '通用设置',
                  children: [
                    Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 16,
                        vertical: 8,
                      ),
                      child: TextField(
                        controller: _nameController,
                        decoration: const InputDecoration(
                          labelText: '我的朋友圈昵称',
                          border: OutlineInputBorder(),
                        ),
                      ),
                    ),
                    KeListRow(
                      title: '下拉触发发帖',
                      subtitle: '下拉朋友圈刷新时弹出快速发帖',
                      trailing: KeSwitch(
                        value: _pullToPost,
                        semanticLabel: '下拉触发发帖',
                        onChanged: (val) => setState(() => _pullToPost = val),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 16),
                KeListGroup(
                  header: '动态配图 (MCP)',
                  children: [
                    KeListRow(
                      title: '生成角色动态配图',
                      subtitle: '角色发帖文本完成后调用指定 MCP 工具；配图失败不影响动态发布',
                      trailing: KeSwitch(
                        value: _useImageTool,
                        semanticLabel: '生成角色动态配图',
                        onChanged: (value) {
                          setState(() => _useImageTool = value);
                        },
                      ),
                    ),
                    if (_useImageTool)
                      Padding(
                        padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            DropdownButtonFormField<String>(
                              initialValue:
                                  _mcpServers.any(
                                    (server) =>
                                        server.id == _selectedMcpServerId,
                                  )
                                  ? _selectedMcpServerId
                                  : null,
                              decoration: const InputDecoration(
                                labelText: 'MCP 服务器',
                                border: OutlineInputBorder(),
                              ),
                              items: _mcpServers
                                  .map(
                                    (server) => DropdownMenuItem(
                                      value: server.id,
                                      child: Text(
                                        !server.enabled
                                            ? '${server.displayName}（已禁用）'
                                            : server.state ==
                                                  McpConnectionStateView
                                                      .connected
                                            ? server.displayName
                                            : '${server.displayName}（未连接）',
                                        overflow: TextOverflow.ellipsis,
                                      ),
                                    ),
                                  )
                                  .toList(),
                              onChanged: (serverId) async {
                                if (serverId == null) return;
                                setState(() {
                                  _selectedMcpServerId = serverId;
                                  _selectedMcpToolName = null;
                                });
                                await _loadImageTools(serverId);
                              },
                            ),
                            const SizedBox(height: 12),
                            if (_loadingImageTools)
                              const Center(child: CircularProgressIndicator())
                            else if (_mcpTools.isEmpty) ...[
                              Text(
                                _selectedMcpToolName == null
                                    ? '该服务器当前没有可用工具，请先连接 MCP 服务器。'
                                    : '已配置工具：$_selectedMcpToolName（服务器当前未连接）',
                                style: tokens.typography.subheadline.copyWith(
                                  color: tokens.colors.textSecondary,
                                ),
                              ),
                              if (_selectedMcpToolName != null) ...[
                                const SizedBox(height: 12),
                                TextField(
                                  controller: _imageArgumentsController,
                                  minLines: 4,
                                  maxLines: 10,
                                  autocorrect: false,
                                  decoration: const InputDecoration(
                                    labelText: '工具参数 JSON',
                                    helperText:
                                        '必须包含 {{prompt}}；可选使用 {{seed}}。',
                                    border: OutlineInputBorder(),
                                  ),
                                ),
                              ],
                              const SizedBox(height: 8),
                              KeButton(
                                label: '前往 MCP 管理',
                                role: KeButtonRole.secondary,
                                onPressed: () async {
                                  await Navigator.of(context).push(
                                    MaterialPageRoute(
                                      builder: (_) => McpServersPage(
                                        core: widget.repository.core,
                                      ),
                                    ),
                                  );
                                  await _loadSettings();
                                },
                              ),
                            ] else ...[
                              DropdownButtonFormField<String>(
                                initialValue:
                                    _mcpTools.any(
                                      (tool) =>
                                          tool.name == _selectedMcpToolName,
                                    )
                                    ? _selectedMcpToolName
                                    : null,
                                decoration: const InputDecoration(
                                  labelText: '图片工具',
                                  border: OutlineInputBorder(),
                                ),
                                items: _mcpTools
                                    .map(
                                      (tool) => DropdownMenuItem(
                                        value: tool.name,
                                        child: Text(
                                          tool.name,
                                          overflow: TextOverflow.ellipsis,
                                        ),
                                      ),
                                    )
                                    .toList(),
                                onChanged: (toolName) {
                                  if (toolName == null) return;
                                  final tool = _mcpTools.firstWhere(
                                    (item) => item.name == toolName,
                                  );
                                  setState(() {
                                    _selectedMcpToolName = toolName;
                                    _imageArgumentsController.text =
                                        const JsonEncoder.withIndent('  ')
                                            .convert(
                                              jsonDecode(
                                                tool.suggestedArgumentsJson,
                                              ),
                                            );
                                  });
                                },
                              ),
                              const SizedBox(height: 12),
                              TextField(
                                controller: _imageArgumentsController,
                                minLines: 4,
                                maxLines: 10,
                                autocorrect: false,
                                decoration: const InputDecoration(
                                  labelText: '工具参数 JSON',
                                  helperText: '必须包含 {{prompt}}；可选使用 {{seed}}。',
                                  border: OutlineInputBorder(),
                                ),
                              ),
                            ],
                          ],
                        ),
                      ),
                  ],
                ),
                const SizedBox(height: 16),
                KeListGroup(
                  header: '调度与互动',
                  children: [
                    KeListRow(
                      title: '自动回复互动',
                      subtitle: '收到你的评论时角色自动排期回复',
                      trailing: KeSwitch(
                        value: _autoReply,
                        semanticLabel: '自动回复互动',
                        onChanged: (val) => setState(() => _autoReply = val),
                      ),
                    ),
                    KeListRow(
                      title: '真实时间错峰 (Stagger)',
                      subtitle: '观众评论随机错峰(4~16分钟)，模拟真实社交',
                      trailing: KeSwitch(
                        value: _staggerEnabled,
                        semanticLabel: '真实时间错峰',
                        onChanged: (val) =>
                            setState(() => _staggerEnabled = val),
                      ),
                    ),
                    Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 16,
                        vertical: 8,
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            '角色互评活跃度 (Banter Level):',
                            style: tokens.typography.subheadline,
                          ),
                          const SizedBox(height: 8),
                          InputDecorator(
                            decoration: const InputDecoration(
                              border: OutlineInputBorder(),
                            ),
                            child: DropdownButtonHideUnderline(
                              child: DropdownButton<String>(
                                value: _banterLevel,
                                isDense: true,
                                items: const [
                                  DropdownMenuItem(
                                    value: 'off',
                                    child: Text('关闭 (Off) - 不自动互评'),
                                  ),
                                  DropdownMenuItem(
                                    value: 'normal',
                                    child: Text('正常 (Normal) - 适度互动'),
                                  ),
                                  DropdownMenuItem(
                                    value: 'lively',
                                    child: Text('活跃 (Lively) - 频繁讨论'),
                                  ),
                                ],
                                onChanged: (val) {
                                  if (val != null) {
                                    setState(() => _banterLevel = val);
                                  }
                                },
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                    Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 16,
                        vertical: 8,
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              Text(
                                '并发限制 (Concurrency):',
                                style: tokens.typography.subheadline,
                              ),
                              const Spacer(),
                              Text(
                                '$_concurrency',
                                style: tokens.typography.headline,
                              ),
                            ],
                          ),
                          Slider(
                            value: _concurrency.toDouble(),
                            min: 1,
                            max: 6,
                            divisions: 5,
                            label: '$_concurrency',
                            onChanged: (v) {
                              setState(() => _concurrency = v.round());
                            },
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 16),
                KeListGroup(
                  header: '独立模型预设 (Preset)',
                  children: [
                    KeListRow(
                      title: '使用独立模型配置',
                      subtitle: '开启后不复用对话主模型，独立选择已配置的供应商模型',
                      trailing: KeSwitch(
                        value: _useCustomPreset,
                        semanticLabel: '使用独立模型配置',
                        onChanged: (val) {
                          setState(() {
                            _useCustomPreset = val;
                            if (val &&
                                _selectedProfileId == null &&
                                _profiles.isNotEmpty) {
                              _selectedProfileId =
                                  _profiles
                                      .where((p) => p.isActive)
                                      .firstOrNull
                                      ?.id ??
                                  _profiles.first.id;
                            }
                          });
                        },
                      ),
                    ),
                    if (_useCustomPreset) ...[
                      if (_profiles.isEmpty) ...[
                        Padding(
                          padding: const EdgeInsets.all(16),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                '暂无已配置的供应商模型，请先前往添加。',
                                style: tokens.typography.subheadline.copyWith(
                                  color: tokens.colors.textSecondary,
                                ),
                              ),
                              const SizedBox(height: 12),
                              KeButton(
                                label: '前往供应商管理',
                                role: KeButtonRole.secondary,
                                onPressed: () async {
                                  await Navigator.of(context).push(
                                    MaterialPageRoute(
                                      builder: (_) => ProviderProfilesPage(
                                        core: widget.repository.core,
                                        credentialStore:
                                            widget.credentialStore ??
                                            ProviderCredentialStore(),
                                      ),
                                    ),
                                  );
                                  await _loadSettings();
                                },
                              ),
                            ],
                          ),
                        ),
                      ] else ...[
                        Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 16,
                            vertical: 8,
                          ),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                '选择供应商模型:',
                                style: tokens.typography.subheadline,
                              ),
                              const SizedBox(height: 8),
                              InputDecorator(
                                decoration: const InputDecoration(
                                  border: OutlineInputBorder(),
                                  contentPadding: EdgeInsets.symmetric(
                                    horizontal: 12,
                                    vertical: 8,
                                  ),
                                ),
                                child: DropdownButtonHideUnderline(
                                  child: DropdownButton<String>(
                                    value:
                                        _selectedProfileId != null &&
                                            _profiles.any(
                                              (p) => p.id == _selectedProfileId,
                                            )
                                        ? _selectedProfileId
                                        : _profiles.first.id,
                                    isExpanded: true,
                                    isDense: true,
                                    items: _profiles.map((p) {
                                      final kindLabel =
                                          p.kind ==
                                              ProviderKindView.openAiCompatible
                                          ? 'OpenAI'
                                          : 'Gemini';
                                      return DropdownMenuItem<String>(
                                        value: p.id,
                                        child: Text(
                                          '${p.displayName} ($kindLabel · ${p.model})',
                                          overflow: TextOverflow.ellipsis,
                                        ),
                                      );
                                    }).toList(),
                                    onChanged: (val) {
                                      if (val != null) {
                                        setState(
                                          () => _selectedProfileId = val,
                                        );
                                      }
                                    },
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                        () {
                          final selected = _profiles
                              .where((p) => p.id == _selectedProfileId)
                              .firstOrNull;
                          if (selected == null) return const SizedBox.shrink();
                          return Column(
                            children: [
                              KeListRow(
                                title: '模型名称',
                                subtitle: selected.model,
                              ),
                              KeListRow(
                                title: '协议类型',
                                subtitle:
                                    selected.kind ==
                                        ProviderKindView.openAiCompatible
                                    ? 'OpenAI Compatible'
                                    : 'Google Gemini',
                              ),
                              if (selected.baseUrl.isNotEmpty)
                                KeListRow(
                                  title: '接口地址',
                                  subtitle: selected.baseUrl,
                                ),
                            ],
                          );
                        }(),
                      ],
                    ],
                  ],
                ),
                const SizedBox(height: 16),
                KeListGroup(
                  header: '提示词模板 (Prompt Templates)',
                  children: [
                    Padding(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        children: [
                          TextField(
                            controller: _postPromptController,
                            maxLines: 4,
                            decoration: const InputDecoration(
                              labelText: '发帖提示词 (Post)',
                              border: OutlineInputBorder(),
                            ),
                          ),
                          const SizedBox(height: 12),
                          TextField(
                            controller: _commentPromptController,
                            maxLines: 4,
                            decoration: const InputDecoration(
                              labelText: '评论提示词 (Comment)',
                              border: OutlineInputBorder(),
                            ),
                          ),
                          const SizedBox(height: 12),
                          TextField(
                            controller: _replyPromptController,
                            maxLines: 4,
                            decoration: const InputDecoration(
                              labelText: '回复提示词 (Reply)',
                              border: OutlineInputBorder(),
                            ),
                          ),
                          const SizedBox(height: 12),
                          TextField(
                            controller: _outreachPromptController,
                            maxLines: 4,
                            decoration: const InputDecoration(
                              labelText: '私聊搭话提示词 (Outreach)',
                              border: OutlineInputBorder(),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              ],
            ),
    );
  }
}
