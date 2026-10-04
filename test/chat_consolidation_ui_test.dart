import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_composer.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/rp/conversation_profile_dialog.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/generation.dart';
import 'package:kevera_next/src/rust/api/mcp.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

import 'helpers/message_bubble_for_testing.dart';

class FakeConsolidationCore implements KeveraCore {
  FakeConsolidationCore({
    required this.conversations,
    this.messages = const [],
    this.characters = const [],
  });

  final List<ConversationView> conversations;
  final List<MessageView> messages;
  final List<CharacterView> characters;

  @override
  Future<String> createGenerationSubscription() async => 'test-watch';
  @override
  Future<void> unwatchGenerations({required String subscriptionId}) async {}
  @override
  Stream<GenerationWatchUpdate> watchGenerations({
    required String subscriptionId,
  }) => const Stream.empty();

  @override
  Future<List<ConversationView>> listConversations() async => conversations;

  @override
  Future<List<MessageView>> loadMessages({
    required String conversationId,
  }) async => messages;

  @override
  Future<CharacterView?> getCharacter({required String id}) async {
    for (final char in characters) {
      if (char.id == id) return char;
    }
    return null;
  }

  @override
  Future<List<CharacterView>> listCharacters() async => characters;

  @override
  Future<List<PersonaView>> listPersonas() async => const [];

  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async => const [
    PromptPresetSummaryView(
      id: 'preset-1',
      name: 'Default',
      isDefault: true,
      updatedAtMs: 0,
    ),
  ];

  @override
  Future<List<McpServerView>> listMcpServers() async => const [];

  @override
  Future<PromptInspectionView> previewPrompt({
    required String conversationId,
    String? currentUserInput,
  }) async => PromptInspectionView(
    entries: [
      PromptInspectionEntryView(
        role: PromptMessageRoleView.system,
        source: 'character',
        sourceName: 'Aria the Bard',
        content: 'You are Aria, a friendly assistant.',
        estimatedTokens: BigInt.from(9),
      ),
    ],
  );

