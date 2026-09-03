import 'package:flutter/material.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';

class ProviderSettingsInput {
  const ProviderSettingsInput({
    required this.kind,
    required this.baseUrl,
    required this.apiKey,
    required this.model,
    this.allowInsecureHttp = false,
    this.contextWindowTokens,
    this.responseReserveTokens,
  });

  final ProviderKindView kind;
  final String baseUrl;
  final String apiKey;
  final String model;
  final bool allowInsecureHttp;
  final int? contextWindowTokens;
  final int? responseReserveTokens;
}

class ProviderSettingsDialog extends StatefulWidget {
  const ProviderSettingsDialog({
    required this.current,
    required this.storedOpenAi,
    required this.storedGemini,
    super.key,
  });

  final ProviderSummaryView current;
  final StoredProviderConfig? storedOpenAi;
  final StoredProviderConfig? storedGemini;

  @override
  State<ProviderSettingsDialog> createState() => _ProviderSettingsDialogState();
}

class _ProviderSettingsDialogState extends State<ProviderSettingsDialog> {
  late ProviderKindView _kind;
  late final TextEditingController _baseUrl;
  late final TextEditingController _apiKey;
  late final TextEditingController _model;
  late final TextEditingController _contextWindowTokens;
  late final TextEditingController _responseReserveTokens;
  bool _allowInsecureHttp = false;

  @override
  void initState() {
    super.initState();
    _kind = widget.current.kind;
    final stored = _storedForKind;
    _baseUrl = TextEditingController(
      text:
          widget.current.baseUrl ??
          widget.storedOpenAi?.baseUrl ??
          ProviderCredentialStore.defaultOpenAiBaseUrl,
    );
    _apiKey = TextEditingController();
    _model = TextEditingController(
      text: switch (widget.current.kind) {
        ProviderKindView.openAiCompatible => widget.current.model,
        ProviderKindView.gemini => widget.current.model,
        ProviderKindView.mock => ProviderCredentialStore.defaultOpenAiModel,
      },
    );
    _contextWindowTokens = TextEditingController(
      text: stored?.contextWindowTokens?.toString() ?? '',
    );
    _responseReserveTokens = TextEditingController(
      text: stored?.responseReserveTokens?.toString() ?? '',
    );
    _allowInsecureHttp = widget.storedOpenAi?.allowInsecureHttp ?? false;
  }

  @override
  void dispose() {
    _baseUrl.dispose();
    _apiKey.dispose();
    _model.dispose();
    _contextWindowTokens.dispose();
    _responseReserveTokens.dispose();
    super.dispose();
  }

  StoredProviderConfig? get _storedForKind => switch (_kind) {
    ProviderKindView.openAiCompatible => widget.storedOpenAi,
    ProviderKindView.gemini => widget.storedGemini,
    ProviderKindView.mock => null,
  };

  int? get _parsedContextWindow {
    final text = _contextWindowTokens.text.trim();
    return text.isEmpty ? null : int.tryParse(text);
  }

  int? get _parsedResponseReserve {
    final text = _responseReserveTokens.text.trim();
    return text.isEmpty ? null : int.tryParse(text);
  }

  bool get _isBudgetValid {
    final window = _parsedContextWindow;
    final reserve = _parsedResponseReserve;
    if (window == null && reserve == null) {
      return _contextWindowTokens.text.trim().isEmpty &&
          _responseReserveTokens.text.trim().isEmpty;
    }
    if (window == null || reserve == null) {
      return false;
    }
    return window > 0 && reserve > 0 && reserve < window;
  }

  bool get _canSave {
    if (_kind == ProviderKindView.mock) {
      return true;
    }
    final endpointReady =
        _kind != ProviderKindView.openAiCompatible ||
        _baseUrl.text.trim().isNotEmpty;
    return endpointReady &&
        (_apiKey.text.trim().isNotEmpty || _storedForKind != null) &&
        _model.text.trim().isNotEmpty &&
        _isBudgetValid;
  }

