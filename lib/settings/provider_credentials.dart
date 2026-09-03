import 'package:flutter_secure_storage/flutter_secure_storage.dart';

enum StoredProviderKind { mock, openAiCompatible, gemini }

class StoredProviderConfig {
  const StoredProviderConfig({
    required this.kind,
    required this.baseUrl,
    required this.apiKey,
    required this.model,
    this.allowInsecureHttp = false,
  });

  final StoredProviderKind kind;
  final String baseUrl;
  final String apiKey;
  final String model;
  final bool allowInsecureHttp;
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
  static const _geminiApiKeyKey = 'gemini_api_key';
  static const _geminiModelKey = 'gemini_model';

  final FlutterSecureStorage _storage;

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
      case StoredProviderKind.gemini:
        await _storage.write(key: _geminiApiKeyKey, value: config.apiKey);
        await _storage.write(key: _geminiModelKey, value: config.model);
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
    return StoredProviderConfig(
      kind: StoredProviderKind.openAiCompatible,
      baseUrl: baseUrl,
      apiKey: apiKey,
      model: model,
      allowInsecureHttp: allowInsecureHttp,
    );
  }

  StoredProviderConfig? _geminiConfig(Map<String, String> values) {
    final apiKey = values[_geminiApiKeyKey]?.trim() ?? '';
    final model = values[_geminiModelKey]?.trim() ?? '';
    if (apiKey.isEmpty || model.isEmpty) {
      return null;
    }
    return StoredProviderConfig(
      kind: StoredProviderKind.gemini,
      baseUrl: '',
      apiKey: apiKey,
      model: model,
      allowInsecureHttp: false,
    );
  }

  String _encodedKind(StoredProviderKind kind) => switch (kind) {
    StoredProviderKind.mock => 'mock',
    StoredProviderKind.openAiCompatible => 'openai_compatible',
    StoredProviderKind.gemini => 'gemini',
  };
}
