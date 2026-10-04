import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/conversations/archived_conversations_page.dart';
import 'package:kevera_next/conversations/conversation_list_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'toast_test_support.dart';

class FakeManagementKeveraCore implements KeveraCore {
  FakeManagementKeveraCore({
    List<ConversationSummaryView>? activeSummaries,
    List<ConversationSummaryView>? archivedSummaries,
    this.inspectMutationImpactError,
  }) : activeSummaries = activeSummaries ?? [],
       archivedSummaries = archivedSummaries ?? [];

  List<ConversationSummaryView> activeSummaries;
  List<ConversationSummaryView> archivedSummaries;
  Object? inspectMutationImpactError;

  String? lastRenamedId;
  String? lastRenamedTitle;
  String? lastPinnedId;
  bool? lastPinnedState;
  String? lastArchivedId;
  bool? lastArchivedState;
  String? lastDeletedId;

  @override
  Future<List<ConversationSummaryView>> listConversationSummaries({
    required bool archived,
  }) async {
    return archived ? archivedSummaries : activeSummaries;
  }

  @override
  Future<void> renameConversation({
    required String conversationId,
    required String title,
  }) async {
    lastRenamedId = conversationId;
    lastRenamedTitle = title;
    activeSummaries = activeSummaries
        .map(
          (s) => s.id == conversationId
              ? ConversationSummaryView(
                  id: s.id,
                  title: title,
                  isPinned: s.isPinned,
                  isArchived: s.isArchived,
                  createdAtMs: s.createdAtMs,
                  lastActivityAtMs: s.lastActivityAtMs,
                  characterId: s.characterId,
                  characterName: s.characterName,
                  personaId: s.personaId,
                  personaName: s.personaName,
                  promptPresetId: s.promptPresetId,
                  promptPresetName: s.promptPresetName,
                  lastMessagePreview: s.lastMessagePreview,
                )
              : s,
        )
        .toList();
  }

  @override
  Future<void> setConversationPinned({
    required String conversationId,
    required bool pinned,
  }) async {
    lastPinnedId = conversationId;
    lastPinnedState = pinned;
    activeSummaries = activeSummaries
        .map(
          (s) => s.id == conversationId
              ? ConversationSummaryView(
                  id: s.id,
                  title: s.title,
                  isPinned: pinned,
                  isArchived: s.isArchived,
                  createdAtMs: s.createdAtMs,
                  lastActivityAtMs: s.lastActivityAtMs,
                  characterId: s.characterId,
                  characterName: s.characterName,
                  personaId: s.personaId,
                  personaName: s.personaName,
                  promptPresetId: s.promptPresetId,
                  promptPresetName: s.promptPresetName,
                  lastMessagePreview: s.lastMessagePreview,
                )
              : s,
        )
        .toList();
    archivedSummaries = archivedSummaries
        .map(
          (s) => s.id == conversationId
              ? ConversationSummaryView(
                  id: s.id,
                  title: s.title,
                  isPinned: pinned,
                  isArchived: s.isArchived,
                  createdAtMs: s.createdAtMs,
                  lastActivityAtMs: s.lastActivityAtMs,
                  characterId: s.characterId,
                  characterName: s.characterName,
                  personaId: s.personaId,
                  personaName: s.personaName,
                  promptPresetId: s.promptPresetId,
                  promptPresetName: s.promptPresetName,
                  lastMessagePreview: s.lastMessagePreview,
                )
              : s,
        )
        .toList();
  }

  @override
  Future<void> setConversationArchived({
    required String conversationId,
    required bool archived,
  }) async {
    lastArchivedId = conversationId;
    lastArchivedState = archived;
    if (archived) {
      final item = activeSummaries.firstWhere((s) => s.id == conversationId);
      activeSummaries.removeWhere((s) => s.id == conversationId);
      archivedSummaries.add(
        ConversationSummaryView(
          id: item.id,
          title: item.title,
          isPinned: false,
          isArchived: true,
          createdAtMs: item.createdAtMs,
          lastActivityAtMs: item.lastActivityAtMs,
          characterId: item.characterId,
          characterName: item.characterName,
          personaId: item.personaId,
          personaName: item.personaName,
          promptPresetId: item.promptPresetId,
          promptPresetName: item.promptPresetName,
          lastMessagePreview: item.lastMessagePreview,
        ),
      );
    } else {
      final item = archivedSummaries.firstWhere((s) => s.id == conversationId);
      archivedSummaries.removeWhere((s) => s.id == conversationId);
      activeSummaries.add(
        ConversationSummaryView(
          id: item.id,
          title: item.title,
          isPinned: false,
          isArchived: false,
          createdAtMs: item.createdAtMs,
          lastActivityAtMs: item.lastActivityAtMs,
          characterId: item.characterId,
          characterName: item.characterName,
          personaId: item.personaId,
          personaName: item.personaName,
          promptPresetId: item.promptPresetId,
          promptPresetName: item.promptPresetName,
          lastMessagePreview: item.lastMessagePreview,
        ),
      );
    }
  }

