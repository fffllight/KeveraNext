import 'dart:convert';

import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/api/providers.dart';

class FakeMigrationCore implements KeveraCore {
  final List<ProviderProfileInput> createdProfiles = [];
  final List<ProviderProfileView> profiles = [];
  final List<String> activatedIds = [];
  Object? nextActivationError;
  int _idSeq = 1;

  @override
  Future<ProviderProfileView> createProviderProfile({
    required ProviderProfileInput input,
  }) async {
    createdProfiles.add(input);
    final id = 'prof-${_idSeq++}';
    final profile = ProviderProfileView(
      id: id,
      displayName: input.displayName,
      kind: input.kind,
      baseUrl: input.baseUrl,
      model: input.model,
      allowInsecureHttp: input.allowInsecureHttp,
      contextWindowTokens: input.contextWindowTokens,
      responseReserveTokens: input.responseReserveTokens,
      position: 0,
      isActive: false,
      createdAtMs: 0,
      updatedAtMs: 0,
      useResponsesApi: false,
    );
    profiles.add(profile);
    return profile;
  }

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => profiles;

  @override
  Future<ProviderSummaryView> activateModel({
    required String credentialTarget,
    required String id,
    required String apiKey,
    required List<RequestHeader> headers,
  }) async {
    activatedIds.add(id);
    final error = nextActivationError;
    nextActivationError = null;
    if (error != null) {
      throw error;
    }
    return const ProviderSummaryView(
      kind: ProviderKindView.openAiCompatible,
      model: 'test-model',
    );
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  test(
    'backup keys round trip through secure storage with endpoint bindings',
    () async {
      final store = ProviderProfileCredentialStore();
      await store.writeApiKey('p1', 'example-key', target: 'endpoint-1');
      await store.saveMomentsApiKey(
        'example-moments-key',
        target: 'moments-target',
      );
      await store.writeHeaders(
        'provider.p1',
        'endpoint-1',
        '{"X-Test":"private"}',
      );
      final archive = await store.exportBackupApiKeys();
      expect(
        (jsonDecode(archive) as Map).keys,
        unorderedEquals([
          'profile.p1.api_key',
          'kevera.moments.preset_api_key',
        ]),
      );
      FlutterSecureStorage.setMockInitialValues({});
      await store.restoreBackupApiKeys(archive);
      expect(await store.readApiKey('p1', target: 'endpoint-1'), 'example-key');
      expect(await store.readApiKey('p1', target: 'other-endpoint'), isNull);
      expect(await store.getMomentsApiKeyTarget(), 'moments-target');
      expect(await store.getMomentsApiKey(), 'example-moments-key');
    },
  );

  test(
    'invalid backup credentials are rejected before any secure writes',
    () async {
      final store = ProviderProfileCredentialStore();
      await store.writeApiKey('p1', 'original-key', target: 'endpoint-1');
      final archive = jsonEncode({
        'profile.p1.api_key': jsonEncode({
          'api_key': 'replacement',
          'target': 'endpoint-1',
        }),
        'unrelated.preference': 'not an API key',
      });
      await expectLater(
        store.restoreBackupApiKeys(archive),
        throwsFormatException,
      );
      expect(
        await store.readApiKey('p1', target: 'endpoint-1'),
        'original-key',
      );
    },
  );

  test('per-profile API keys can be written, read, and deleted', () async {
    final store = ProviderProfileCredentialStore();
    await store.writeApiKey('p1', 'key-1', target: 'endpoint-1');
    await store.writeApiKey('p2', 'key-2', target: 'endpoint-2');

    expect(await store.readApiKey('p1', target: 'endpoint-1'), 'key-1');
    expect(await store.readApiKey('p2', target: 'endpoint-2'), 'key-2');

    await store.deleteApiKey('p1');
    expect(await store.readApiKey('p1', target: 'endpoint-1'), isNull);
    expect(await store.readApiKey('p2', target: 'endpoint-2'), 'key-2');
  });

  test(
    'profile credentials reject restored endpoints and unbound legacy keys',
    () async {
      final store = ProviderProfileCredentialStore();
      final original = ProviderProfileCredentialStore.profileCredentialTarget(
        ProviderKindView.openAiCompatible,
        'https://original.example/v1',
      );
      final restored = ProviderProfileCredentialStore.profileCredentialTarget(
        ProviderKindView.openAiCompatible,
        'https://restored.example/v1',
      );
      await store.writeApiKey('same-id', 'synthetic-key', target: original);
      expect(await store.readApiKey('same-id', target: restored), isNull);
      expect(
        await store.readApiKey('same-id', target: original),
        'synthetic-key',
      );
      FlutterSecureStorage.setMockInitialValues({
        'profile.same-id.api_key': 'unbound-key',
      });
      expect(await store.readApiKey('same-id', target: original), isNull);
    },
  );

  test(
    'failed profile saves preserve the original credential target',
    () async {
      final store = ProviderProfileCredentialStore();
      await store.writeApiKey('same-id', 'original-key', target: 'original');
      final rollback = await store.captureApiKeyRollback('same-id');
      expect(await store.readApiKey('same-id', target: 'restored'), isNull);
      await store.writeApiKey('same-id', 'new-key', target: 'restored');
      await rollback();
      expect(
        await store.readApiKey('same-id', target: 'original'),
        'original-key',
      );
      expect(await store.readApiKey('same-id', target: 'restored'), isNull);
    },
  );

  test(
    'moments preset API key is stored and retrieved independently',
    () async {
      final store = ProviderProfileCredentialStore();
      await store.saveMomentsApiKey('moments-secret-key');
      expect(await store.getMomentsApiKey(), 'moments-secret-key');

      await store.saveMomentsApiKey('');
      expect(await store.getMomentsApiKey(), isNull);
    },
  );

  test(
    'Moments credentials are only hydrated for their saved target',
    () async {
      final store = ProviderProfileCredentialStore();
      await store.saveMomentsApiKey('test-key', target: 'original endpoint');
      expect(
        await store.getMomentsApiKey(target: 'original endpoint'),
        'test-key',
      );
      expect(await store.getMomentsApiKey(target: 'restored endpoint'), isNull);
      expect(await store.getMomentsApiKeyTarget(), 'original endpoint');
      FlutterSecureStorage.setMockInitialValues({
        'kevera.moments.preset_api_key': 'old-unbound-key',
      });
      expect(await store.getMomentsApiKey(target: 'restored endpoint'), isNull);
    },
  );

  test('migrates legacy credentials, activates selected profile, and is idempotent', () async {
    FlutterSecureStorage.setMockInitialValues({
      'selected_provider_kind': 'openai_compatible',
      'openai_compatible_base_url': 'https://api.openai.com/v1',
      'openai_compatible_api_key': 'sk-legacy-openai',
      'openai_compatible_model': 'gpt-4o',
      'gemini_api_key': 'sk-legacy-gemini',
      'gemini_model': 'gemini-1.5-flash',
      'moments_preset_api_key': 'moments-legacy-key',
    });

    final store = ProviderProfileCredentialStore();
    final core = FakeMigrationCore();

    await store.migrateLegacyCredentialsIfPresent(core);

    expect(core.createdProfiles.length, 2);
    expect(core.activatedIds.length, 1);
    expect(core.activatedIds.first, 'prof-1');

    expect(
      await store.readApiKey(
        'prof-1',
        target: ProviderProfileCredentialStore.profileCredentialTarget(
          ProviderKindView.openAiCompatible,
          'https://api.openai.com/v1',
        ),
      ),
      'sk-legacy-openai',
    );
    expect(
      await store.readApiKey(
        'prof-2',
        target: ProviderProfileCredentialStore.profileCredentialTarget(
          ProviderKindView.gemini,
          '',
        ),
      ),
      'sk-legacy-gemini',
    );
    expect(await store.getMomentsApiKey(), 'moments-legacy-key');

    // Calling migration again does nothing
    await store.migrateLegacyCredentialsIfPresent(core);
    expect(core.createdProfiles.length, 2);
  });

  test(
    'resumes a failed migration without creating duplicate profiles',
    () async {
      FlutterSecureStorage.setMockInitialValues({
        'selected_provider_kind': 'openai_compatible',
        'openai_compatible_base_url': 'https://api.openai.com/v1',
        'openai_compatible_api_key': 'sk-legacy-openai',
        'openai_compatible_model': 'gpt-4o',
        'gemini_api_key': 'sk-legacy-gemini',
        'gemini_model': 'gemini-1.5-flash',
      });

      final store = ProviderProfileCredentialStore();
      final core = FakeMigrationCore()
        ..nextActivationError = StateError('activation interrupted');

      await expectLater(
        store.migrateLegacyCredentialsIfPresent(core),
        throwsStateError,
      );
      expect(core.createdProfiles, hasLength(2));

      await store.migrateLegacyCredentialsIfPresent(core);

      expect(core.createdProfiles, hasLength(2));
      expect(
        await store.readApiKey(
          'prof-1',
          target: ProviderProfileCredentialStore.profileCredentialTarget(
            ProviderKindView.openAiCompatible,
            'https://api.openai.com/v1',
          ),
        ),
        'sk-legacy-openai',
      );
      expect(
        await store.readApiKey(
          'prof-2',
          target: ProviderProfileCredentialStore.profileCredentialTarget(
            ProviderKindView.gemini,
            '',
          ),
        ),
        'sk-legacy-gemini',
      );
    },
  );
}
