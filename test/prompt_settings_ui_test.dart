import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/prompt_settings_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';

class MockKeveraCore implements KeveraCore {
  MockKeveraCore({this.conversations = const [], this.presets = const []});

  final List<ConversationView> conversations;
  final List<PromptPresetSummaryView> presets;

  @override
  Future<List<ConversationView>> listConversations() async => conversations;

  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async => presets;

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  testWidgets(
    'PromptSettingsPage shows error when conversation does not exist without fallback',
    (tester) async {
      final core = MockKeveraCore(
        conversations: [
          const ConversationView(
            id: 'other-conv',
            title: 'Other Conversation',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'other-preset',
          ),
        ],
        presets: [
          const PromptPresetSummaryView(
            id: 'default-preset',
            name: 'Default',
            isDefault: true,
            updatedAtMs: 0,
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          home: PromptSettingsPage(
            core: core,
            conversationId: 'missing-conv',
            currentUserInput: '',
          ),
        ),
      );

      await tester.pumpAndSettle();

      expect(find.text('Conversation no longer exists.'), findsOneWidget);
      expect(find.text('Prompt Settings'), findsOneWidget);
      // Ensure it did NOT fall back to other-preset or default-preset editor
      expect(find.text('System Prompt'), findsNothing);
    },
  );
}
