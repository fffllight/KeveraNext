import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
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
}) => Padding(
  padding: const EdgeInsets.symmetric(vertical: 8),
  child: TextField(
    controller: controller,
    obscureText: secret,
    minLines: multiline ? 3 : 1,
    maxLines: multiline ? 8 : 1,
    autocorrect: false,
    enableSuggestions: false,
    decoration: InputDecoration(
      labelText: label,
      border: const OutlineInputBorder(),
    ),
  ),
);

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
  bool _http = false, _loading = true, _saving = false;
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
          _error = 'Could not load credentials.';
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
    SupplierView? created;
    Future<void> Function()? restoreKey, restoreHeaders;
    try {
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
        await widget.core.saveSupplier(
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
      try {
        await widget.credentialStore.refreshMomentsCredentials(widget.core);
      } catch (error) {
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Text(
                'Saved, but Moments credentials could not refresh: $error',
              ),
            ),
          );
        }
        return;
      }
      if (mounted) Navigator.pop(context);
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
                  ? '$e'
                  : '$e; rollback failed: $rollbackError',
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
    if (supplier == null) return;
    try {
      await widget.core.deleteSupplier(id: supplier.id);
      await widget.credentialStore.deleteApiKey(supplier.id);
      await widget.credentialStore.deleteHeaders('provider.${supplier.id}');
      if (mounted) Navigator.pop(context);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('$e')));
      }
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: KeAppBar(
      title: widget.supplier == null ? 'New Provider' : 'Edit Provider',
      actions: [
        TextButton(
          onPressed: _saving || _loading || _error != null ? null : _save,
          child: Text(_saving ? 'Saving…' : 'Save'),
        ),
      ],
    ),
    body: _loading
        ? const Center(child: CircularProgressIndicator())
        : _error != null
        ? KeEmptyState(
            icon: Icons.lock_outline,
            title: _error!,
            action: KeButton(label: 'Retry', onPressed: _load),
          )
        : AbsorbPointer(
            absorbing: _saving,
            child: ListView(
              padding: const EdgeInsets.all(16),
              children: [
                _field(_name, 'Provider name'),
                DropdownButtonFormField<String>(
                  initialValue: _kind,
                  decoration: const InputDecoration(
                    labelText: 'Provider protocol',
                  ),
                  items: const [
                    DropdownMenuItem(
                      value: 'openai_compatible',
                      child: Text('OpenAI Compatible'),
                    ),
                    DropdownMenuItem(value: 'gemini', child: Text('Gemini')),
                    DropdownMenuItem(value: 'claude', child: Text('Claude')),
                  ],
                  onChanged: (value) => setState(() {
                    _kind = value!;
                  }),
                ),
                _field(_url, 'API root (empty uses official endpoint)'),
                _field(_key, 'API key', secret: true),
                SwitchListTile(
                  title: const Text('Allow insecure HTTP'),
                  value: _http,
                  onChanged: (value) => setState(() {
                    _http = value;
                  }),
                ),
                _field(
                  _body,
                  'Default request body (JSON object)',
                  multiline: true,
                ),
                _field(
                  _headers,
                  'Request headers (JSON object, stored securely)',
                  multiline: true,
                ),
                if (widget.supplier != null)
                  TextButton(
                    onPressed: _delete,
                    child: const Text('Delete empty provider'),
                  ),
              ],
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
          _error = 'Could not load model headers.';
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
      throw const FormatException('Token limits must be positive integers.');
    }
    return result;
  }

  ModelInput _input() => ModelInput(
    displayName: _name.text.trim(),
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
            _result = '$error';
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
              ? 'Connection successful (${result.latencyMs} ms)'
              : result.message;
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _result = '$e';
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
              content: Text(
                'Saved, but Moments credentials could not refresh: $error',
              ),
            ),
          );
        }
        return;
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
                  ? '$e'
                  : '$e; rollback failed: $rollbackError',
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
  Widget build(BuildContext context) => Scaffold(
    appBar: KeAppBar(
      title: widget.copy
          ? 'Duplicate Model'
          : widget.model == null
          ? 'New Model'
          : 'Edit Model',
      actions: [
        if (_testId != null)
          TextButton(onPressed: _cancelTest, child: const Text('Cancel test')),
        TextButton(
          onPressed: _busy || _loading || _error != null ? null : _save,
          child: const Text('Save'),
        ),
      ],
    ),
    body: _loading
        ? const Center(child: CircularProgressIndicator())
        : _error != null
        ? KeEmptyState(
            icon: Icons.error_outline,
            title: _error!,
            action: KeButton(label: 'Retry', onPressed: _load),
          )
        : AbsorbPointer(
            absorbing: _busy,
            child: ListView(
              padding: const EdgeInsets.all(16),
              children: [
                _field(_name, 'Display name'),
                _field(_id, 'Upstream model ID'),
                DropdownButtonFormField<String>(
                  initialValue: _protocol,
                  decoration: const InputDecoration(labelText: 'API protocol'),
                  items: [
                    for (final protocol in _protocols)
                      DropdownMenuItem(value: protocol, child: Text(protocol)),
                  ],
                  onChanged: (value) => setState(() {
                    _protocol = value!;
                  }),
                ),
                _capability('Image input', _vision, (v) => _vision = v),
                _capability('Tool calling', _tools, (v) => _tools = v),
                _capability('Reasoning', _reasoning, (v) => _reasoning = v),
                DropdownButtonFormField<String>(
                  initialValue: _effort ?? 'default',
                  decoration: const InputDecoration(
                    labelText: 'Reasoning effort',
                  ),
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
                      DropdownMenuItem(value: effort, child: Text(effort)),
                  ],
                  onChanged: (value) => setState(() {
                    _effort = value == 'default' ? null : value;
                  }),
                ),
                _field(_window, 'Context window tokens'),
                _field(_reserve, 'Response reserve tokens'),
                _field(
                  _body,
                  'Model request body (JSON object)',
                  multiline: true,
                ),
                _field(
                  _headers,
                  'Model request headers (stored securely)',
                  multiline: true,
                ),
                SwitchListTile(
                  title: const Text('Favorite'),
                  value: _favorite,
                  onChanged: (value) => setState(() {
                    _favorite = value;
                  }),
                ),
                KeButton(
                  label: _busy ? 'Working…' : 'Test connection',
                  onPressed: _test,
                ),
                if (_result != null)
                  Padding(
                    padding: const EdgeInsets.all(16),
                    child: Text(_result!),
                  ),
              ],
            ),
          ),
  );
}
