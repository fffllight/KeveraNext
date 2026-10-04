import 'dart:convert';

import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/model_tasks.dart';
import 'package:kevera_next/src/rust/api/moments.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/api/providers.dart';

class ProviderProfileCredentialStore {
  ProviderProfileCredentialStore({FlutterSecureStorage? storage})
    : _storage = storage ?? const FlutterSecureStorage();

  Future<T> _secure<T>(Future<T> operation) async {
    try {
      return await operation;
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled('Secure storage', error, stack);
      rethrow;
    }
  }

  static ProviderKindView supplierKind(String kind) => switch (kind) {
    'gemini' => ProviderKindView.gemini,
    'claude' => ProviderKindView.claude,
    _ => ProviderKindView.openAiCompatible,
  };

  static String supplierTarget(SupplierInput input) =>
      profileCredentialTarget(supplierKind(input.kind), input.baseUrl);

  Future<String> readHeaders(String id, String target) async {
    final raw = await _secure(_storage.read(key: 'request.$id.headers'));
    if (raw == null) return '{}';
    final record = jsonDecode(raw) as Map<String, dynamic>;
    return record['target'] == target ? record['headers'] as String : '{}';
  }

  Future<void> writeHeaders(String id, String target, String headers) async {
    parseHeaders(headers);
    await _secure(
      _storage.write(
        key: 'request.$id.headers',
        value: jsonEncode({'target': target, 'headers': headers}),
      ),
    );
  }

  static List<RequestHeader> parseHeaders(String raw) {
    final decoded = jsonDecode(raw.trim().isEmpty ? '{}' : raw);
    if (decoded is! Map<String, dynamic> ||
        decoded.values.any((value) => value is! String)) {
      throw const FormatException(
        'Headers must be a JSON object with string values.',
      );
    }
    return decoded.entries
        .map(
          (entry) =>
              RequestHeader(name: entry.key, value: entry.value as String),
        )
        .toList();
  }

  Future<Future<void> Function()> captureHeadersRollback(String id) async {
    final key = 'request.$id.headers';
    final previous = await _secure(_storage.read(key: key));
    return () => previous == null
        ? _secure(_storage.delete(key: key))
        : _secure(_storage.write(key: key, value: previous));
  }

  Future<void> deleteHeaders(String id) =>
      _secure(_storage.delete(key: 'request.$id.headers'));

  Future<List<RequestHeader>> modelHeaders(
    String providerId,
    String modelId,
    String target,
  ) async => [
    ...parseHeaders(await readHeaders('provider.$providerId', target)),
    ...parseHeaders(await readHeaders('model.$modelId', target)),
  ];

  Future<void> activate(KeveraCore core, ProviderProfileView profile) async {
    final providerId = profile.providerId ?? profile.id;
    final target = profileCredentialTarget(profile.kind, profile.baseUrl);
    final key = await readApiKey(providerId, target: target);
    await core.activateModel(
      id: profile.id,
      credentialTarget: target,
      apiKey: key ?? '',
      headers: await modelHeaders(providerId, profile.id, target),
    );
  }

  Future<void> refreshContextSummaryCredentials(KeveraCore core) async {
    await core.bindContextSummaryModel(
      modelId: '',
      credentialTarget: '',
      apiKey: '',
      headers: [],
    );
    if (!await core.getContextSummaryEnabled()) return;
    final settings = await core.getModelTaskSettings(
      task: ModelTask.contextSummary,
    );
    if (settings.modelId == null) return;
    final profile = (await core.listProviderProfiles())
        .where((p) => p.id == settings.modelId)
        .firstOrNull;
    if (profile == null) return;
    final providerId = profile.providerId ?? profile.id;
    final target = profileCredentialTarget(profile.kind, profile.baseUrl);
    final key = await readApiKey(providerId, target: target);
    await core.bindContextSummaryModel(
      modelId: profile.id,
      credentialTarget: target,
      apiKey: key ?? '',
      headers: await modelHeaders(providerId, profile.id, target),
    );
  }