  @override
  Future<List<SwipeGroupView>> listSwipeGroups({
    required String conversationId,
  }) async => [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class DelayedCharacterCore extends FakeConsolidationCore {
  DelayedCharacterCore() : super(conversations: [profile(null)]);
  final requests = <Completer<CharacterView?>>[];
  static ConversationView profile(String? characterId) => ConversationView(
    id: 'c',
    promptPresetId: 'preset-1',
    title: 'Chat',
    characterId: characterId,
    isPinned: false,
    isArchived: false,
    createdAtMs: 0,
    updatedAtMs: 0,
    lastActivityAtMs: 0,
  );
  @override
  Future<CharacterView?> getCharacter({required String id}) {
    final request = Completer<CharacterView?>();
    requests.add(request);
    return request.future;
  }
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  testWidgets(
    'character replies cannot overwrite a newer profile or disposed page',
    (tester) async {
      final core = DelayedCharacterCore();
      await tester.pumpWidget(
        MaterialApp(
          home: ChatPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Conversation options'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Conversation Settings'));
      await tester.pumpAndSettle();
      final update = tester
          .widget<ConversationProfileDialog>(
            find.byType(ConversationProfileDialog),
          )
          .onProfileUpdated;
      Navigator.of(tester.element(find.byType(ConversationProfileDialog)))
          .pop();
      await tester.pumpAndSettle();
      CharacterView character(String id) => CharacterView(
        id: id,
        name: 'Name $id',
        definition: '',
        alternateGreetings: const [],
        createdAtMs: 0,
        updatedAtMs: 0,
      );
      update(DelayedCharacterCore.profile('A'));
      update(DelayedCharacterCore.profile('B'));
      core.requests[1].complete(character('B'));
      await tester.pumpAndSettle();
      core.requests[0].complete(character('A'));
      await tester.pumpAndSettle();
      expect(find.text('Name B'), findsOneWidget);
      expect(find.text('Name A'), findsNothing);
      update(DelayedCharacterCore.profile('A'));
      update(DelayedCharacterCore.profile(null));
      core.requests[2].complete(character('A'));
      await tester.pumpAndSettle();
      expect(find.text('Name A'), findsNothing);
      expect(find.text('Name B'), findsNothing);
      update(DelayedCharacterCore.profile('A'));
      await tester.pumpWidget(const SizedBox());
      core.requests[3].complete(character('A'));
      await tester.pumpAndSettle();
      update(DelayedCharacterCore.profile('B'));
      expect(tester.takeException(), isNull);
    },
  );

  group('Phase 13 Chat UI Consolidation', () {
    testWidgets(
      'ChatPage floating header renders title, character subtitle, and consolidated overflow menu',
      (tester) async {
        final core = FakeConsolidationCore(
          conversations: [
            const ConversationView(
              id: 'conv-1',
              title: 'Story Planning',
              characterId: 'char-1',
              isPinned: false,
              isArchived: false,
              createdAtMs: 0,
              updatedAtMs: 0,
              lastActivityAtMs: 0,
              promptPresetId: 'preset-1',
            ),
          ],
          characters: [
            const CharacterView(
              id: 'char-1',
              name: 'Aria the Bard',
              definition: 'A friendly bard',
              alternateGreetings: [],
              createdAtMs: 0,
              updatedAtMs: 0,
            ),
          ],
        );

        await tester.pumpWidget(
          MaterialApp(
            home: ChatPage(
              core: core,
              credentialStore: ProviderCredentialStore(),
            ),
          ),
        );
        await tester.pumpAndSettle();

        // 1. Verify title and character subtitle
        expect(find.text('Story Planning'), findsOneWidget);
        expect(find.text('Aria the Bard'), findsOneWidget);

        // 2. Verify top-right button opens conversation options overflow menu
        final conversationOptions = find.byTooltip('Conversation options');
        expect(conversationOptions, findsOneWidget);
        await tester.tap(conversationOptions);
        await tester.pumpAndSettle();

        expect(find.text('Scene State'), findsOneWidget);
        expect(find.text('Prompt Preview'), findsOneWidget);
        expect(find.text('Conversation Settings'), findsOneWidget);
        expect(find.text('Export conversation'), findsOneWidget);
        expect(find.text('Provider settings'), findsNothing);
        expect(find.text('MCP tools'), findsNothing);

        // Tap Prompt Preview and verify navigation
        await tester.tap(find.text('Prompt Preview'));
        await tester.pumpAndSettle();

        expect(find.byType(PromptPreviewPage), findsOneWidget);

        // Pop back to chat page
        await tester.pageBack();
        await tester.pumpAndSettle();

        // 3. Verify plus button opens composer menu containing only composing actions
        final moreActions = find.byTooltip('More actions');
        expect(moreActions, findsOneWidget);

        await tester.tap(moreActions);
        await tester.pumpAndSettle();

        expect(find.text('Attach images'), findsOneWidget);
        expect(find.text('Draft my next message'), findsOneWidget);
        expect(find.text('Conversation profile'), findsNothing);
        expect(find.text('Prompt preview'), findsNothing);
        expect(find.text('Export'), findsNothing);
        expect(find.text('Provider settings'), findsNothing);
        expect(find.text('MCP tools'), findsNothing);
      },
    );

    testWidgets(
      'MessageBubble renders "Delete response" for last assistant message and "Delete from here" otherwise',
      (tester) async {
        final lastAssistantMsg = const MessageView(
          id: 'msg-a-last',
          conversationId: 'conv-1',
          role: MessageRoleView.assistant,
          status: MessageStatusView.complete,
          parts: [
            MessagePartView(
              kind: MessagePartKindView.text,
              text: 'Final answer',
            ),
          ],
          createdAtMs: 2,
        );

        final nonLastAssistantMsg = const MessageView(
          id: 'msg-a-mid',
          conversationId: 'conv-1',
          role: MessageRoleView.assistant,
          status: MessageStatusView.complete,
          parts: [
            MessagePartView(kind: MessagePartKindView.text, text: 'Mid answer'),
          ],
          createdAtMs: 1,
        );

        // Test last assistant message
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: MessageBubbleForTesting(
                message: lastAssistantMsg,
                isLastAssistantMessage: true,
                actionsEnabled: true,
                onDelete: () {},
                onRegenerate: () {},
              ),
            ),
          ),
        );

        final bubbleFinder = find.byType(AnimatedContainer);
        await tester.tapAt(
          tester.getTopLeft(bubbleFinder) + const Offset(8, 8),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.byTooltip('Message actions'));
        await tester.pumpAndSettle();

        expect(find.text('Regenerate'), findsOneWidget);
        expect(find.text('Delete response'), findsOneWidget);
        expect(find.text('Delete from here'), findsNothing);

        // Dismiss sheet
        await tester.tapAt(const Offset(10, 10));
        await tester.pumpAndSettle();

        // Test non-last assistant message
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: MessageBubbleForTesting(
                message: nonLastAssistantMsg,
                isLastAssistantMessage: false,
                actionsEnabled: true,
                onDelete: () {},
                onRegenerate: () {},
              ),
            ),
          ),
        );

