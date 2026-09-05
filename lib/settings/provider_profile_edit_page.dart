import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_widgets.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/providers.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

ModelInput defaultModel(String kind, [String id = '', String name = '']) =>
    ModelInput(
      displayName: name,
      model: id,
      protocol: switch (kind) {
        'gemini' => 'gemini_interactions',
        'claude' => 'claude_messages',
        _ => 'openai_compatible',
      },
      customBody: '{}',
      favorite: false,
    );

Widget _field(
  TextEditingController controller,
  String label, {
  bool secret = false,
  bool multiline = false,
  String? hint,
  Widget? suffix,
  TextInputType? keyboardType,
}) => Padding(
  padding: const EdgeInsets.symmetric(vertical: 8),
  child: TextField(
    controller: controller,
    obscureText: secret,
    keyboardType: keyboardType,
    minLines: multiline ? 3 : 1,
    maxLines: multiline ? 8 : 1,
    autocorrect: false,
    enableSuggestions: false,
    decoration: InputDecoration(
      labelText: label,
      hintText: hint,
      suffixIcon: suffix,
      border: const OutlineInputBorder(),
    ),
  ),
);

void _validateJson(String raw, String label) {
  try {
    if (jsonDecode(raw.trim().isEmpty ? '{}' : raw) is! Map<String, dynamic>) {
      throw const FormatException();
    }
  } on FormatException {
    throw FormatException('$label需要有效的 JSON 对象。');
  }
}

class ProviderProfileEditPage extends StatefulWidget {
  const ProviderProfileEditPage({
    super.key,
    required this.core,
    required this.credentialStore,
    this.supplier,
  });
  final KeveraCore core;
  final ProviderProfileCredentialStore credentialStore;
  final SupplierView? supplier;
  @override
  State<ProviderProfileEditPage> createState() =>
      _ProviderProfileEditPageState();
}

