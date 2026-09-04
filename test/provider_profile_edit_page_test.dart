import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profile_edit_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';

class MockProfileCore implements KeveraCore {
  ProviderProfileInput? lastCreatedInput;
  ProviderProfileInput? lastUpdatedInput;
  final List<ProviderProfileInput> updatedInputs = [];
  final List<String> deletedProfileIds = [];
  final List<String> activationKeys = [];
  Completer<void>? createGate;
  Object? nextActivationError;
  int createCallCount = 0;

  @override
  Future<ProviderProfileView> createProviderProfile({
    required ProviderProfileInput input,
  }) async {
    createCallCount++;
    lastCreatedInput = input;
    await createGate?.future;
    return ProviderProfileView(
      id: 'p-new',
      displayName: input.displayName,
      kind: input.kind,
      baseUrl: input.baseUrl,
      model: input.model,
      allowInsecureHttp: input.allowInsecureHttp,
      contextWindowTokens: input.contextWindowTokens,
      responseReserveTokens: input.responseReserveTokens,
      isActive: false,
      position: 0,
      createdAtMs: 0,
      updatedAtMs: 0,
      reasoningEffort: input.reasoningEffort,
      useResponsesApi: input.useResponsesApi,
    );
  }

  @override
  Future<List<ProviderProfileView>> deleteProviderProfile({
    required String id,
  }) async {
    deletedProfileIds.add(id);
    return const [];
  }

  @override
  Future<ProviderProfileView> updateProviderProfile({
    required String id,
    required ProviderProfileInput input,
  }) async {
    lastUpdatedInput = input;
    updatedInputs.add(input);
    return ProviderProfileView(
      id: id,
      displayName: input.displayName,
      kind: input.kind,
      baseUrl: input.baseUrl,
      model: input.model,
      allowInsecureHttp: input.allowInsecureHttp,
      contextWindowTokens: input.contextWindowTokens,
      responseReserveTokens: input.responseReserveTokens,
      isActive: false,
      position: 0,
      createdAtMs: 0,
      updatedAtMs: 0,
      reasoningEffort: input.reasoningEffort,
      useResponsesApi: input.useResponsesApi,
    );
  }

