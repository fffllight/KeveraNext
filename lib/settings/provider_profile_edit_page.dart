import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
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

void _validateJson(String raw, String label, AppLocalizations l10n) {
  try {
    if (jsonDecode(raw.trim().isEmpty ? '{}' : raw) is! Map<String, dynamic>) {
      throw const FormatException();
    }
  } on FormatException {
    throw FormatException(l10n.invalidJsonObject(label));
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
          _error = context.l10n.providerReadCredentialsFailed;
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
      if (_name.text.trim().isEmpty) {
        throw FormatException(context.l10n.providerNameRequired);
      }
      _validateJson(_body.text, context.l10n.defaultRequestBody, context.l10n);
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
              content: Text(context.l10n.providerCredentialsRefreshFailed),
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
                  ? providerErrorMessage(context.l10n, e)
                  : context.l10n.credentialRollbackFailed,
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
        title: Text(context.l10n.deleteProviderQuestion),
        content: Text(context.l10n.deleteProviderDescription),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: Text(context.l10n.cancel),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(context.l10n.delete),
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
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(providerErrorMessage(context.l10n, e))),
        );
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
        title: widget.supplier == null
            ? context.l10n.addProvider
            : context.l10n.providerSettings,
        actions: [
          TextButton(
            onPressed: _saving || _loading || _error != null ? null : _save,
            child: Text(_saving ? context.l10n.saving : context.l10n.save),
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _error != null
          ? KeEmptyState(
              icon: Icons.lock_outline,
              title: _error!,
              action: KeButton(label: context.l10n.retry, onPressed: _load),
            )
          : AbsorbPointer(
              absorbing: _saving,
              child: ListView(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 32),
                children: [
                  if (widget.supplier == null)
                    ProviderSection(
                      title: context.l10n.quickStart,
                      description: context.l10n.quickStartDescription,
                      children: [
                        Wrap(
                          spacing: 8,
                          runSpacing: 8,
                          children: [
                            for (final preset in [
                              (context.l10n.openAi, 'openai_compatible'),
                              (context.l10n.googleGemini, 'gemini'),
                              (context.l10n.claude, 'claude'),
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
                    title: context.l10n.connection,
                    description: context.l10n.connectionDescription,
                    children: [
                      _field(_name, context.l10n.providerName),
                      DropdownButtonFormField<String>(
                        isExpanded: true,
                        key: ValueKey(_kind),
                        initialValue: _kind,
                        decoration: InputDecoration(
                          labelText: context.l10n.protocolType,
                        ),
                        items: [
                          DropdownMenuItem(
                            value: 'openai_compatible',
                            child: Text(context.l10n.openAiCompatible),
                          ),
                          DropdownMenuItem(
                            value: 'gemini',
                            child: Text(context.l10n.googleGemini),
                          ),
                          DropdownMenuItem(
                            value: 'claude',
                            child: Text(context.l10n.claude),
                          ),
                        ],
                        onChanged: (value) => setState(() => _kind = value!),
                      ),
                      _field(
                        _url,
                        context.l10n.apiRootUrl,
                        hint: context.l10n.officialUrlHint,
                        keyboardType: TextInputType.url,
                      ),
                      _field(
                        _key,
                        context.l10n.apiKey,
                        secret: !_showKey,
                        suffix: IconButton(
                          tooltip: _showKey
                              ? context.l10n.hideSecret
                              : context.l10n.showSecret,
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
                    title: context.l10n.advancedConfiguration,
                    collapsible: true,
                    initiallyExpanded:
                        _http ||
                        _body.text.trim() != '{}' ||
                        _headers.text.trim() != '{}',
                    description: context.l10n.advancedProviderDescription,
                    children: [
                      SwitchListTile(
                        contentPadding: EdgeInsets.zero,
                        title: Text(context.l10n.allowHttpConnection),
                        subtitle: Text(
                          context.l10n.allowHttpConnectionSubtitle,
                        ),
                        value: _http,
                        onChanged: (value) => setState(() => _http = value),
                      ),
                      _field(
                        _body,
                        context.l10n.defaultRequestBody,
                        multiline: true,
                      ),
                      _field(
                        _headers,
                        context.l10n.requestHeaders,
                        multiline: true,
                      ),
                      Text(context.l10n.modelOverridesProviderHint),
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
                        label: Text(context.l10n.deleteProvider),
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
          _error = context.l10n.modelHeadersReadFailed;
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
      throw FormatException(context.l10n.tokenLimitInteger);
    }
    return result;
  }

  ModelInput _input() {
    if (_id.text.trim().isEmpty) {
      throw FormatException(context.l10n.modelIdRequired);
    }
    _validateJson(_body.text, context.l10n.modelRequestBody, context.l10n);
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
            _result = providerErrorMessage(context.l10n, error);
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
              ? context.l10n.connectionSuccessfulWithLatency(result.latencyMs)
              : coreErrorCodeMessage(context.l10n, result.code);
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _result = providerErrorMessage(context.l10n, e);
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
              content: Text(context.l10n.providerCredentialsRefreshFailed),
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
                  ? providerErrorMessage(context.l10n, e)
                  : context.l10n.credentialRollbackFailed,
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
        items: [
          DropdownMenuItem(
            value: 'auto',
            child: Text(context.l10n.unspecified),
          ),
          DropdownMenuItem(value: 'yes', child: Text(context.l10n.enabled)),
          DropdownMenuItem(value: 'no', child: Text(context.l10n.disabled)),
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
            ? context.l10n.copyModelTitle
            : widget.model == null
            ? context.l10n.addModel
            : context.l10n.modelSettingsTitle,
        actions: [
          if (_testId != null)
            TextButton(
              onPressed: _cancelTest,
              child: Text(context.l10n.cancelTest),
            ),
          TextButton(
            onPressed: _busy || _loading || _error != null ? null : _save,
            child: Text(context.l10n.save),
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _error != null
          ? KeEmptyState(
              icon: Icons.error_outline,
              title: _error!,
              action: KeButton(label: context.l10n.retry, onPressed: _load),
            )
          : AbsorbPointer(
              absorbing: _busy,
              child: ListView(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 32),
                children: [
                  ProviderSection(
                    title: context.l10n.model,
                    description: context.l10n.modelDescription,
                    children: [
                      _field(
                        _id,
                        context.l10n.modelId,
                        hint: context.l10n.modelIdHint,
                      ),
                      _field(_name, context.l10n.displayName),
                      DropdownButtonFormField<String>(
                        isExpanded: true,
                        initialValue: _protocol,
                        decoration: InputDecoration(
                          labelText: context.l10n.apiProtocol,
                        ),
                        items: [
                          for (final protocol in _protocols)
                            DropdownMenuItem(
                              value: protocol,
                              child: Text(
                                providerProtocolLabel(context.l10n, protocol),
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
                        title: Text(context.l10n.favoriteModel),
                        value: _favorite,
                        onChanged: (value) => setState(() => _favorite = value),
                      ),
                    ],
                  ),
                  ProviderSection(
                    title: context.l10n.connectionTest,
                    description: context.l10n.connectionTestDescription,
                    children: [
                      KeButton(
                        label: _busy
                            ? context.l10n.processing
                            : context.l10n.testConnection,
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
                    title: context.l10n.modelCapabilities,
                    collapsible: true,
                    initiallyExpanded:
                        _vision != null ||
                        _tools != null ||
                        _reasoning != null ||
                        _effort != null,
                    description: context.l10n.modelCapabilitiesDescription,
                    children: [
                      _capability(
                        context.l10n.capabilityVision,
                        _vision,
                        (v) => _vision = v,
                      ),
                      _capability(
                        context.l10n.capabilityTools,
                        _tools,
                        (v) => _tools = v,
                      ),
                      _capability(
                        context.l10n.capabilityReasoning,
                        _reasoning,
                        (v) => _reasoning = v,
                      ),
                      DropdownButtonFormField<String>(
                        isExpanded: true,
                        initialValue: _effort ?? 'default',
                        decoration: InputDecoration(
                          labelText: context.l10n.reasoningEffort,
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
                            DropdownMenuItem(
                              value: effort,
                              child: Text(
                                effort == 'default'
                                    ? context.l10n.useModelDefault
                                    : effort,
                              ),
                            ),
                        ],
                        onChanged: (value) => setState(
                          () => _effort = value == 'default' ? null : value,
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.only(top: 12),
                        child: Text(context.l10n.capabilityHint),
                      ),
                    ],
                  ),
                  ProviderSection(
                    title: context.l10n.contextBudget,
                    collapsible: true,
                    initiallyExpanded:
                        _window.text.isNotEmpty || _reserve.text.isNotEmpty,
                    description: context.l10n.contextBudgetDescription,
                    children: [
                      _field(
                        _window,
                        context.l10n.contextWindowTokens,
                        keyboardType: TextInputType.number,
                      ),
                      _field(
                        _reserve,
                        context.l10n.responseReserveTokens,
                        keyboardType: TextInputType.number,
                      ),
                      Text(context.l10n.contextBudgetHint),
                    ],
                  ),
                  ProviderSection(
                    title: context.l10n.requestOverrides,
                    collapsible: true,
                    initiallyExpanded:
                        _body.text.trim() != '{}' ||
                        _headers.text.trim() != '{}',
                    description: context.l10n.requestOverridesDescription,
                    children: [
                      _field(
                        _body,
                        context.l10n.modelRequestBody,
                        multiline: true,
                      ),
                      _field(
                        _headers,
                        context.l10n.modelRequestHeaders,
                        multiline: true,
                      ),
                      Text(context.l10n.requestMergeHint),
                    ],
                  ),
                ],
              ),
            ),
    ),
  );
}
