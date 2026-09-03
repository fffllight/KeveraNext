import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profile_edit_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';

class MockProfileCore implements KeveraCore {
  ProviderProfileInput? lastCreatedInput;
  ProviderProfileInput? lastUpdatedInput;

  @override
  Future<ProviderProfileView> createProviderProfile({
    required ProviderProfileInput input,
  }) async {
    lastCreatedInput = input;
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
  Future<ProviderProfileView> updateProviderProfile({
    required String id,
    required ProviderProfileInput input,
  }) async {
    lastUpdatedInput = input;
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

  Widget createWidget({
    required KeveraCore core,
    ProviderProfileView? profile,
  }) {
    return MaterialApp(
      home: ProviderProfileEditPage(
        core: core,
        credentialStore: ProviderProfileCredentialStore(),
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
}