  @override
  Future<ProviderSummaryView> activateProviderProfile({
    required String id,
    required String apiKey,
  }) async {
    activationKeys.add(apiKey);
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

class FailingCredentialStore extends ProviderProfileCredentialStore {
  FailingCredentialStore({this.failReads = false, this.failWrites = false});

  final bool failReads;
  final bool failWrites;

  @override
  Future<String?> readApiKey(String profileId, {required String target}) async {
    if (failReads) {
      throw StateError('secure storage read failed');
    }
    return super.readApiKey(profileId, target: target);
  }

  @override
  Future<void> writeApiKey(
    String profileId,
    String apiKey, {
    required String target,
  }) async {
    if (failWrites) {
      throw StateError('secure storage write failed');
    }
    await super.writeApiKey(profileId, apiKey, target: target);
  }
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  Widget createWidget({
    required KeveraCore core,
    ProviderProfileView? profile,
    ProviderProfileCredentialStore? credentialStore,
  }) {
    return MaterialApp(
      home: ProviderProfileEditPage(
        core: core,
        credentialStore: credentialStore ?? ProviderProfileCredentialStore(),
        profile: profile,
      ),
    );
  }

  testWidgets(
    'renders reasoning effort dropdown, responses switch and gemini base url',
    (tester) async {
      tester.view.physicalSize = const Size(800, 1200);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final core = MockProfileCore();
      await tester.pumpWidget(createWidget(core: core));
      await tester.pumpAndSettle();

      // Verify reasoning effort dropdown exists with Auto (Default)
      expect(find.text('Reasoning Effort'), findsOneWidget);
      expect(find.text('Auto (Default)'), findsOneWidget);

      // Verify Use Responses API switch exists for OpenAI
      expect(find.text('Use Responses API'), findsOneWidget);

      // API Base URL field has OpenAI label
      expect(find.text('API Base URL'), findsOneWidget);

      // Switch protocol to Gemini
      await tester.tap(find.text('Gemini'));
      await tester.pumpAndSettle();

      // In Gemini mode, Base URL label says (Optional)
      expect(find.text('API Base URL (Optional)'), findsOneWidget);

      // In Gemini mode, Use Responses API switch is hidden
      expect(find.text('Use Responses API'), findsNothing);
    },
  );

  testWidgets('saves reasoning effort and use responses api on submit', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(800, 1400);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);

    final core = MockProfileCore();
    await tester.pumpWidget(createWidget(core: core));
    await tester.pumpAndSettle();

    // Enter display name, base url, model
    final textFields = find.byType(TextField);
    await tester.enterText(textFields.at(0), 'My OpenAI');
    await tester.enterText(textFields.at(1), 'https://api.openai.com/v1');
    await tester.enterText(textFields.at(2), 'gpt-5.1');

    // Toggle Use Responses API switch
    final responsesSwitch = find.widgetWithText(
      SwitchListTile,
      'Use Responses API',
    );
    await tester.tap(responsesSwitch);
    await tester.pumpAndSettle();

    // Select 'High' reasoning effort
    await tester.tap(find.text('Auto (Default)'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('High').last);
    await tester.pumpAndSettle();

    // Uncheck activate immediately so it doesn't try activating
    final activateSwitch = find.widgetWithText(
      SwitchListTile,
      'Activate Immediately',
    );
    await tester.tap(activateSwitch);
    await tester.pumpAndSettle();

    // Tap Save button
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();

    expect(core.lastCreatedInput, isNotNull);
    expect(core.lastCreatedInput!.displayName, 'My OpenAI');
    expect(core.lastCreatedInput!.model, 'gpt-5.1');
    expect(core.lastCreatedInput!.useResponsesApi, isTrue);
    expect(core.lastCreatedInput!.reasoningEffort, 'high');
  });

  testWidgets('failed credential write removes the newly created profile', (
    tester,
  ) async {
    final core = MockProfileCore();
    final store = FailingCredentialStore(failWrites: true);
    await tester.pumpWidget(createWidget(core: core, credentialStore: store));
    await tester.pumpAndSettle();

    final textFields = find.byType(TextField);
    await tester.enterText(textFields.at(0), 'Profile');
    await tester.enterText(textFields.at(1), 'https://example.com/v1');
    await tester.enterText(textFields.at(2), 'model');
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();

    expect(core.deletedProfileIds, ['p-new']);
    expect(find.textContaining('Failed to save profile'), findsOneWidget);
    expect(find.byType(ProviderProfileEditPage), findsOneWidget);
  });

  testWidgets('save action cannot submit the same profile twice', (
    tester,
  ) async {
    final core = MockProfileCore()..createGate = Completer<void>();
    await tester.pumpWidget(createWidget(core: core));
    await tester.pumpAndSettle();

    final textFields = find.byType(TextField);
    await tester.enterText(textFields.at(0), 'Profile');
    await tester.enterText(textFields.at(1), 'https://example.com/v1');
    await tester.enterText(textFields.at(2), 'model');
    await tester.tap(find.text('Save'));
    await tester.pump();
    await tester.tap(find.text('Saving…'));
    await tester.pump();

    expect(core.createCallCount, 1);
    core.createGate!.complete();
    await tester.pumpAndSettle();
  });

  testWidgets(
    'credential read failure shows a retry state instead of hanging',
    (tester) async {
      const profile = ProviderProfileView(
        id: 'p-existing',
        displayName: 'Existing',
        kind: ProviderKindView.openAiCompatible,
        baseUrl: 'https://example.com/v1',
        model: 'model',
        allowInsecureHttp: false,
        isActive: false,
        position: 0,
        createdAtMs: 0,
        updatedAtMs: 0,
        useResponsesApi: false,
      );
      await tester.pumpWidget(
        createWidget(
          core: MockProfileCore(),
          profile: profile,
          credentialStore: FailingCredentialStore(failReads: true),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Could not load credentials'), findsOneWidget);
      expect(find.text('Retry'), findsOneWidget);
      expect(find.byType(CircularProgressIndicator), findsNothing);
    },
  );

  testWidgets('failed active-profile activation restores metadata and key', (
    tester,
  ) async {
    const profile = ProviderProfileView(
      id: 'p-existing',
      displayName: 'Existing',
      kind: ProviderKindView.openAiCompatible,
      baseUrl: 'https://old.example/v1',
      model: 'old-model',
      allowInsecureHttp: false,
      isActive: true,
      position: 0,
      createdAtMs: 0,
      updatedAtMs: 0,
      useResponsesApi: false,
    );
    final core = MockProfileCore()
      ..nextActivationError = StateError('activation failed');
    final store = ProviderProfileCredentialStore();
    await store.writeApiKey(
      profile.id,
      'old-key',
      target: ProviderProfileCredentialStore.profileCredentialTarget(
        profile.kind,
        profile.baseUrl,
      ),
    );
    await tester.pumpWidget(
      createWidget(core: core, profile: profile, credentialStore: store),
    );
    await tester.pumpAndSettle();

    final textFields = find.byType(TextField);
    await tester.enterText(textFields.at(0), 'Changed');
    await tester.enterText(textFields.at(1), 'https://new.example/v1');
    await tester.enterText(textFields.at(2), 'new-model');
    await tester.enterText(textFields.at(3), 'new-key');
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();

    expect(core.updatedInputs, hasLength(2));
    expect(core.updatedInputs.first.displayName, 'Changed');
    expect(core.updatedInputs.last.displayName, 'Existing');
    expect(
      await store.readApiKey(
        profile.id,
        target: ProviderProfileCredentialStore.profileCredentialTarget(
          profile.kind,
          profile.baseUrl,
        ),
      ),
      'old-key',
    );
    expect(core.activationKeys, ['new-key', 'old-key']);
    expect(find.textContaining('Failed to save profile'), findsOneWidget);
  });
}