  @override
  Future<void> deleteConversation({required String conversationId}) async {
    lastDeletedId = conversationId;
    activeSummaries.removeWhere((s) => s.id == conversationId);
    archivedSummaries.removeWhere((s) => s.id == conversationId);
  }

  @override
  Future<MutationImpactView> inspectMutationImpact({
    required String conversationId,
    String? fromMessageId,
  }) async {
    if (inspectMutationImpactError != null) {
      throw inspectMutationImpactError!;
    }
    return const MutationImpactView(hasToolActivity: false);
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUpToastMock();
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  testWidgets(
    'ConversationListPage renders active conversations with titles, pins, character badges, and previews',
    (tester) async {
      final core = FakeManagementKeveraCore(
        activeSummaries: [
          const ConversationSummaryView(
            id: 'c-1',
            title: 'Pinned Chat',
            isPinned: true,
            isArchived: false,
            createdAtMs: 1000,
            lastActivityAtMs: 2000,
            characterName: 'Alice',
            promptPresetId: 'p-1',
            promptPresetName: 'Default',
            lastMessagePreview: 'Hello Alice',
          ),
          const ConversationSummaryView(
            id: 'c-2',
            title: 'Normal Chat',
            isPinned: false,
            isArchived: false,
            createdAtMs: 500,
            lastActivityAtMs: 1000,
            promptPresetId: 'p-1',
            promptPresetName: 'Default',
            lastMessagePreview: 'No character here',
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ConversationListPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Chats'), findsOneWidget);
      expect(find.text('Pinned Chat'), findsOneWidget);
      expect(find.text('Normal Chat'), findsOneWidget);
      expect(find.text('Alice'), findsOneWidget);
      expect(find.text('Hello Alice'), findsOneWidget);
      expect(find.text('No character here'), findsOneWidget);
      expect(find.byIcon(Icons.push_pin), findsOneWidget);
    },
  );

  testWidgets(
    'ConversationListPage empty state renders "No conversations yet." and CTA',
    (tester) async {
      final core = FakeManagementKeveraCore(activeSummaries: []);

      await tester.pumpWidget(
        MaterialApp(
          home: ConversationListPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('No conversations yet.'), findsOneWidget);
      expect(find.widgetWithText(KeButton, 'New chat'), findsOneWidget);
    },
  );

  testWidgets('Pin and Unpin action calls core and updates list', (
    tester,
  ) async {
    final core = FakeManagementKeveraCore(
      activeSummaries: [
        const ConversationSummaryView(
          id: 'c-1',
          title: 'My Chat',
          isPinned: false,
          isArchived: false,
          createdAtMs: 1000,
          lastActivityAtMs: 2000,
          promptPresetId: 'p-1',
          promptPresetName: 'Default',
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        home: ConversationListPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    // Verify no permanent more_vert on conversation row
    expect(find.byIcon(Icons.more_vert), findsNothing);

    // Open action menu via long-press on conversation row
    await tester.longPress(find.text('My Chat'));
    await tester.pumpAndSettle();

    // Tap 'Pin'
    expect(find.text('Pin'), findsOneWidget);
    await tester.tap(find.text('Pin'));
    await tester.pumpAndSettle();

    expect(core.lastPinnedId, 'c-1');
    expect(core.lastPinnedState, isTrue);
    expect(find.byIcon(Icons.push_pin), findsOneWidget);
  });

  testWidgets('Rename dialog validates input and saves title', (tester) async {
    final core = FakeManagementKeveraCore(
      activeSummaries: [
        const ConversationSummaryView(
          id: 'c-1',
          title: 'Original Title',
          isPinned: false,
          isArchived: false,
          createdAtMs: 1000,
          lastActivityAtMs: 2000,
          promptPresetId: 'p-1',
          promptPresetName: 'Default',
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        home: ConversationListPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.longPress(find.text('Original Title'));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Rename'));
    await tester.pumpAndSettle();

    expect(find.text('Rename conversation'), findsOneWidget);

    await tester.enterText(find.byType(TextField), 'Renamed Title');
    await tester.pumpAndSettle();

    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();

    expect(core.lastRenamedId, 'c-1');
    expect(core.lastRenamedTitle, 'Renamed Title');
    expect(find.text('Renamed Title'), findsOneWidget);
  });

  testWidgets('Archive action removes conversation from main list', (
    tester,
  ) async {
    final core = FakeManagementKeveraCore(
      activeSummaries: [
        const ConversationSummaryView(
          id: 'c-1',
          title: 'To Archive',
          isPinned: false,
          isArchived: false,
          createdAtMs: 1000,
          lastActivityAtMs: 2000,
          promptPresetId: 'p-1',
          promptPresetName: 'Default',
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        home: ConversationListPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('1 conversation'), findsOneWidget);
    await tester.longPress(find.text('To Archive'));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Archive'));
    await tester.pumpAndSettle();

    expect(find.text('0 conversations'), findsOneWidget);
    expect(core.lastArchivedId, 'c-1');
    expect(core.lastArchivedState, isTrue);
    expect(find.text('To Archive'), findsNothing);
    expect(find.text('No conversations yet.'), findsOneWidget);
  });

  testWidgets(
    'ArchivedConversationsPage shows archived conversations and supports Unarchive',
    (tester) async {
      final core = FakeManagementKeveraCore(
        archivedSummaries: [
          const ConversationSummaryView(
            id: 'c-archived',
            title: 'Archived Chat',
            isPinned: false,
            isArchived: true,
            createdAtMs: 1000,
            lastActivityAtMs: 2000,
            promptPresetId: 'p-1',
            promptPresetName: 'Default',
            lastMessagePreview: 'Saved message',
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ArchivedConversationsPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Archived'), findsOneWidget);
      expect(find.text('Archived Chat'), findsOneWidget);
      expect(find.text('Saved message'), findsOneWidget);

      await tester.longPress(find.text('Archived Chat'));
      await tester.pumpAndSettle();

      expect(find.text('Unarchive'), findsOneWidget);
      await tester.tap(find.text('Unarchive'));
      await tester.pumpAndSettle();

      expect(core.lastArchivedId, 'c-archived');
      expect(core.lastArchivedState, isFalse);
      expect(find.text('No archived conversations.'), findsOneWidget);
    },
  );

  testWidgets('Archived conversations support Pin and Unpin', (tester) async {
    final core = FakeManagementKeveraCore(
      archivedSummaries: [
        const ConversationSummaryView(
          id: 'c-archived',
          title: 'Archived Chat',
          isPinned: false,
          isArchived: true,
          createdAtMs: 1000,
          lastActivityAtMs: 2000,
          promptPresetId: 'p-1',
          promptPresetName: 'Default',
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        home: ArchivedConversationsPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.longPress(find.text('Archived Chat'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Pin'));
    await tester.pumpAndSettle();

    expect(core.lastPinnedId, 'c-archived');
    expect(core.lastPinnedState, isTrue);
    expect(find.byIcon(Icons.push_pin), findsOneWidget);
  });

  testWidgets('Delete dialog confirms conversation title and invokes delete', (
    tester,
  ) async {
    final core = FakeManagementKeveraCore(
      activeSummaries: [
        const ConversationSummaryView(
          id: 'c-delete',
          title: 'Doomed Conversation',
          isPinned: false,
          isArchived: false,
          createdAtMs: 1000,
          lastActivityAtMs: 2000,
          promptPresetId: 'p-1',
          promptPresetName: 'Default',
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        home: ConversationListPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.longPress(find.text('Doomed Conversation'));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Delete'));
    await tester.pumpAndSettle();

    expect(find.text('Delete conversation?'), findsOneWidget);
    expect(
      find.textContaining(
        'Are you sure you want to delete “Doomed Conversation”?',
      ),
      findsOneWidget,
    );

    // Confirm delete
    await tester.tap(find.widgetWithText(KeButton, 'Delete'));
    await tester.pumpAndSettle();

    expect(core.lastDeletedId, 'c-delete');
    expect(find.text('Doomed Conversation'), findsNothing);
  });

  testWidgets(
    'Delete conversation aborts when inspectMutationImpact throws and shows toast error',
    (tester) async {
      final core = FakeManagementKeveraCore(
        activeSummaries: [
          const ConversationSummaryView(
            id: 'c-delete',
            title: 'Doomed Conversation',
            isPinned: false,
            isArchived: false,
            createdAtMs: 1000,
            lastActivityAtMs: 2000,
            promptPresetId: 'p-1',
            promptPresetName: 'Default',
          ),
        ],
        inspectMutationImpactError: const CoreError(
          kind: CoreErrorKind.storage,
          code: 'storage_operation_failed',
          debugContext: 'storage failure',
        ),
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ConversationListPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.longPress(find.text('Doomed Conversation'));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Delete'));
      await tester.pumpAndSettle();

      // Dialog must NOT be shown
      expect(find.text('Delete conversation?'), findsNothing);
      // Error toast must be shown
      expectToast('Could not verify external tool activity.');
      expect(core.lastDeletedId, isNull);
      expect(find.text('Doomed Conversation'), findsOneWidget);
    },
  );
}
