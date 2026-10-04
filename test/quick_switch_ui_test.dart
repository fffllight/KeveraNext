import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/chat/widgets/model_quick_switch_sheet.dart';
import 'package:kevera_next/chat/widgets/prompt_context_quick_switch_sheet.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/generation.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/api/providers.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class FakeQuickSwitchCore implements KeveraCore {
  FakeQuickSwitchCore({
    required this.conversation,
    required this.characters,
    required this.personas,
    required this.presets,
    required List<ProviderProfileView> profiles,
  }) : profiles = List<ProviderProfileView>.from(profiles);

  ConversationView conversation;
  final List<CharacterView> characters;
  final List<PersonaView> personas;
  final List<PromptPresetSummaryView> presets;
  final List<ProviderProfileView> profiles;

  String? lastActivatedProfileId;
  String? updatedCharacterId;
  String? updatedPersonaId;
  String? updatedPromptPresetId;

  @override
  Future<String> createGenerationSubscription() async => 'test-watch';
  @override
  Future<void> unwatchGenerations({required String subscriptionId}) async {}
  @override
  Stream<GenerationWatchUpdate> watchGenerations({
    required String subscriptionId,
  }) => const Stream.empty();

  @override
  Future<List<ConversationView>> listConversations() async => [conversation];

  @override
  Future<List<MessageView>> loadMessages({
    required String conversationId,
  }) async => const [];

  @override
  Future<CharacterView?> getCharacter({required String id}) async {
    for (final c in characters) {
      if (c.id == id) return c;
    }
    return null;
  }

  @override
  Future<List<CharacterView>> listCharacters() async => characters;

  @override
  Future<List<PersonaView>> listPersonas() async => personas;

  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async => presets;

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => profiles;

  @override
  Future<List<SupplierView>> listSuppliers() async => [
    for (final p in profiles)
      SupplierView(
        id: p.id,
        config: SupplierInput(
          displayName: p.displayName,
          kind: 'openai_compatible',
          baseUrl: p.baseUrl,
          allowInsecureHttp: false,
          customBody: '{}',
        ),
      ),
  ];
  @override
  Future<List<ModelView>> listModels({String? providerId}) async => [
    for (final p in profiles.where(
      (p) => providerId == null || p.id == providerId,
    ))
      ModelView(
        id: p.id,
        providerId: p.id,
        isActive: p.isActive,
        config: ModelInput(
          displayName: p.displayName,
          model: p.model,
          protocol: 'openai_compatible',
          customBody: '{}',
          favorite: false,
          singleSystemMessage: false,
        ),
      ),
  ];

  @override
  Future<ProviderSummaryView> activateModel({
    required String credentialTarget,
    required String id,
    required String apiKey,
    required List<RequestHeader> headers,
  }) async {
    lastActivatedProfileId = id;
    for (var index = 0; index < profiles.length; index++) {
      final profile = profiles[index];
      profiles[index] = ProviderProfileView(
        id: profile.id,
        displayName: profile.displayName,
        kind: profile.kind,
        baseUrl: profile.baseUrl,
        model: profile.model,
        allowInsecureHttp: profile.allowInsecureHttp,
        contextWindowTokens: profile.contextWindowTokens,
        responseReserveTokens: profile.responseReserveTokens,
        isActive: profile.id == id,
        position: profile.position,
        createdAtMs: profile.createdAtMs,
        updatedAtMs: profile.updatedAtMs,
        reasoningEffort: profile.reasoningEffort,
        useResponsesApi: profile.useResponsesApi,
      );
    }
    return const ProviderSummaryView(
      kind: ProviderKindView.openAiCompatible,
      model: 'test-model',
    );
  }

  @override
  Future<void> updateConversationProfile({
    required String conversationId,
    String? characterId,
    String? personaId,
    required String promptPresetId,
  }) async {
    updatedCharacterId = characterId;
    updatedPersonaId = personaId;
    updatedPromptPresetId = promptPresetId;
    conversation = ConversationView(
      id: conversation.id,
      title: conversation.title,
      isPinned: conversation.isPinned,
      isArchived: conversation.isArchived,
      createdAtMs: conversation.createdAtMs,
      updatedAtMs: conversation.updatedAtMs,
      lastActivityAtMs: conversation.lastActivityAtMs,
      characterId: characterId,
      personaId: personaId,
      promptPresetId: promptPresetId,
    );
  }

  @override
  Future<List<SwipeGroupView>> listSwipeGroups({
    required String conversationId,
  }) async => [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  final testConv = const ConversationView(
    id: 'conv-1',
    title: 'Adventures in Eldoria',
    characterId: 'char-1',
    personaId: null,
    isPinned: false,
    isArchived: false,
    createdAtMs: 0,
    updatedAtMs: 0,
    lastActivityAtMs: 0,
    promptPresetId: 'preset-1',
  );

  final testChars = [
    const CharacterView(
      id: 'char-1',
      name: 'Aria the Bard',
      definition: 'A friendly singing bard',
      alternateGreetings: [],
      createdAtMs: 0,
      updatedAtMs: 0,
    ),
    const CharacterView(
      id: 'char-2',
      name: 'Kaelen the Knight',
      definition: 'A noble protector',
      alternateGreetings: [],
      createdAtMs: 0,
      updatedAtMs: 0,
    ),
  ];

  final testPersonas = [
    const PersonaView(
      id: 'persona-1',
      name: 'Scholar',
      content: 'A curious researcher of ancient magic',
      createdAtMs: 0,
      updatedAtMs: 0,
    ),
  ];

  final testPresets = [
    const PromptPresetSummaryView(
      id: 'preset-1',
      name: 'Standard Preset',
      isDefault: true,
      updatedAtMs: 0,
    ),
    const PromptPresetSummaryView(
      id: 'preset-2',
      name: 'Creative Preset',
      isDefault: false,
      updatedAtMs: 0,
    ),
  ];

  final testProfiles = [
    const ProviderProfileView(
      id: 'prof-1',
      displayName: 'Claude Sonnet',
      kind: ProviderKindView.openAiCompatible,
      baseUrl: 'https://api.anthropic.com',
      model: 'claude-3-7-sonnet',
      allowInsecureHttp: false,
      useResponsesApi: false,
      isActive: true,
      position: 0,
      createdAtMs: 0,
      updatedAtMs: 0,
    ),
    const ProviderProfileView(
      id: 'prof-2',
      displayName: 'GPT-5 Mini',
      kind: ProviderKindView.openAiCompatible,
      baseUrl: 'https://api.openai.com',
      model: 'gpt-5-mini',
      allowInsecureHttp: false,
      useResponsesApi: false,
      isActive: false,
      position: 1,
      createdAtMs: 0,
      updatedAtMs: 0,
    ),
  ];

  Widget buildChat(FakeQuickSwitchCore core) {
    return MaterialApp(
      theme: KeveraTheme.light(),
      home: ChatPage(core: core, credentialStore: ProviderCredentialStore()),
    );
  }

  testWidgets('Model quick switch sheet opens and activates another profile', (
    tester,
  ) async {
    final core = FakeQuickSwitchCore(
      conversation: testConv,
      characters: testChars,
      personas: testPersonas,
      presets: testPresets,
      profiles: testProfiles,
    );

    await tester.pumpWidget(buildChat(core));
    await tester.pumpAndSettle();

    // Verify model label is rendered in subtitle
    expect(find.text('claude-3-7-sonnet'), findsOneWidget);

    // Tap model indicator
    await tester.tap(find.text('claude-3-7-sonnet'));
    await tester.pumpAndSettle();

    // Verify ModelQuickSwitchSheet is visible
    expect(find.byType(ModelQuickSwitchSheet), findsOneWidget);
    expect(find.text('Current Model'), findsOneWidget);
    expect(
      find.text('Used for upcoming generations across all chats.'),
      findsOneWidget,
    );
    expect(find.text('Manage Providers'), findsOneWidget);
    expect(find.text('Claude Sonnet'), findsOneWidget);
    expect(find.text('GPT-5 Mini'), findsOneWidget);
    expect(find.text('Mock Provider'), findsNothing);
    expect(
      tester
          .widget<KeListRow>(find.widgetWithText(KeListRow, 'Claude Sonnet'))
          .selected,
      isTrue,
    );
    expect(
      tester
          .widget<KeListRow>(find.widgetWithText(KeListRow, 'GPT-5 Mini'))
          .selected,
      isFalse,
    );
    expect(
      find.descendant(
        of: find.byType(ModelQuickSwitchSheet),
        matching: find.byIcon(Icons.check),
      ),
      findsOneWidget,
    );

    // Tap GPT-5 Mini
    await tester.tap(find.text('GPT-5 Mini'));
    await tester.pumpAndSettle();

    expect(core.lastActivatedProfileId, 'prof-2');
  });

  testWidgets('Provider manager changes refresh the chat model label', (
    tester,
  ) async {
    final core = FakeQuickSwitchCore(
      conversation: testConv,
      characters: testChars,
      personas: testPersonas,
      presets: testPresets,
      profiles: testProfiles,
    );

    await tester.pumpWidget(buildChat(core));
    await tester.pumpAndSettle();
    await tester.tap(find.text('claude-3-7-sonnet'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Manage Providers'));
    await tester.pumpAndSettle();
    expect(find.text('Mock Provider'), findsNothing);
    expect(find.text('Local Testing'), findsNothing);

    await tester.tap(find.text('GPT-5 Mini'));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Model actions'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Set as Default Model'));
    await tester.pumpAndSettle();
    await tester.pageBack();
    await tester.pumpAndSettle();
    await tester.pageBack();
    await tester.pumpAndSettle();

    expect(find.text('gpt-5-mini'), findsOneWidget);
  });

  testWidgets('Prompt context quick switch sheet updates character context', (
    tester,
  ) async {
    final core = FakeQuickSwitchCore(
      conversation: testConv,
      characters: testChars,
      personas: testPersonas,
      presets: testPresets,
      profiles: testProfiles,
    );

    await tester.pumpWidget(buildChat(core));
    await tester.pumpAndSettle();

    // Verify character name in subtitle
    expect(find.text('Aria the Bard'), findsOneWidget);

    // Tap character name
    await tester.tap(find.text('Aria the Bard'));
    await tester.pumpAndSettle();

    // Verify PromptContextQuickSwitchSheet is visible
    expect(find.byType(PromptContextQuickSwitchSheet), findsOneWidget);
    expect(find.text('Chat Prompt Context'), findsOneWidget);
    expect(find.text('Kaelen the Knight'), findsOneWidget);
    expect(
      tester
          .widget<KeListRow>(find.widgetWithText(KeListRow, 'Aria the Bard'))
          .selected,
      isTrue,
    );
    expect(
      find.descendant(
        of: find.byType(PromptContextQuickSwitchSheet),
        matching: find.byIcon(Icons.check),
      ),
      findsOneWidget,
    );

    // Tap Kaelen the Knight
    await tester.tap(find.text('Kaelen the Knight'));
    await tester.pumpAndSettle();

    expect(core.updatedCharacterId, 'char-2');
    expect(find.text('Kaelen the Knight'), findsOneWidget);
  });

  testWidgets(
    'Default assistant chip displays when no character and can bind a character',
    (tester) async {
      final unattachedConv = const ConversationView(
        id: 'conv-2',
        title: 'General Chat',
        characterId: null,
        personaId: null,
        isPinned: false,
        isArchived: false,
        createdAtMs: 0,
        updatedAtMs: 0,
        lastActivityAtMs: 0,
        promptPresetId: 'preset-1',
      );

      final core = FakeQuickSwitchCore(
        conversation: unattachedConv,
        characters: testChars,
        personas: testPersonas,
        presets: testPresets,
        profiles: testProfiles,
      );

      await tester.pumpWidget(buildChat(core));
      await tester.pumpAndSettle();

      expect(find.text('Default Assistant'), findsOneWidget);

      await tester.tap(find.text('Default Assistant'));
      await tester.pumpAndSettle();

      expect(find.byType(PromptContextQuickSwitchSheet), findsOneWidget);

      await tester.tap(find.text('Aria the Bard'));
      await tester.pumpAndSettle();

      expect(core.updatedCharacterId, 'char-1');
      expect(find.text('Aria the Bard'), findsOneWidget);
    },
  );
}