  Future<void> refreshMomentsCredentials(KeveraCore core) async {
    final preset = (await core.getMomentSettings()).modelPreset;
    if (preset?.profileId == null) return;
    final profiles = await core.listProviderProfiles();
    final profile = profiles
        .where((p) => p.id == preset!.profileId)
        .firstOrNull;
    if (profile == null) return;
    final providerId = profile.providerId ?? profile.id;
    final target = profileCredentialTarget(profile.kind, profile.baseUrl);
    final key = await readApiKey(providerId, target: target);
    final headers = await modelHeaders(providerId, profile.id, target);
    await core.setMomentsModelCredentials(
      id: profile.id,
      kind: switch (profile.kind) {
        ProviderKindView.openAiCompatible => 'openai_compatible',
        ProviderKindView.claude => 'claude',
        ProviderKindView.gemini => 'gemini',
        ProviderKindView.unconfigured => 'unconfigured',
      },
      baseUrl: profile.baseUrl,
      apiKey: key ?? '',
      headers: headers,
    );
  }

  static bool _isBackupApiKeyName(String name) =>
      RegExp(r'^profile\.[a-zA-Z0-9_-]+\.api_key$').hasMatch(name) ||
      name == _momentsApiKeyKey;

  static bool _isBoundApiKeyRecord(String value) {
    try {
      final record = jsonDecode(value);
      return record is Map<String, dynamic> &&
          record['api_key'] is String &&
          (record['api_key'] as String).trim().isNotEmpty &&
          record['target'] is String &&
          (record['target'] as String).isNotEmpty;
    } on FormatException {
      return false;
    }
  }

  Future<String> exportBackupApiKeys() async {
    final records = await _secure(_storage.readAll());
    return jsonEncode({
      for (final entry in records.entries)
        if (_isBackupApiKeyName(entry.key) && _isBoundApiKeyRecord(entry.value))
          entry.key: entry.value,
    });
  }

  Future<void> restoreBackupApiKeys(String json) async {
    final records = jsonDecode(json);
    if (records is! Map<String, dynamic> ||
        records.entries.any(
          (entry) =>
              !_isBackupApiKeyName(entry.key) ||
              entry.value is! String ||
              !_isBoundApiKeyRecord(entry.value as String),
        )) {
      throw const FormatException('Invalid backup API key records.');
    }
    for (final entry in records.entries) {
      await _secure(
        _storage.write(key: entry.key, value: entry.value as String),
      );
    }
  }

  static const _profileApiKeyPrefix = 'profile.';
  static const _profileApiKeySuffix = '.api_key';
  static const _momentsApiKeyKey = 'kevera.moments.preset_api_key';
  static const _migrationDoneKey = 'kevera.migration.provider_profiles_v1_done';

  // Legacy keys for migration
  static const _legacySelectedKindKey = 'selected_provider_kind';
  static const _legacyOpenAiBaseUrlKey = 'openai_compatible_base_url';
  static const _legacyOpenAiApiKeyKey = 'openai_compatible_api_key';
  static const _legacyOpenAiModelKey = 'openai_compatible_model';
  static const _legacyOpenAiAllowInsecureHttpKey =
      'openai_compatible_allow_insecure_http';
  static const _legacyOpenAiContextWindowKey =
      'openai_compatible_context_window';
  static const _legacyOpenAiResponseReserveKey =
      'openai_compatible_response_reserve';
  static const _legacyGeminiApiKeyKey = 'gemini_api_key';
  static const _legacyGeminiModelKey = 'gemini_model';
  static const _legacyGeminiContextWindowKey = 'gemini_context_window';
  static const _legacyGeminiResponseReserveKey = 'gemini_response_reserve';
  static const _legacyMomentsApiKeyKey = 'moments_preset_api_key';

  final FlutterSecureStorage _storage;

  static String _apiKeyKey(String profileId) =>
      '$_profileApiKeyPrefix$profileId$_profileApiKeySuffix';

  static String profileCredentialTarget(
    ProviderKindView kind,
    String baseUrl,
  ) => jsonEncode([kind.name, baseUrl.trim().replaceFirst(RegExp(r'/+$'), '')]);

  Future<String?> readApiKey(String profileId, {required String target}) async {
    final value = await _secure(_storage.read(key: _apiKeyKey(profileId)));
    if (value == null) return null;
    try {
      final record = jsonDecode(value);
      if (record is! Map || record['target'] != target) return null;
      final key = record['api_key'];
      return key is String && key.trim().isNotEmpty ? key.trim() : null;
    } on FormatException {
      // Unbound keys cannot safely be attached to a restored endpoint.
      return null;
    }
  }

  Future<void> writeApiKey(
    String profileId,
    String apiKey, {
    required String target,
  }) async {
    final key = _apiKeyKey(profileId);
    final trimmed = apiKey.trim();
    if (trimmed.isEmpty) {
      await _secure(_storage.delete(key: key));
    } else {
      await _secure(
        _storage.write(
          key: key,
          value: jsonEncode({'api_key': trimmed, 'target': target}),
        ),
      );
    }
  }

