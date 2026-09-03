import 'package:flutter_secure_storage/flutter_secure_storage.dart';

enum StoredProviderKind { mock, openAiCompatible, gemini }

class StoredProviderConfig {
  const StoredProviderConfig({
    required this.kind,
    required this.baseUrl,
    required this.apiKey,
    required this.model,
    this.allowInsecureHttp = false,
    this.contextWindowTokens,
    this.responseReserveTokens,
  });

  final StoredProviderKind kind;
  final String baseUrl;
  final String apiKey;
  final String model;
  final bool allowInsecureHttp;
  final int? contextWindowTokens;
  final int? responseReserveTokens;
}

class ProviderCredentialStore {
  ProviderCredentialStore({FlutterSecureStorage? storage})
    : _storage = storage ?? const FlutterSecureStorage();

  static const defaultOpenAiBaseUrl = 'https://gcli.ggchan.dev';
  static const defaultOpenAiModel = 'gemini-3.5-flash-search';
  static const defaultGeminiModel = 'gemini-3.7-flash';

  static const _selectedKindKey = 'selected_provider_kind';
  static const _openAiBaseUrlKey = 'openai_compatible_base_url';
  static const _openAiApiKeyKey = 'openai_compatible_api_key';
  static const _openAiModelKey = 'openai_compatible_model';
  static const _openAiAllowInsecureHttpKey =
      'openai_compatible_allow_insecure_http';
  static const _openAiContextWindowKey = 'openai_compatible_context_window';
  static const _openAiResponseReserveKey = 'openai_compatible_response_reserve';
  static const _geminiApiKeyKey = 'gemini_api_key';
  static const _geminiModelKey = 'gemini_model';
  static const _geminiContextWindowKey = 'gemini_context_window';
  static const _geminiResponseReserveKey = 'gemini_response_reserve';
  static const _momentsApiKeyKey = 'moments_preset_api_key';

  final FlutterSecureStorage _storage;

  Future<void> saveMomentsApiKey(String apiKey) {
    if (apiKey.trim().isEmpty) {
      return _storage.delete(key: _momentsApiKeyKey);
    }
    return _storage.write(key: _momentsApiKeyKey, value: apiKey.trim());
  }

  Future<String?> getMomentsApiKey() async {
    final val = await _storage.read(key: _momentsApiKeyKey);
    final trimmed = val?.trim();
    return (trimmed != null && trimmed.isNotEmpty) ? trimmed : null;
  }

  Future<StoredProviderKind> readSelectedKind() async {
    final values = await _storage.readAll();
    return switch (values[_selectedKindKey]) {
      'openai_compatible' => StoredProviderKind.openAiCompatible,
      'gemini' => StoredProviderKind.gemini,
      'mock' => StoredProviderKind.mock,
      _ when _openAiConfig(values) != null =>
        StoredProviderKind.openAiCompatible,
      _ => StoredProviderKind.mock,
    };
  }

  Future<StoredProviderConfig?> read(StoredProviderKind kind) async {
    final values = await _storage.readAll();
    return switch (kind) {
      StoredProviderKind.openAiCompatible => _openAiConfig(values),
      StoredProviderKind.gemini => _geminiConfig(values),
      StoredProviderKind.mock => null,
    };
  }

  Future<void> write(StoredProviderConfig config) async {
    switch (config.kind) {
      case StoredProviderKind.openAiCompatible:
        await _storage.write(key: _openAiBaseUrlKey, value: config.baseUrl);
        await _storage.write(key: _openAiApiKeyKey, value: config.apiKey);
        await _storage.write(key: _openAiModelKey, value: config.model);
        await _storage.write(
          key: _openAiAllowInsecureHttpKey,
          value: config.allowInsecureHttp ? 'true' : 'false',
        );
        if (config.contextWindowTokens != null) {
          await _storage.write(
            key: _openAiContextWindowKey,
            value: config.contextWindowTokens.toString(),
          );
        } else {
          await _storage.delete(key: _openAiContextWindowKey);
        }
        if (config.responseReserveTokens != null) {
          await _storage.write(
            key: _openAiResponseReserveKey,
            value: config.responseReserveTokens.toString(),
          );
        } else {
          await _storage.delete(key: _openAiResponseReserveKey);
        }
      case StoredProviderKind.gemini:
        await _storage.write(key: _geminiApiKeyKey, value: config.apiKey);
        await _storage.write(key: _geminiModelKey, value: config.model);
        if (config.contextWindowTokens != null) {
          await _storage.write(
            key: _geminiContextWindowKey,
            value: config.contextWindowTokens.toString(),
          );
        } else {
          await _storage.delete(key: _geminiContextWindowKey);
        }
        if (config.responseReserveTokens != null) {
          await _storage.write(
            key: _geminiResponseReserveKey,
            value: config.responseReserveTokens.toString(),
          );
        } else {
          await _storage.delete(key: _geminiResponseReserveKey);
        }
      case StoredProviderKind.mock:
        break;
    }
    await select(config.kind);
  }

  Future<void> select(StoredProviderKind kind) {
    return _storage.write(key: _selectedKindKey, value: _encodedKind(kind));
  }

  StoredProviderConfig? _openAiConfig(Map<String, String> values) {
    final baseUrl = values[_openAiBaseUrlKey]?.trim() ?? '';
    final apiKey = values[_openAiApiKeyKey]?.trim() ?? '';
    final model = values[_openAiModelKey]?.trim() ?? '';
    if (baseUrl.isEmpty || apiKey.isEmpty || model.isEmpty) {
      return null;
    }
    final allowInsecureHttp = values[_openAiAllowInsecureHttpKey] == 'true';
    final contextWindowTokens = int.tryParse(
      values[_openAiContextWindowKey] ?? '',
    );
    final responseReserveTokens = int.tryParse(
      values[_openAiResponseReserveKey] ?? '',
    );
    return StoredProviderConfig(
      kind: StoredProviderKind.openAiCompatible,
      baseUrl: baseUrl,
      apiKey: apiKey,
      model: model,
      allowInsecureHttp: allowInsecureHttp,
      contextWindowTokens: contextWindowTokens,
      responseReserveTokens: responseReserveTokens,
    );
  }

  StoredProviderConfig? _geminiConfig(Map<String, String> values) {
    final apiKey = values[_geminiApiKeyKey]?.trim() ?? '';
    final model = values[_geminiModelKey]?.trim() ?? '';
    if (apiKey.isEmpty || model.isEmpty) {
      return null;
    }
    final contextWindowTokens = int.tryParse(
      values[_geminiContextWindowKey] ?? '',
    );
    final responseReserveTokens = int.tryParse(
      values[_geminiResponseReserveKey] ?? '',
    );
    return StoredProviderConfig(
      kind: StoredProviderKind.gemini,
      baseUrl: '',
      apiKey: apiKey,
      model: model,
      allowInsecureHttp: false,
      contextWindowTokens: contextWindowTokens,
      responseReserveTokens: responseReserveTokens,
    );
  }

  String _encodedKind(StoredProviderKind kind) => switch (kind) {
    StoredProviderKind.mock => 'mock',
    StoredProviderKind.openAiCompatible => 'openai_compatible',
    StoredProviderKind.gemini => 'gemini',
  };
}