  void _selectKind(ProviderKindView kind) {
    final stored = switch (kind) {
      ProviderKindView.openAiCompatible => widget.storedOpenAi,
      ProviderKindView.gemini => widget.storedGemini,
      ProviderKindView.mock => null,
    };
    setState(() {
      _kind = kind;
      _apiKey.clear();
      if (kind == ProviderKindView.openAiCompatible) {
        _baseUrl.text =
            stored?.baseUrl ?? ProviderCredentialStore.defaultOpenAiBaseUrl;
        _model.text =
            stored?.model ?? ProviderCredentialStore.defaultOpenAiModel;
      } else if (kind == ProviderKindView.gemini) {
        _model.text =
            stored?.model ?? ProviderCredentialStore.defaultGeminiModel;
      }
      _contextWindowTokens.text = stored?.contextWindowTokens?.toString() ?? '';
      _responseReserveTokens.text =
          stored?.responseReserveTokens?.toString() ?? '';
    });
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Provider'),
      content: SingleChildScrollView(
        child: SizedBox(
          width: 420,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SegmentedButton<ProviderKindView>(
                segments: const [
                  ButtonSegment(
                    value: ProviderKindView.mock,
                    label: Text('Mock'),
                  ),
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
                onSelectionChanged: (selection) {
                  _selectKind(selection.single);
                },
              ),
              if (_kind == ProviderKindView.openAiCompatible) ...[
                const SizedBox(height: 16),
                TextField(
                  controller: _baseUrl,
                  keyboardType: TextInputType.url,
                  autocorrect: false,
                  onChanged: (_) => setState(() {}),
                  decoration: const InputDecoration(
                    labelText: 'API root',
                    hintText: 'https://api.openai.com/v1',
                    border: OutlineInputBorder(),
                  ),
                ),
                CheckboxListTile(
                  contentPadding: EdgeInsets.zero,
                  dense: true,
                  title: const Text('Allow insecure HTTP'),
                  subtitle: _allowInsecureHttp
                      ? Text(
                          'API key will be sent in cleartext.',
                          style: TextStyle(
                            color: Theme.of(context).colorScheme.error,
                          ),
                        )
                      : null,
                  value: _allowInsecureHttp,
                  onChanged: (v) =>
                      setState(() => _allowInsecureHttp = v ?? false),
                ),
              ],
              if (_kind != ProviderKindView.mock) ...[
                const SizedBox(height: 12),
                TextField(
                  controller: _apiKey,
                  obscureText: true,
                  autocorrect: false,
                  enableSuggestions: false,
                  onChanged: (_) => setState(() {}),
                  decoration: const InputDecoration(
                    labelText: 'API key (leave blank to keep saved key)',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 12),
                TextField(
                  controller: _model,
                  autocorrect: false,
                  onChanged: (_) => setState(() {}),
                  decoration: const InputDecoration(
                    labelText: 'Model',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 12),
                TextField(
                  controller: _contextWindowTokens,
                  keyboardType: TextInputType.number,
                  autocorrect: false,
                  onChanged: (_) => setState(() {}),
                  decoration: const InputDecoration(
                    labelText: 'Context window tokens (optional)',
                    hintText: 'e.g. 128000 (blank = unlimited)',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 12),
                TextField(
                  controller: _responseReserveTokens,
                  keyboardType: TextInputType.number,
                  autocorrect: false,
                  onChanged: (_) => setState(() {}),
                  decoration: const InputDecoration(
                    labelText: 'Response reserve tokens (optional)',
                    hintText: 'e.g. 4096',
                    border: OutlineInputBorder(),
                  ),
                ),
                if (!_isBudgetValid &&
                    (_contextWindowTokens.text.trim().isNotEmpty ||
                        _responseReserveTokens.text.trim().isNotEmpty)) ...[
                  const SizedBox(height: 4),
                  Text(
                    'Both tokens must be positive integers and reserve must be less than context window.',
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.error,
                      fontSize: 12,
                    ),
                  ),
                ],
                const SizedBox(height: 8),
                Text(
                  _kind == ProviderKindView.gemini
                      ? 'Gemini uses the native Interactions API. The key is kept in Android secure storage.'
                      : 'The API key is stored with Android secure storage and is never written to SQLite.',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              ],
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
          onPressed: _canSave
              ? () => Navigator.pop(
                  context,
                  ProviderSettingsInput(
                    kind: _kind,
                    baseUrl: _baseUrl.text.trim(),
                    apiKey: _apiKey.text.trim(),
                    model: _model.text.trim(),
                    allowInsecureHttp: _allowInsecureHttp,
                    contextWindowTokens: _parsedContextWindow,
                    responseReserveTokens: _parsedResponseReserve,
                  ),
                )
              : null,
          child: const Text('Use provider'),
        ),
      ],
    );
  }
}
