import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_composer.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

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
  Future<ProviderSummaryView> providerSummary() async =>
      const ProviderSummaryView(
        kind: ProviderKindView.mock,
        model: 'mock-model',
      );

  @override
  Future<List<McpServerView>> listMcpServers() async => const [];

  @override
  Future<PromptInspectionView> previewPrompt({
    required String conversationId,
    String? currentUserInput,
  }) async => const PromptInspectionView(
    entries: [
      PromptInspectionEntryView(
        role: PromptMessageRoleView.system,
        source: 'character',
        sourceName: 'Aria the Bard',
        content: 'You are Aria, a friendly assistant.',
      ),
    ],
  );

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  group('Phase 13 Chat UI Consolidation', () {
    testWidgets(
      'ChatPage AppBar renders title, character subtitle, and consolidated overflow menu',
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

        // 2. Verify top-right button directly opens character settings
        final characterSettings = find.byTooltip('Character settings');
        expect(characterSettings, findsOneWidget);
        await tester.tap(characterSettings);
        await tester.pumpAndSettle();
        expect(find.text('Conversation Profile'), findsOneWidget);
        await tester.tap(find.text('Cancel'));
        await tester.pumpAndSettle();

        // 3. Verify plus button opens secondary menu with consolidated functions
        final moreActions = find.byTooltip('More actions');
        expect(moreActions, findsOneWidget);

        await tester.tap(moreActions);
        await tester.pumpAndSettle();

        expect(find.text('Attach images'), findsOneWidget);
        expect(find.text('Conversation profile'), findsOneWidget);
        expect(find.text('Prompt preview'), findsOneWidget);
        expect(find.text('Export'), findsOneWidget);
        expect(find.text('Provider settings'), findsOneWidget);
        expect(find.text('MCP tools'), findsOneWidget);

        // 4. Tap Prompt preview and verify navigation
        await tester.tap(find.text('Prompt preview'));
        await tester.pumpAndSettle();

        expect(find.byType(PromptPreviewPage), findsOneWidget);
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
        var profileCalled = false;
        var promptPreviewCalled = false;
        var exportCalled = false;
        var providerCalled = false;
        var mcpCalled = false;

        final controller = TextEditingController();
        final focusNode = FocusNode();

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: Scaffold(
              body: ChatComposer(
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
                onShowProfile: () => profileCalled = true,
                onShowPromptPreview: () => promptPreviewCalled = true,
                onExportConversation: () => exportCalled = true,
                onShowProviderSettings: () => providerCalled = true,
                onShowMcpSettings: () => mcpCalled = true,
                onRemoveRetainedAsset: (_) {},
                onRemovePendingImage: (_) {},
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

        // 3. Verify menu items exist
        expect(find.text('Attach images'), findsOneWidget);
        expect(find.text('Draft my next message'), findsOneWidget);
        expect(find.text('Conversation profile'), findsOneWidget);
        expect(find.text('Prompt preview'), findsOneWidget);
        expect(find.text('Export'), findsOneWidget);
        expect(find.text('Provider settings'), findsOneWidget);
        expect(find.text('MCP tools'), findsOneWidget);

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

        // 6. Test remaining secondary menu actions
        await tester.tap(find.byTooltip('More actions'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Conversation profile'));
        await tester.pumpAndSettle();
        expect(profileCalled, isTrue);

        await tester.tap(find.byTooltip('More actions'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Prompt preview'));
        await tester.pumpAndSettle();
        expect(promptPreviewCalled, isTrue);

        await tester.tap(find.byTooltip('More actions'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Export'));
        await tester.pumpAndSettle();
        expect(exportCalled, isTrue);

        await tester.tap(find.byTooltip('More actions'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Provider settings'));
        await tester.pumpAndSettle();
        expect(providerCalled, isTrue);

        await tester.tap(find.byTooltip('More actions'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('MCP tools'));
        await tester.pumpAndSettle();
        expect(mcpCalled, isTrue);
      },
    );
  });
}
