import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:kevera_next/moments/moment_repository.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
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

  late TextEditingController _nameController;
  late TextEditingController _postPromptController;
  late TextEditingController _commentPromptController;
  late TextEditingController _replyPromptController;
  late TextEditingController _outreachPromptController;

  // Preset controllers
  late TextEditingController _presetKindController;
  late TextEditingController _presetModelController;
  late TextEditingController _presetBaseUrlController;
  late TextEditingController _presetApiKeyController;
  bool _useCustomPreset = false;
  bool _presetAllowInsecureHttp = false;
  bool _obscureApiKey = true;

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

    _presetKindController = TextEditingController(text: 'openai');
    _presetModelController = TextEditingController();
    _presetBaseUrlController = TextEditingController();
    _presetApiKeyController = TextEditingController();

    _loadSettings();
  }

  @override
  void dispose() {
    _nameController.dispose();
    _postPromptController.dispose();
    _commentPromptController.dispose();
    _replyPromptController.dispose();
    _outreachPromptController.dispose();
    _presetKindController.dispose();
    _presetModelController.dispose();
    _presetBaseUrlController.dispose();
    _presetApiKeyController.dispose();
    super.dispose();
  }

  Future<void> _loadSettings() async {
    setState(() => _loading = true);
    try {
      final s = await widget.repository.getSettings();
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

      final secureStore = widget.credentialStore ?? ProviderCredentialStore();
      final secureKey = await secureStore.getMomentsApiKey();

      if (s.modelPreset != null) {
        _useCustomPreset = true;
        _presetKindController.text = s.modelPreset!.kind;
        _presetModelController.text = s.modelPreset!.model;
        _presetBaseUrlController.text = s.modelPreset!.baseUrl ?? '';
        _presetApiKeyController.text = secureKey ?? s.modelPreset!.apiKey;
        _presetAllowInsecureHttp = s.modelPreset!.allowInsecureHttp;
      } else {
        _useCustomPreset = false;
        if (secureKey != null) {
          _presetApiKeyController.text = secureKey;
        }
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('加载设置失败: $e')));
      }
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _saveSettings() async {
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

      final apiKey = _presetApiKeyController.text.trim();
      final secureStore = widget.credentialStore ?? ProviderCredentialStore();

      if (_useCustomPreset) {
        await secureStore.saveMomentsApiKey(apiKey);
        widget.repository.setMomentsPresetApiKey(apiKey);
        patch['model_preset'] = {
          'kind': _presetKindController.text.trim(),
          'model': _presetModelController.text.trim(),
          'base_url': _presetBaseUrlController.text.trim().isEmpty
              ? null
              : _presetBaseUrlController.text.trim(),
          'api_key': apiKey,
          'allow_insecure_http': _presetAllowInsecureHttp,
        };
      } else {
        await secureStore.saveMomentsApiKey('');
        widget.repository.setMomentsPresetApiKey(null);
        patch['model_preset'] = null;
      }

      await widget.repository.updateSettings(jsonEncode(patch));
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
            onPressed: _saving ? null : _saveSettings,
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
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
                        onChanged: (val) => setState(() => _pullToPost = val),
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
                        onChanged: (val) => setState(() => _autoReply = val),
                      ),
                    ),
                    KeListRow(
                      title: '真实时间错峰 (Stagger)',
                      subtitle: '观众评论随机错峰(4~16分钟)，模拟真实社交',
                      trailing: KeSwitch(
                        value: _staggerEnabled,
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
                      subtitle: '开启后不复用对话主模型，独立配置专属接口',
                      trailing: KeSwitch(
                        value: _useCustomPreset,
                        onChanged: (val) =>
                            setState(() => _useCustomPreset = val),
                      ),
                    ),
                    if (_useCustomPreset) ...[
                      Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 16,
                          vertical: 6,
                        ),
                        child: InputDecorator(
                          decoration: const InputDecoration(
                            labelText: '协议类型',
                            border: OutlineInputBorder(),
                          ),
                          child: DropdownButtonHideUnderline(
                            child: DropdownButton<String>(
                              value: _presetKindController.text.isEmpty
                                  ? 'openai'
                                  : _presetKindController.text,
                              isDense: true,
                              items: const [
                                DropdownMenuItem(
                                  value: 'openai',
                                  child: Text('OpenAI Compatible'),
                                ),
                                DropdownMenuItem(
                                  value: 'gemini',
                                  child: Text('Google Gemini'),
                                ),
                              ],
                              onChanged: (val) {
                                if (val != null) {
                                  setState(
                                    () => _presetKindController.text = val,
                                  );
                                }
                              },
                            ),
                          ),
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 16,
                          vertical: 6,
                        ),
                        child: TextField(
                          controller: _presetModelController,
                          decoration: const InputDecoration(
                            labelText: '模型名称 (Model)',
                            border: OutlineInputBorder(),
                          ),
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 16,
                          vertical: 6,
                        ),
                        child: TextField(
                          controller: _presetBaseUrlController,
                          decoration: const InputDecoration(
                            labelText: 'Base URL (选填)',
                            border: OutlineInputBorder(),
                          ),
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 16,
                          vertical: 6,
                        ),
                        child: TextField(
                          controller: _presetApiKeyController,
                          obscureText: _obscureApiKey,
                          decoration: InputDecoration(
                            labelText: 'API Key',
                            border: const OutlineInputBorder(),
                            suffixIcon: IconButton(
                              icon: Icon(
                                _obscureApiKey
                                    ? Icons.visibility_off_outlined
                                    : Icons.visibility_outlined,
                              ),
                              onPressed: () {
                                setState(() {
                                  _obscureApiKey = !_obscureApiKey;
                                });
                              },
                            ),
                          ),
                        ),
                      ),
                      KeListRow(
                        title: '允许非安全 HTTP',
                        subtitle: '开启后支持 http:// 协议的自定义端点',
                        trailing: KeSwitch(
                          value: _presetAllowInsecureHttp,
                          onChanged: (val) =>
                              setState(() => _presetAllowInsecureHttp = val),
                        ),
                      ),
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
