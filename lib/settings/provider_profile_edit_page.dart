import 'package:flutter/material.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class ProviderProfileEditPage extends StatefulWidget {
  const ProviderProfileEditPage({
    super.key,
    required this.core,
    required this.credentialStore,
    this.profile,
  });

  final KeveraCore core;
  final ProviderProfileCredentialStore credentialStore;
  final ProviderProfileView? profile;

  @override
  State<ProviderProfileEditPage> createState() =>
      _ProviderProfileEditPageState();
}

class _ProviderProfileEditPageState extends State<ProviderProfileEditPage> {
  late final TextEditingController _displayNameController;
  late final TextEditingController _baseUrlController;
  late final TextEditingController _modelController;
  late final TextEditingController _apiKeyController;
  late final TextEditingController _contextWindowController;
  late final TextEditingController _responseReserveController;
  late ProviderKindView _kind;
  bool _allowInsecureHttp = false;
  String? _reasoningEffort;
  bool _useResponsesApi = false;
  bool _saveAndActivate = false;
  bool _obscureApiKey = true;
  bool _testingConnection = false;
  String? _testResultBanner;
  bool? _testResultSuccess;
  bool _loadingInitialKey = true;
  String? _initialKeyError;
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    final p = widget.profile;
    _kind = p?.kind ?? ProviderKindView.openAiCompatible;
    _displayNameController = TextEditingController(text: p?.displayName ?? '');
    _baseUrlController = TextEditingController(text: p?.baseUrl ?? '');
    _modelController = TextEditingController(text: p?.model ?? '');
    _apiKeyController = TextEditingController();
    _contextWindowController = TextEditingController(
      text: p?.contextWindowTokens != null
          ? p!.contextWindowTokens.toString()
          : '',
    );
    _responseReserveController = TextEditingController(
      text: p?.responseReserveTokens != null
          ? p!.responseReserveTokens.toString()
          : '',
    );
    _allowInsecureHttp = p?.allowInsecureHttp ?? false;
    _reasoningEffort = p?.reasoningEffort;
    _useResponsesApi = p?.useResponsesApi ?? false;
    _saveAndActivate = p == null;

