import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/provider_credentials.dart';

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  test(
    'keeps OpenAI and Gemini credentials isolated across selection',
    () async {
      final store = ProviderCredentialStore();
      await store.write(
        const StoredProviderConfig(
          kind: StoredProviderKind.openAiCompatible,
          baseUrl: 'https://openai.example/v1',
          apiKey: 'invalid-openai-test-key',
          model: 'openai-test-model',
        ),
      );
      await store.write(
        const StoredProviderConfig(
          kind: StoredProviderKind.gemini,
          baseUrl: '',
          apiKey: 'invalid-gemini-test-key',
          model: 'gemini-test-model',
        ),
      );

      expect(await store.readSelectedKind(), StoredProviderKind.gemini);
      expect(
        (await store.read(StoredProviderKind.openAiCompatible))?.apiKey,
        'invalid-openai-test-key',
      );
      expect(
        (await store.read(StoredProviderKind.gemini))?.apiKey,
        'invalid-gemini-test-key',
      );

      await store.select(StoredProviderKind.mock);
      expect(await store.readSelectedKind(), StoredProviderKind.mock);
      expect(
        (await store.read(StoredProviderKind.gemini))?.model,
        'gemini-test-model',
      );
    },
  );

  test(
    'restores a legacy OpenAI configuration when selection is absent',
    () async {
      FlutterSecureStorage.setMockInitialValues({
        'openai_compatible_base_url': 'https://legacy.example/v1',
        'openai_compatible_api_key': 'invalid-legacy-test-key',
        'openai_compatible_model': 'legacy-model',
      });
      final store = ProviderCredentialStore();

      expect(
        await store.readSelectedKind(),
        StoredProviderKind.openAiCompatible,
      );
      expect(
        (await store.read(StoredProviderKind.openAiCompatible))?.model,
        'legacy-model',
      );
    },
  );

  test('persists and restores prompt budget tokens for provider', () async {
    final store = ProviderCredentialStore();
    await store.write(
      const StoredProviderConfig(
        kind: StoredProviderKind.openAiCompatible,
        baseUrl: 'https://openai.example/v1',
        apiKey: 'test-key',
        model: 'test-model',
        contextWindowTokens: 128000,
        responseReserveTokens: 4096,
      ),
    );

    final config = await store.read(StoredProviderKind.openAiCompatible);
    expect(config?.contextWindowTokens, 128000);
    expect(config?.responseReserveTokens, 4096);
  });
}