  // Roll back the exact record, including keys bound to a different endpoint.
  Future<Future<void> Function()> captureApiKeyRollback(
    String profileId,
  ) async {
    final key = _apiKeyKey(profileId);
    final previous = await _secure(_storage.read(key: key));
    return () => previous == null
        ? _secure(_storage.delete(key: key))
        : _secure(_storage.write(key: key, value: previous));
  }

  Future<void> deleteApiKey(String profileId) async {
    final key = _apiKeyKey(profileId);
    await _secure(_storage.delete(key: key));
  }

  static String momentsCredentialTarget(ProviderPresetView preset) =>
      jsonEncode([
        preset.profileId,
        preset.kind,
        preset.baseUrl,
        preset.model,
        preset.allowInsecureHttp,
      ]);

  Future<void> saveMomentsApiKey(String apiKey, {String? target}) {
    if (apiKey.trim().isEmpty) {
      return _secure(_storage.delete(key: _momentsApiKeyKey));
    }
    return _secure(
      _storage.write(
        key: _momentsApiKeyKey,
        value: jsonEncode({'api_key': apiKey.trim(), 'target': target}),
      ),
    );
  }

  Future<String?> getMomentsApiKeyTarget() async {
    final value = await _secure(_storage.read(key: _momentsApiKeyKey));
    if (value == null) return null;
    try {
      final record = jsonDecode(value);
      return record is Map ? record['target'] as String? : null;
    } on FormatException {
      return null;
    }
  }

  Future<String?> getMomentsApiKey({String? target}) async {
    var val = await _secure(_storage.read(key: _momentsApiKeyKey));
    if (val == null || val.trim().isEmpty) {
      val = await _secure(_storage.read(key: _legacyMomentsApiKeyKey));
      if (val != null && val.trim().isNotEmpty) {
        await _secure(
          _storage.write(key: _momentsApiKeyKey, value: val.trim()),
        );
        await _secure(_storage.delete(key: _legacyMomentsApiKeyKey));
      }
    }
    if (val != null) {
      try {
        final record = jsonDecode(val);
        if (record is Map) {
          if (target != null && record['target'] != target) return null;
          val = record['api_key'] as String?;
        } else if (target != null) {
          return null;
        }
      } on FormatException {
        // Old unbound credentials cannot be attached to a restored target.
        if (target != null) return null;
      }
    }
    final trimmed = val?.trim();
    return (trimmed != null && trimmed.isNotEmpty) ? trimmed : null;
  }

  ProviderProfileView? _findMigratedProfile(
    List<ProviderProfileView> profiles,
    ProviderProfileInput input,
  ) {
    for (final profile in profiles) {
      if (profile.displayName == input.displayName &&
          profile.kind == input.kind &&
          profile.baseUrl == input.baseUrl &&
          profile.model == input.model &&
          profile.allowInsecureHttp == input.allowInsecureHttp &&
          profile.contextWindowTokens == input.contextWindowTokens &&
          profile.responseReserveTokens == input.responseReserveTokens &&
          profile.reasoningEffort == input.reasoningEffort &&
          profile.useResponsesApi == input.useResponsesApi) {
        return profile;
      }
    }
    return null;
  }