    _loadExistingKey();
  }

  Future<void> _loadExistingKey() async {
    if (mounted) {
      setState(() {
        _loadingInitialKey = true;
        _initialKeyError = null;
      });
    }
    try {
      if (widget.profile != null) {
        final key = await widget.credentialStore.readApiKey(
          widget.profile!.id,
          target: ProviderProfileCredentialStore.profileCredentialTarget(
            widget.profile!.kind,
            widget.profile!.baseUrl,
          ),
        );
        if (mounted && key != null) {
          _apiKeyController.text = key;
        }
      }
    } on Object {
      if (mounted) {
        _initialKeyError = 'Could not load the saved API key.';
      }
    } finally {
      if (mounted) {
        setState(() {
          _loadingInitialKey = false;
        });
      }
    }
  }

  @override
  void dispose() {
    _displayNameController.dispose();
    _baseUrlController.dispose();
    _modelController.dispose();
    _apiKeyController.dispose();
    _contextWindowController.dispose();
    _responseReserveController.dispose();
    super.dispose();
  }

  ProviderProfileInput _buildInput() {
    final cw = int.tryParse(_contextWindowController.text.trim());
    final rr = int.tryParse(_responseReserveController.text.trim());
    return ProviderProfileInput(
      displayName: _displayNameController.text.trim(),
      kind: _kind,
      baseUrl: _baseUrlController.text.trim(),
      model: _modelController.text.trim(),
      allowInsecureHttp: _allowInsecureHttp,
      contextWindowTokens: cw != null && rr != null ? BigInt.from(cw) : null,
      responseReserveTokens: cw != null && rr != null ? BigInt.from(rr) : null,
      reasoningEffort: _reasoningEffort,
      useResponsesApi:
          _kind == ProviderKindView.openAiCompatible && _useResponsesApi,
    );
  }

  ProviderProfileInput _inputFromProfile(ProviderProfileView profile) {
    return ProviderProfileInput(
      displayName: profile.displayName,
      kind: profile.kind,
      baseUrl: profile.baseUrl,
      model: profile.model,
      allowInsecureHttp: profile.allowInsecureHttp,
      contextWindowTokens: profile.contextWindowTokens,
      responseReserveTokens: profile.responseReserveTokens,
      reasoningEffort: profile.reasoningEffort,
      useResponsesApi: profile.useResponsesApi,
    );
  }

  Future<void> _testConnection() async {
    final input = _buildInput();
    if (input.model.isEmpty) {
      setState(() {
        _testResultSuccess = false;
        _testResultBanner = 'Model name is required for connection testing.';
      });
      return;
    }
    if (input.kind == ProviderKindView.openAiCompatible &&
        input.baseUrl.isEmpty) {
      setState(() {
        _testResultSuccess = false;
        _testResultBanner =
            'Base URL is required for OpenAI-compatible providers.';
      });
      return;
    }

    setState(() {
      _testingConnection = true;
      _testResultBanner = null;
    });

    try {
      final res = await widget.core.testProviderProfile(
        input: input,
        apiKey: _apiKeyController.text.trim(),
      );
      if (mounted) {
        setState(() {
          _testingConnection = false;
          _testResultSuccess = res.ok;
          _testResultBanner = res.ok
              ? 'Connection successful (${res.latencyMs} ms)'
              : 'Connection failed: ${res.message}';
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _testingConnection = false;
          _testResultSuccess = false;
          _testResultBanner = 'Test failed: $e';
        });
      }
    }
  }

  Future<void> _save() async {
    if (_saving) {
      return;
    }
    final displayName = _displayNameController.text.trim();
    final model = _modelController.text.trim();
    final baseUrl = _baseUrlController.text.trim();
    final apiKey = _apiKeyController.text.trim();

    if (displayName.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Display name cannot be empty.')),
      );
      return;
    }
    if (model.isEmpty) {
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(const SnackBar(content: Text('Model cannot be empty.')));
      return;
    }
    if (_kind == ProviderKindView.openAiCompatible && baseUrl.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Base URL cannot be empty for OpenAI-compatible.'),
        ),
      );
      return;
    }

    final input = _buildInput();
    setState(() => _saving = true);

    try {
      if (widget.profile == null) {
        ProviderProfileView? created;
        try {
          created = await widget.core.createProviderProfile(input: input);
          await widget.credentialStore.writeApiKey(
            created.id,
            apiKey,
            target: ProviderProfileCredentialStore.profileCredentialTarget(
              input.kind,
              input.baseUrl,
            ),
          );
          if (_saveAndActivate) {
            await widget.core.activateProviderProfile(
              id: created.id,
              apiKey: apiKey,
            );
          }
        } on Object catch (error) {
          Object? rollbackError;
          if (created != null) {
            try {
              await widget.credentialStore.deleteApiKey(created.id);
            } on Object catch (cleanupError) {
              rollbackError = cleanupError;
            }
            try {
              await widget.core.deleteProviderProfile(id: created.id);
            } on Object catch (cleanupError) {
              rollbackError ??= cleanupError;
            }
          }
          if (rollbackError != null) {
            throw Exception(
              'Profile save failed and cleanup could not complete: '
              '$error; $rollbackError',
            );
          }
          rethrow;
        }
      } else {
        final previous = widget.profile!;
        final previousApiKey = await widget.credentialStore.readApiKey(
          previous.id,
          target: ProviderProfileCredentialStore.profileCredentialTarget(
            previous.kind,
            previous.baseUrl,
          ),
        );
        final restoreApiKey = await widget.credentialStore
            .captureApiKeyRollback(previous.id);
        var keyMayHaveChanged = false;
        var profileMayHaveChanged = false;
        try {
          keyMayHaveChanged = true;
          await widget.credentialStore.writeApiKey(
            previous.id,
            apiKey,
            target: ProviderProfileCredentialStore.profileCredentialTarget(
              input.kind,
              input.baseUrl,
            ),
          );
          profileMayHaveChanged = true;
          await widget.core.updateProviderProfile(
            id: previous.id,
            input: input,
          );
          if (previous.isActive) {
            await widget.core.activateProviderProfile(
              id: previous.id,
              apiKey: apiKey,
            );
          }
        } on Object catch (error) {
          Object? rollbackError;
          if (profileMayHaveChanged) {
            try {
              await widget.core.updateProviderProfile(
                id: previous.id,
                input: _inputFromProfile(previous),
              );
            } on Object catch (restoreError) {
              rollbackError = restoreError;
            }
          }
          if (keyMayHaveChanged) {
            try {
              await restoreApiKey();
            } on Object catch (restoreError) {
              rollbackError ??= restoreError;
            }
          }
          if (profileMayHaveChanged && previous.isActive) {
            try {
              await widget.core.activateProviderProfile(
                id: previous.id,
                apiKey: previousApiKey ?? '',
              );
            } on Object catch (restoreError) {
              rollbackError ??= restoreError;
            }
          }
          if (rollbackError != null) {
            throw Exception(
              'Profile save failed and rollback could not complete: '
              '$error; $rollbackError',
            );
          }
          rethrow;
        }
      }
      if (mounted) {
        Navigator.of(context).pop(true);
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(SnackBar(content: Text('Failed to save profile: $e')));
      }
    } finally {
      if (mounted) {
        setState(() => _saving = false);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final isEditing = widget.profile != null;

    if (_loadingInitialKey) {
      return Scaffold(
        appBar: KeAppBar(title: isEditing ? 'Edit Profile' : 'New Profile'),
        body: const Center(child: CircularProgressIndicator()),
      );
    }
    if (_initialKeyError != null) {
      return Scaffold(
        appBar: KeAppBar(title: isEditing ? 'Edit Profile' : 'New Profile'),
        body: KeEmptyState(
          icon: Icons.lock_outline,
          title: 'Could not load credentials',
          message: _initialKeyError,
          action: KeButton(
            label: 'Retry',
            role: KeButtonRole.secondary,
            onPressed: _loadExistingKey,
          ),
        ),
      );
    }

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: isEditing ? 'Edit Profile' : 'New Profile',
        actions: [
          KeButton(
            label: _saving ? 'Saving…' : 'Save',
            role: KeButtonRole.primary,
            isLoading: _saving,
            onPressed: _saving ? null : _save,
          ),
          const SizedBox(width: 8),
        ],
      ),
      body: ListView(
        padding: EdgeInsets.fromLTRB(
          16,
          MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 12,
          16,
          32,
        ),
        children: [
          // Basic Info
          KeListGroup(
            header: 'Profile Info',
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: TextField(
                  controller: _displayNameController,
                  decoration: const InputDecoration(
                    labelText: 'Display Name',
                    hintText: 'e.g. Work Claude, My DeepSeek',
                    border: InputBorder.none,
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: Row(
                  children: [
                    Text('Provider Protocol', style: tokens.typography.body),
                    const Spacer(),
                    SegmentedButton<ProviderKindView>(
                      segments: const [
                        ButtonSegment(
                          value: ProviderKindView.openAiCompatible,
                          label: Text('OpenAI'),
                        ),
                        ButtonSegment(
                          value: ProviderKindView.gemini,
                          label: Text('Gemini'),
                        ),
                      ],
                      selected: {_kind},
                      onSelectionChanged: (set) {
                        setState(() {
                          _kind = set.first;
                        });
                      },
                    ),
                  ],
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: TextField(
                  controller: _baseUrlController,
                  decoration: InputDecoration(
                    labelText: _kind == ProviderKindView.gemini
                        ? 'API Base URL (Optional)'
                        : 'API Base URL',
                    hintText: _kind == ProviderKindView.gemini
                        ? 'Default: Official Google AI endpoint'
                        : 'https://api.openai.com/v1',
                    border: InputBorder.none,
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: TextField(
                  controller: _modelController,
                  decoration: InputDecoration(
                    labelText: 'Model Identifier',
                    hintText: _kind == ProviderKindView.gemini
                        ? 'gemini-2.0-flash'
                        : 'gpt-4o-mini',
                    border: InputBorder.none,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),

          // Credentials
          KeListGroup(
            header: 'Credentials',
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: TextField(
                  controller: _apiKeyController,
                  obscureText: _obscureApiKey,
                  decoration: InputDecoration(
                    labelText: 'API Key',
                    hintText: 'Stored securely in Android Keystore',
                    border: InputBorder.none,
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
            ],
          ),
          const SizedBox(height: 16),

          // Advanced settings
          KeListGroup(
            header: 'Options & Limits',
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: DropdownButtonFormField<String?>(
                  initialValue: _reasoningEffort,
                  decoration: const InputDecoration(
                    labelText: 'Reasoning Effort',
                    border: InputBorder.none,
                  ),
                  items: const [
                    DropdownMenuItem(
                      value: null,
                      child: Text('Auto (Default)'),
                    ),
                    DropdownMenuItem(value: 'off', child: Text('Off')),
                    DropdownMenuItem(value: 'minimal', child: Text('Minimal')),
                    DropdownMenuItem(value: 'low', child: Text('Low')),
                    DropdownMenuItem(value: 'medium', child: Text('Medium')),
                    DropdownMenuItem(value: 'high', child: Text('High')),
                    DropdownMenuItem(value: 'xhigh', child: Text('Extra High')),
                    DropdownMenuItem(value: 'max', child: Text('Max')),
                  ],
                  onChanged: (val) {
                    setState(() {
                      _reasoningEffort = val;
                    });
                  },
                ),
              ),
              if (_kind == ProviderKindView.openAiCompatible)
                Material(
                  type: MaterialType.transparency,
                  child: SwitchListTile(
                    title: const Text('Use Responses API'),
                    subtitle: const Text(
                      'Use /v1/responses endpoint instead of /v1/chat/completions',
                    ),
                    value: _useResponsesApi,
                    onChanged: (val) {
                      setState(() {
                        _useResponsesApi = val;
                      });
                    },
                  ),
                ),
              Material(
                type: MaterialType.transparency,
                child: SwitchListTile(
                  title: const Text('Allow Insecure HTTP'),
                  subtitle: const Text('Permits unencrypted http:// endpoints'),
                  value: _allowInsecureHttp,
                  onChanged: (val) {
                    setState(() {
                      _allowInsecureHttp = val;
                    });
                  },
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: TextField(
                  controller: _contextWindowController,
                  keyboardType: TextInputType.number,
                  decoration: const InputDecoration(
                    labelText: 'Context Window Tokens (Optional)',
                    hintText: 'e.g. 128000',
                    border: InputBorder.none,
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: TextField(
                  controller: _responseReserveController,
                  keyboardType: TextInputType.number,
                  decoration: const InputDecoration(
                    labelText: 'Response Reserve Tokens (Optional)',
                    hintText: 'e.g. 4096',
                    border: InputBorder.none,
                  ),
                ),
              ),
              if (!isEditing)
                Material(
                  type: MaterialType.transparency,
                  child: SwitchListTile(
                    title: const Text('Activate Immediately'),
                    subtitle: const Text(
                      'Set as active provider upon creation',
                    ),
                    value: _saveAndActivate,
                    onChanged: (val) {
                      setState(() {
                        _saveAndActivate = val;
                      });
                    },
                  ),
                ),
            ],
          ),
          const SizedBox(height: 20),

          // Test Connection button and status banner
          Center(
            child: KeButton(
              label: _testingConnection ? 'Testing...' : 'Test Connection',
              icon: Icons.network_check_outlined,
              role: KeButtonRole.secondary,
              onPressed: _testingConnection ? null : _testConnection,
            ),
          ),
          if (_testResultBanner != null) ...[
            const SizedBox(height: 12),
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: _testResultSuccess == true
                    ? tokens.colors.accent.withValues(alpha: 0.15)
                    : tokens.colors.danger.withValues(alpha: 0.15),
                borderRadius: BorderRadius.circular(12),
              ),
              child: Row(
                children: [
                  Icon(
                    _testResultSuccess == true
                        ? Icons.check_circle_outline
                        : Icons.error_outline,
                    color: _testResultSuccess == true
                        ? tokens.colors.accent
                        : tokens.colors.danger,
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Text(
                      _testResultBanner!,
                      style: tokens.typography.body.copyWith(
                        color: _testResultSuccess == true
                            ? tokens.colors.accent
                            : tokens.colors.danger,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }
}