class _ProviderProfileEditPageState extends State<ProviderProfileEditPage> {
  final _name = TextEditingController(),
      _url = TextEditingController(),
      _key = TextEditingController(),
      _body = TextEditingController(text: '{}'),
      _headers = TextEditingController(text: '{}');
  String _kind = 'openai_compatible';
  bool _http = false, _loading = true, _saving = false, _showKey = false;
  String? _error;
  @override
  void initState() {
    super.initState();
    final input = widget.supplier?.config;
    if (input != null) {
      _name.text = input.displayName;
      _url.text = input.baseUrl;
      _kind = input.kind;
      _http = input.allowInsecureHttp;
      _body.text = input.customBody;
    }
    _load();
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final supplier = widget.supplier;
      if (supplier != null) {
        final target = ProviderProfileCredentialStore.supplierTarget(
          supplier.config,
        );
        final key =
            await widget.credentialStore.readApiKey(
              supplier.id,
              target: target,
            ) ??
            '';
        final headers = await widget.credentialStore.readHeaders(
          'provider.${supplier.id}',
          target,
        );
        if (!mounted) return;
        _key.text = key;
        _headers.text = headers;
      }
    } catch (_) {
      if (mounted) {
        setState(() {
          _error = '无法读取安全凭据，请重试。';
        });
      }
    } finally {
      if (mounted) {
        setState(() {
          _loading = false;
        });
      }
    }
  }

  @override
  void dispose() {
    for (final controller in [_name, _url, _key, _body, _headers]) {
      controller.dispose();
    }
    super.dispose();
  }

  Future<void> _save() async {
    if (_saving) return;
    setState(() {
      _saving = true;
    });
    final input = SupplierInput(
      displayName: _name.text.trim(),
      kind: _kind,
      baseUrl: _url.text.trim(),
      allowInsecureHttp: _http,
      customBody: _body.text,
    );
    SupplierView? created, saved;
    Future<void> Function()? restoreKey, restoreHeaders;
    try {
      if (_name.text.trim().isEmpty) throw const FormatException('请输入供应商名称。');
      _validateJson(_body.text, '默认请求体');
      ProviderProfileCredentialStore.parseHeaders(_headers.text);
      final previous = widget.supplier;
      final target = ProviderProfileCredentialStore.supplierTarget(input);
      if (previous != null) {
        restoreKey = await widget.credentialStore.captureApiKeyRollback(
          previous.id,
        );
        restoreHeaders = await widget.credentialStore.captureHeadersRollback(
          'provider.${previous.id}',
        );
        await widget.credentialStore.writeApiKey(
          previous.id,
          _key.text,
          target: target,
        );
        await widget.credentialStore.writeHeaders(
          'provider.${previous.id}',
          target,
          _headers.text,
        );
        final models = await widget.core.listModels(providerId: previous.id);
        final active = models.where((m) => m.isActive).firstOrNull;
        saved = await widget.core.saveSupplier(
          id: previous.id,
          input: input,
          apiKey: _key.text,
          headers: [
            ...ProviderProfileCredentialStore.parseHeaders(_headers.text),
            if (active != null)
              ...ProviderProfileCredentialStore.parseHeaders(
                await widget.credentialStore.readHeaders(
                  'model.${active.id}',
                  target,
                ),
              ),
          ],
        );
      } else {
        created = await widget.core.saveSupplier(
          input: input,
          headers: ProviderProfileCredentialStore.parseHeaders(_headers.text),
        );
        await widget.credentialStore.writeApiKey(
          created.id,
          _key.text,
          target: target,
        );
        await widget.credentialStore.writeHeaders(
          'provider.${created.id}',
          target,
          _headers.text,
        );
      }
      saved ??= created;
      try {
        await widget.credentialStore.refreshMomentsCredentials(widget.core);
      } catch (error) {
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Text('配置已保存，但动态模型凭据刷新失败：${providerErrorMessage(error)}'),
            ),
          );
        }
      }
      if (mounted) Navigator.pop(context, saved);
    } catch (e) {
      Object? rollbackError;
      for (final restore in [restoreKey, restoreHeaders]) {
        try {
          await restore?.call();
        } catch (error) {
          rollbackError = error;
        }
      }
      if (created != null) {
        try {
          await widget.core.deleteSupplier(id: created.id);
          await widget.credentialStore.deleteApiKey(created.id);
          await widget.credentialStore.deleteHeaders('provider.${created.id}');
        } catch (error) {
          rollbackError = error;
        }
      }
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              rollbackError == null
                  ? providerErrorMessage(e)
                  : '${providerErrorMessage(e)} 凭据回滚失败，请重新检查配置。',
            ),
          ),
        );
      }
    } finally {
      if (mounted) {
        setState(() {
          _saving = false;
        });
      }
    }
  }

  Future<void> _delete() async {
    final supplier = widget.supplier;
    if (supplier == null || _saving) return;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('删除供应商？'),
        content: const Text('请先移除此供应商下的模型。删除后会清除其 API 密钥和请求头。'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('删除'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    setState(() => _saving = true);
    try {
      await widget.core.deleteSupplier(id: supplier.id);
      await widget.credentialStore.deleteApiKey(supplier.id);
      await widget.credentialStore.deleteHeaders('provider.${supplier.id}');
      if (mounted) Navigator.pop(context);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(providerErrorMessage(e))));
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: !_saving,
    child: Scaffold(
      appBar: KeAppBar(
        title: widget.supplier == null ? '添加供应商' : '供应商设置',
        actions: [
          TextButton(
            onPressed: _saving || _loading || _error != null ? null : _save,
            child: Text(_saving ? '保存中…' : '保存'),
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _error != null
          ? KeEmptyState(
              icon: Icons.lock_outline,
              title: _error!,
              action: KeButton(label: '重试', onPressed: _load),
            )
          : AbsorbPointer(
              absorbing: _saving,
              child: ListView(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 32),
                children: [
                  if (widget.supplier == null)
                    ProviderSection(
                      title: '快速开始',
                      description: '选择常用协议后填写 API 密钥，也可连接兼容该协议的自定义服务。',
                      children: [
                        Wrap(
                          spacing: 8,
                          runSpacing: 8,
                          children: [
                            for (final preset in const [
                              ('OpenAI', 'openai_compatible'),
                              ('Google Gemini', 'gemini'),
                              ('Claude', 'claude'),
                            ])
                              ActionChip(
                                label: Text(preset.$1),
                                onPressed: () => setState(() {
                                  _kind = preset.$2;
                                  _name.text = preset.$1;
                                }),
                              ),
                          ],
                        ),
                      ],
                    ),
                  ProviderSection(
                    title: '连接',
                    description: '填写 API 根地址，具体请求路径由所选模型协议决定。密钥仅保存在设备安全存储中。',
                    children: [
                      _field(_name, '供应商名称'),
                      DropdownButtonFormField<String>(
                        isExpanded: true,
                        key: ValueKey(_kind),
                        initialValue: _kind,
                        decoration: const InputDecoration(labelText: '协议类型'),
                        items: const [
                          DropdownMenuItem(
                            value: 'openai_compatible',
                            child: Text('OpenAI 兼容'),
                          ),
                          DropdownMenuItem(
                            value: 'gemini',
                            child: Text('Google Gemini'),
                          ),
                          DropdownMenuItem(
                            value: 'claude',
                            child: Text('Claude'),
                          ),
                        ],
                        onChanged: (value) => setState(() => _kind = value!),
                      ),
                      _field(
                        _url,
                        'API 根地址',
                        hint: '留空使用官方地址',
                        keyboardType: TextInputType.url,
                      ),
                      _field(
                        _key,
                        'API 密钥',
                        secret: !_showKey,
                        suffix: IconButton(
                          tooltip: _showKey ? '隐藏密钥' : '显示密钥',
                          onPressed: () => setState(() => _showKey = !_showKey),
                          icon: Icon(
                            _showKey
                                ? Icons.visibility_off_outlined
                                : Icons.visibility_outlined,
                          ),
                        ),
                      ),
                    ],
                  ),
                  ProviderSection(
                    title: '高级配置',
                    collapsible: true,
                    initiallyExpanded:
                        _http ||
                        _body.text.trim() != '{}' ||
                        _headers.text.trim() != '{}',
                    description: '默认请求体、请求头与 HTTP 连接',
                    children: [
                      SwitchListTile(
                        contentPadding: EdgeInsets.zero,
                        title: const Text('允许 HTTP 连接'),
                        subtitle: const Text('仅在自定义服务需要明文 HTTP 时启用。'),
                        value: _http,
                        onChanged: (value) => setState(() => _http = value),
                      ),
                      _field(_body, '默认请求体（JSON）', multiline: true),
                      _field(_headers, '请求头（JSON）', multiline: true),
                      const Text('模型级配置覆盖供应商默认值。请求头值必须为字符串，保存在安全存储中。'),
                    ],
                  ),
                  if (widget.supplier != null)
                    Padding(
                      padding: const EdgeInsets.only(top: 16),
                      child: TextButton.icon(
                        style: TextButton.styleFrom(
                          foregroundColor: Theme.of(context).colorScheme.error,
                        ),
                        onPressed: _delete,
                        icon: const Icon(Icons.delete_outline),
                        label: const Text('删除供应商'),
                      ),
                    ),
                ],
              ),
            ),
    ),
  );
}

class ModelEditPage extends StatefulWidget {
  const ModelEditPage({
    super.key,
    required this.core,
    required this.credentials,
    required this.provider,
    this.model,
    this.copy = false,
  });
  final KeveraCore core;
  final ProviderProfileCredentialStore credentials;
  final SupplierView provider;
  final ModelView? model;
  final bool copy;
  @override
  State<ModelEditPage> createState() => _ModelEditPageState();
}

class _ModelEditPageState extends State<ModelEditPage> {
  final _name = TextEditingController(),
      _id = TextEditingController(),
      _window = TextEditingController(),
      _reserve = TextEditingController(),
      _body = TextEditingController(text: '{}'),
      _headers = TextEditingController(text: '{}');
  late String _protocol;
  String? _effort;
  bool? _vision, _tools, _reasoning;
  bool _favorite = false, _busy = false, _loading = true;
  String? _error, _result;
  String? _testId;
  String get _target =>
      ProviderProfileCredentialStore.supplierTarget(widget.provider.config);
  List<String> get _protocols => switch (widget.provider.config.kind) {
    'gemini' => ['gemini_interactions', 'gemini_generate_content'],
    'claude' => ['claude_messages'],
    _ => ['openai_compatible', 'openai_responses'],
  };
  @override
  void initState() {
    super.initState();
    final input =
        widget.model?.config ?? defaultModel(widget.provider.config.kind);
    _name.text = input.displayName;
    _id.text = input.model;
    _protocol = input.protocol;
    _window.text = input.contextWindowTokens?.toString() ?? '';
    _reserve.text = input.responseReserveTokens?.toString() ?? '';
    _body.text = input.customBody;
    _effort = input.reasoningEffort;
    _vision = input.vision;
    _tools = input.tools;
    _reasoning = input.reasoning;
    _favorite = input.favorite;
    _load();
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      if (widget.model != null) {
        final headers = await widget.credentials.readHeaders(
          'model.${widget.model!.id}',
          _target,
        );
        if (!mounted) return;
        _headers.text = headers;
      }
    } catch (_) {
      if (mounted) {
        setState(() {
          _error = '无法读取模型请求头，请重试。';
        });
      }
    } finally {
      if (mounted) {
        setState(() {
          _loading = false;
        });
      }
    }
  }

  @override
  void dispose() {
    unawaited(_cancelTest());
    for (final controller in [_name, _id, _window, _reserve, _body, _headers]) {
      controller.dispose();
    }
    super.dispose();
  }

  BigInt? _tokens(String value) {
    if (value.trim().isEmpty) return null;
    final result = BigInt.tryParse(value.trim());
    if (result == null || result.isNegative) {
      throw const FormatException('Token 限制必须填写整数。');
    }
    return result;
  }

  ModelInput _input() {
    if (_id.text.trim().isEmpty) throw const FormatException('请输入模型 ID。');
    _validateJson(_body.text, '模型请求体');
    return ModelInput(
      displayName: _name.text.trim().isEmpty
          ? _id.text.trim()
          : _name.text.trim(),
      model: _id.text.trim(),
      protocol: _protocol,
      contextWindowTokens: _tokens(_window.text),
      responseReserveTokens: _tokens(_reserve.text),
      reasoningEffort: _effort,
      customBody: _body.text,
      vision: _vision,
      tools: _tools,
      reasoning: _reasoning,
      favorite: _favorite,
    );
  }

  Future<List<RequestHeader>> _requestHeaders() async => [
    ...ProviderProfileCredentialStore.parseHeaders(
      await widget.credentials.readHeaders(
        'provider.${widget.provider.id}',
        _target,
      ),
    ),
    ...ProviderProfileCredentialStore.parseHeaders(_headers.text),
  ];
  Future<void> _cancelTest() async {
    final id = _testId;
    if (id != null) {
      try {
        await widget.core.cancelModelTest(id: id);
      } catch (error) {
        if (mounted) {
          setState(() {
            _result = providerErrorMessage(error);
          });
        }
      }
    }
  }

  Future<void> _test() async {
    setState(() {
      _busy = true;
      _result = null;
    });
    try {
      final input = _input();
      final key = await widget.credentials.readApiKey(
        widget.provider.id,
        target: _target,
      );
      final headers = await _requestHeaders();
      if (!mounted) return;
      setState(() {
        _testId = 'editor-$hashCode-${DateTime.now().microsecondsSinceEpoch}';
      });
      final result = await widget.core.testModel(
        testId: _testId,
        provider: widget.provider.config,
        model: input,
        apiKey: key ?? '',
        headers: headers,
      );
      if (mounted) {
        setState(() {
          _result = result.ok
              ? '连接成功 · ${result.latencyMs} ms'
              : result.message;
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _result = providerErrorMessage(e);
        });
      }
    } finally {
      _testId = null;
      if (mounted) {
        setState(() {
          _busy = false;
        });
      }
    }
  }

  Future<void> _save() async {
    setState(() {
      _busy = true;
    });
    ModelView? created;
    Future<void> Function()? restoreHeaders;
    try {
      ProviderProfileCredentialStore.parseHeaders(_headers.text);
      final id = widget.copy ? null : widget.model?.id;
      if (id != null) {
        restoreHeaders = await widget.credentials.captureHeadersRollback(
          'model.$id',
        );
        await widget.credentials.writeHeaders(
          'model.$id',
          _target,
          _headers.text,
        );
        await widget.core.saveModel(
          providerId: widget.provider.id,
          id: id,
          input: _input(),
          apiKey: await widget.credentials.readApiKey(
            widget.provider.id,
            target: _target,
          ),
          headers: await _requestHeaders(),
        );
      } else {
        created = await widget.core.saveModel(
          providerId: widget.provider.id,
          input: _input(),
          headers: await _requestHeaders(),
        );
        await widget.credentials.writeHeaders(
          'model.${created.id}',
          _target,
          _headers.text,
        );
      }
      try {
        await widget.credentials.refreshMomentsCredentials(widget.core);
      } catch (error) {
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Text('配置已保存，但动态模型凭据刷新失败：${providerErrorMessage(error)}'),
            ),
          );
        }
      }
      if (mounted) Navigator.pop(context);
    } catch (e) {
      Object? rollbackError;
      try {
        await restoreHeaders?.call();
      } catch (error) {
        rollbackError = error;
      }
      if (created != null) {
        try {
          await widget.core.deleteModels(ids: [created.id]);
          await widget.credentials.deleteHeaders('model.${created.id}');
        } catch (error) {
          rollbackError = error;
        }
      }
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              rollbackError == null
                  ? providerErrorMessage(e)
                  : '${providerErrorMessage(e)} 凭据回滚失败，请重新检查配置。',
            ),
          ),
        );
      }
    } finally {
      if (mounted) {
        setState(() {
          _busy = false;
        });
      }
    }
  }

  Widget _capability(String title, bool? value, ValueChanged<bool?> update) =>
      DropdownButtonFormField<String>(
        isExpanded: true,
        initialValue: value == null
            ? 'auto'
            : value
            ? 'yes'
            : 'no',
        decoration: InputDecoration(labelText: title),
        items: const [
          DropdownMenuItem(value: 'auto', child: Text('Unspecified')),
          DropdownMenuItem(value: 'yes', child: Text('Enabled')),
          DropdownMenuItem(value: 'no', child: Text('Disabled')),
        ],
        onChanged: (value) => setState(() {
          update(value == 'auto' ? null : value == 'yes');
        }),
      );
  @override
  Widget build(BuildContext context) => PopScope(
    canPop: !_busy || _testId != null,
    child: Scaffold(
      appBar: KeAppBar(
        title: widget.copy
            ? '复制模型'
            : widget.model == null
            ? '添加模型'
            : '模型设置',
        actions: [
          if (_testId != null)
            TextButton(onPressed: _cancelTest, child: const Text('取消测试')),
          TextButton(
            onPressed: _busy || _loading || _error != null ? null : _save,
            child: const Text('保存'),
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _error != null
          ? KeEmptyState(
              icon: Icons.error_outline,
              title: _error!,
              action: KeButton(label: '重试', onPressed: _load),
            )
          : AbsorbPointer(
              absorbing: _busy,
              child: ListView(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 32),
                children: [
                  ProviderSection(
                    title: '模型',
                    description: '显示名称留空时使用模型 ID。不同参数组合可通过复制模型分别保存。',
                    children: [
                      _field(_id, '模型 ID', hint: '供应商提供的模型标识'),
                      _field(_name, '显示名称'),
                      DropdownButtonFormField<String>(
                        isExpanded: true,
                        initialValue: _protocol,
                        decoration: const InputDecoration(labelText: 'API 协议'),
                        items: [
                          for (final protocol in _protocols)
                            DropdownMenuItem(
                              value: protocol,
                              child: Text(
                                providerProtocolLabel(protocol),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ),
                        ],
                        onChanged: (value) =>
                            setState(() => _protocol = value!),
                      ),
                      SwitchListTile(
                        contentPadding: EdgeInsets.zero,
                        title: const Text('收藏模型'),
                        value: _favorite,
                        onChanged: (value) => setState(() => _favorite = value),
                      ),
                    ],
                  ),
                  ProviderSection(
                    title: '连接测试',
                    description: '使用当前填写的配置发送简短测试请求，无需先保存。',
                    children: [
                      KeButton(
                        label: _busy ? '处理中…' : '测试连接',
                        onPressed: _test,
                      ),
                      if (_result != null)
                        Padding(
                          padding: const EdgeInsets.only(top: 12),
                          child: SelectableText(_result!),
                        ),
                    ],
                  ),
                  ProviderSection(
                    title: '模型能力',
                    collapsible: true,
                    initiallyExpanded:
                        _vision != null ||
                        _tools != null ||
                        _reasoning != null ||
                        _effort != null,
                    description: '图像输入、工具调用与推理',
                    children: [
                      _capability('图像输入', _vision, (v) => _vision = v),
                      _capability('工具调用', _tools, (v) => _tools = v),
                      _capability('推理能力', _reasoning, (v) => _reasoning = v),
                      DropdownButtonFormField<String>(
                        isExpanded: true,
                        initialValue: _effort ?? 'default',
                        decoration: const InputDecoration(labelText: '推理强度'),
                        items: [
                          for (final effort in [
                            'default',
                            'off',
                            'auto',
                            'minimal',
                            'low',
                            'medium',
                            'high',
                            'xhigh',
                            'max',
                          ])
                            DropdownMenuItem(
                              value: effort,
                              child: Text(
                                effort == 'default' ? '跟随模型默认值' : effort,
                              ),
                            ),
                        ],
                        onChanged: (value) => setState(
                          () => _effort = value == 'default' ? null : value,
                        ),
                      ),
                      const Padding(
                        padding: EdgeInsets.only(top: 12),
                        child: Text('按供应商实际支持情况设置；能力覆盖不会让模型获得原本不支持的能力。'),
                      ),
                    ],
                  ),
                  ProviderSection(
                    title: '上下文预算',
                    collapsible: true,
                    initiallyExpanded:
                        _window.text.isNotEmpty || _reserve.text.isNotEmpty,
                    description: '上下文窗口与回复预留 Token',
                    children: [
                      _field(
                        _window,
                        '上下文窗口 Token',
                        keyboardType: TextInputType.number,
                      ),
                      _field(
                        _reserve,
                        '回复预留 Token',
                        keyboardType: TextInputType.number,
                      ),
                      const Text('两项同时填写或同时留空。回复预留必须小于上下文窗口。'),
                    ],
                  ),
                  ProviderSection(
                    title: '请求覆盖',
                    collapsible: true,
                    initiallyExpanded:
                        _body.text.trim() != '{}' ||
                        _headers.text.trim() != '{}',
                    description: '覆盖此模型的请求参数与请求头',
                    children: [
                      _field(_body, '模型请求体（JSON）', multiline: true),
                      _field(_headers, '模型请求头（JSON）', multiline: true),
                      const Text('请求体与供应商默认值合并，同名参数以模型为准。请求头保存在设备安全存储中。'),
                    ],
                  ),
                ],
              ),
            ),
    ),
  );
}
