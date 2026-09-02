import 'package:flutter_secure_storage/flutter_secure_storage.dart';

class StoredProviderConfig {
  const StoredProviderConfig({
    required this.baseUrl,
    required this.apiKey,
    required this.model,
  });

  final String baseUrl;
  final String apiKey;
  final String model;
}

class ProviderCredentialStore {
  ProviderCredentialStore({FlutterSecureStorage? storage})
    : _storage = storage ?? const FlutterSecureStorage();

  static const defaultBaseUrl = 'https://gcli.ggchan.dev';
  static const defaultModel = 'gemini-3.5-flash-search';

  static const _baseUrlKey = 'openai_compatible_base_url';
  static const _apiKeyKey = 'openai_compatible_api_key';
  static const _modelKey = 'openai_compatible_model';

  final FlutterSecureStorage _storage;

  Future<StoredProviderConfig?> read() async {
    final values = await _storage.readAll();
    final baseUrl = values[_baseUrlKey]?.trim() ?? '';
    final apiKey = values[_apiKeyKey]?.trim() ?? '';
    final model = values[_modelKey]?.trim() ?? '';
    if (baseUrl.isEmpty || apiKey.isEmpty || model.isEmpty) {
      return null;
    }
    return StoredProviderConfig(baseUrl: baseUrl, apiKey: apiKey, model: model);
  }

  Future<void> write(StoredProviderConfig config) async {
    await _storage.write(key: _baseUrlKey, value: config.baseUrl);
    await _storage.write(key: _apiKeyKey, value: config.apiKey);
    await _storage.write(key: _modelKey, value: config.model);
  }

  Future<void> clear() async {
    await Future.wait([
      _storage.delete(key: _baseUrlKey),
      _storage.delete(key: _apiKeyKey),
      _storage.delete(key: _modelKey),
    ]);
  }
}