        final nonLastBubbleFinder = find.byType(AnimatedContainer);
        await tester.tapAt(
          tester.getTopLeft(nonLastBubbleFinder) + const Offset(8, 8),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.byTooltip('Message actions'));
        await tester.pumpAndSettle();

        expect(find.text('Regenerate'), findsOneWidget);
        expect(find.text('Delete from here'), findsOneWidget);
        expect(find.text('Delete response'), findsNothing);
      },
    );

    testWidgets(
      'MessageBubble highlights temporarily when initialMessageId matches',
      (tester) async {
        final core = FakeConsolidationCore(
          conversations: [
            const ConversationView(
              id: 'conv-1',
              title: 'Test Conversation',
              isPinned: false,
              isArchived: false,
              createdAtMs: 0,
              updatedAtMs: 0,
              lastActivityAtMs: 0,
              promptPresetId: 'preset-1',
            ),
          ],
          messages: [
            const MessageView(
              id: 'msg-target',
              conversationId: 'conv-1',
              role: MessageRoleView.user,
              status: MessageStatusView.complete,
              parts: [
                MessagePartView(
                  kind: MessagePartKindView.text,
                  text: 'Target message',
                ),
              ],
              createdAtMs: 0,
            ),
          ],
        );

        await tester.pumpWidget(
          MaterialApp(
            home: ChatPage(
              core: core,
              credentialStore: ProviderCredentialStore(),
              initialMessageId: 'msg-target',
            ),
          ),
        );
        await tester.pump();

        // Target message bubble is highlighted initially
        final bubbleFinder = find.byType(MessageBubble);
        expect(bubbleFinder, findsOneWidget);
        final bubble = tester.widget<MessageBubble>(bubbleFinder);
        expect(bubble.isHighlighted, isTrue);

        // Advance 2 seconds -> highlight auto-clears
        await tester.pump(const Duration(seconds: 3));
        final bubbleAfter = tester.widget<MessageBubble>(bubbleFinder);
        expect(bubbleAfter.isHighlighted, isFalse);
      },
    );

    testWidgets(
      'ChatComposer plus button expands secondary menu and invokes actions',
      (tester) async {
        var pickImagesCalled = false;
        var impersonateCalled = false;

        final controller = TextEditingController();
        final focusNode = FocusNode();

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: Scaffold(
              body: Align(
                alignment: Alignment.bottomCenter,
                child: ChatComposer(
                  composer: controller,
                  composerFocus: focusNode,
                  isEditing: false,
                  isGenerating: false,
                  isLoading: false,
                  retainedAssets: const [],
                  pendingImagePaths: const [],
                  onPickImages: () => pickImagesCalled = true,
                  onCancelEdit: () {},
                  onSaveEditOnly: () {},
                  onSaveEditAndRegenerate: () {},
                  onSendMessage: () {},
                  onCancelGeneration: () {},
                  onImpersonate: () => impersonateCalled = true,
                  onRemoveRetainedAsset: (_) {},
                  onRemovePendingImage: (_) {},
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        // 1. Verify standalone image and impersonate buttons are NOT loose on composer
        expect(find.byIcon(Icons.add_photo_alternate_outlined), findsNothing);
        expect(find.byIcon(Icons.auto_fix_high_outlined), findsNothing);

        // 2. Tap plus button (More actions)
        await tester.tap(find.byTooltip('More actions'));
        await tester.pumpAndSettle();

        // 3. Verify composing menu items exist, administrative items are absent
        expect(find.text('Attach images'), findsOneWidget);
        expect(find.text('Draft my next message'), findsOneWidget);
        expect(find.text('Conversation profile'), findsNothing);
        expect(find.text('Prompt preview'), findsNothing);
        expect(find.text('Export'), findsNothing);
        expect(find.text('Provider settings'), findsNothing);
        expect(find.text('MCP tools'), findsNothing);

        // 4. Tap Attach images and verify callback
        await tester.tap(find.text('Attach images'));
        await tester.pumpAndSettle();
        expect(pickImagesCalled, isTrue);

        // 5. Reopen and tap Draft my next message
        await tester.tap(find.byTooltip('More actions'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Draft my next message'));
        await tester.pumpAndSettle();
        expect(impersonateCalled, isTrue);
      },
    );
  });
}