  Future<void> migrateLegacyCredentialsIfPresent(KeveraCore core) async {
    final migrationDone = await _secure(_storage.read(key: _migrationDoneKey));
    if (migrationDone == 'true') {
      return;
    }

    final all = await _secure(_storage.readAll());
    final profiles = [...await core.listProviderProfiles()];

    final openAiKey = all[_legacyOpenAiApiKeyKey]?.trim();
    final openAiUrl = all[_legacyOpenAiBaseUrlKey]?.trim();
    final openAiModel = all[_legacyOpenAiModelKey]?.trim();
    final openAiInsecure = all[_legacyOpenAiAllowInsecureHttpKey] == 'true';
    final openAiWindow = int.tryParse(all[_legacyOpenAiContextWindowKey] ?? '');
    final openAiReserve = int.tryParse(
      all[_legacyOpenAiResponseReserveKey] ?? '',
    );

    final geminiKey = all[_legacyGeminiApiKeyKey]?.trim();
    final geminiModel = all[_legacyGeminiModelKey]?.trim();
    final geminiWindow = int.tryParse(all[_legacyGeminiContextWindowKey] ?? '');
    final geminiReserve = int.tryParse(
      all[_legacyGeminiResponseReserveKey] ?? '',
    );

    final selectedKind = all[_legacySelectedKindKey]?.trim();

    String? openAiProfileId;
    if (openAiKey != null &&
        openAiKey.isNotEmpty &&
        openAiUrl != null &&
        openAiUrl.isNotEmpty) {
      final input = ProviderProfileInput(
        displayName: 'Migrated OpenAI',
        kind: ProviderKindView.openAiCompatible,
        baseUrl: openAiUrl,
        model: (openAiModel != null && openAiModel.isNotEmpty)
            ? openAiModel
            : 'default',
        allowInsecureHttp: openAiInsecure,
        contextWindowTokens: (openAiWindow != null && openAiReserve != null)
            ? BigInt.from(openAiWindow)
            : null,
        responseReserveTokens: (openAiWindow != null && openAiReserve != null)
            ? BigInt.from(openAiReserve)
            : null,
        useResponsesApi: false,
      );
      final view =
          _findMigratedProfile(profiles, input) ??
          await core.createProviderProfile(input: input);
      if (!profiles.any((profile) => profile.id == view.id)) {
        profiles.add(view);
      }
      openAiProfileId = view.id;
      await writeApiKey(
        view.id,
        openAiKey,
        target: profileCredentialTarget(view.kind, view.baseUrl),
      );
    }

    String? geminiProfileId;
    if (geminiKey != null && geminiKey.isNotEmpty) {
      final input = ProviderProfileInput(
        displayName: 'Migrated Gemini',
        kind: ProviderKindView.gemini,
        baseUrl: '',
        model: (geminiModel != null && geminiModel.isNotEmpty)
            ? geminiModel
            : 'gemini-2.0-flash',
        allowInsecureHttp: false,
        contextWindowTokens: (geminiWindow != null && geminiReserve != null)
            ? BigInt.from(geminiWindow)
            : null,
        responseReserveTokens: (geminiWindow != null && geminiReserve != null)
            ? BigInt.from(geminiReserve)
            : null,
        useResponsesApi: false,
      );
      final view =
          _findMigratedProfile(profiles, input) ??
          await core.createProviderProfile(input: input);
      if (!profiles.any((profile) => profile.id == view.id)) {
        profiles.add(view);
      }
      geminiProfileId = view.id;
      await writeApiKey(
        view.id,
        geminiKey,
        target: profileCredentialTarget(view.kind, view.baseUrl),
      );
    }

    if (selectedKind == 'openai_compatible' &&
        openAiProfileId != null &&
        openAiKey != null) {
      await activate(core, profiles.firstWhere((p) => p.id == openAiProfileId));
    } else if (selectedKind == 'gemini' &&
        geminiProfileId != null &&
        geminiKey != null) {
      await activate(core, profiles.firstWhere((p) => p.id == geminiProfileId));
    }

    // Migrate moments key if present
    final legacyMomentsKey = all[_legacyMomentsApiKeyKey]?.trim();
    if (legacyMomentsKey != null && legacyMomentsKey.isNotEmpty) {
      await _secure(
        _storage.write(key: _momentsApiKeyKey, value: legacyMomentsKey),
      );
    }

    // Clean up legacy keys
    await _secure(_storage.delete(key: _legacySelectedKindKey));
    await _secure(_storage.delete(key: _legacyOpenAiBaseUrlKey));
    await _secure(_storage.delete(key: _legacyOpenAiApiKeyKey));
    await _secure(_storage.delete(key: _legacyOpenAiModelKey));
    await _secure(_storage.delete(key: _legacyOpenAiAllowInsecureHttpKey));
    await _secure(_storage.delete(key: _legacyOpenAiContextWindowKey));
    await _secure(_storage.delete(key: _legacyOpenAiResponseReserveKey));
    await _secure(_storage.delete(key: _legacyGeminiApiKeyKey));
    await _secure(_storage.delete(key: _legacyGeminiModelKey));
    await _secure(_storage.delete(key: _legacyGeminiContextWindowKey));
    await _secure(_storage.delete(key: _legacyGeminiResponseReserveKey));
    await _secure(_storage.delete(key: _legacyMomentsApiKeyKey));

    await _secure(_storage.write(key: _migrationDoneKey, value: 'true'));
  }
}

typedef ProviderCredentialStore = ProviderProfileCredentialStore;
