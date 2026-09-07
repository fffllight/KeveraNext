import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';

class FakeExportKeveraCore implements KeveraCore {
  FakeExportKeveraCore({
    required this.conversations,
    this.messages = const [],
    this.busyOnExport = false,
  });

  final List<ConversationView> conversations;
  final List<MessageView> messages;
  final bool busyOnExport;

  String? lastExportConversationId;
  ExportFormatView? lastExportFormat;
  String? lastCleanedUpPath;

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
  Future<ProviderSummaryView> providerSummary() async =>
      const ProviderSummaryView(
        kind: ProviderKindView.unconfigured,
        model: 'mock-model',
      );

  @override
  Future<List<McpServerView>> listMcpServers() async => const [];

  @override
  Future<PreparedExportView> prepareConversationExport({
    required String conversationId,
    required ExportFormatView format,
  }) async {
    lastExportConversationId = conversationId;
    lastExportFormat = format;

    if (busyOnExport) {
      throw const CoreError(
        kind: CoreErrorKind.conversationBusy,
        userMessage: 'Conversation is busy generating.',
        debugContext: 'busy',
      );
    }

    return PreparedExportView(
      localPath:
          '/tmp/exports/fake_export.${format == ExportFormatView.markdown ? "md" : "json"}',
      suggestedFilename:
          'Test Chat.${format == ExportFormatView.markdown ? "md" : "json"}',
      mimeType: format == ExportFormatView.markdown
          ? 'text/markdown'
          : 'application/json',
    );
  }

  @override
  Future<void> cleanupPreparedFile({required String localPath}) async {
    lastCleanedUpPath = localPath;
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

  testWidgets(
    'ChatPage displays More Options menu with Export and opens format dialog',
    (tester) async {
      final core = FakeExportKeveraCore(
        conversations: [
          const ConversationView(
            id: 'conv-1',
            title: 'My Story',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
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

      // Verify conversation options menu button is present
      final optionsButton = find.byTooltip('Conversation options');
      expect(optionsButton, findsOneWidget);

      await tester.tap(optionsButton);
      await tester.pumpAndSettle();

      // Expect Export menu item
      final exportItem = find.text('Export Conversation');
      expect(exportItem, findsOneWidget);

      await tester.tap(exportItem);
      await tester.pumpAndSettle();

      // Expect Export format selection dialog
      expect(find.text('Export conversation'), findsOneWidget);
      expect(find.text('Markdown (.md)'), findsOneWidget);
      expect(find.text('JSON (.json)'), findsOneWidget);
    },
  );

  testWidgets(
    'Exporting as Markdown calls platform bridge, cleans up, and shows snackbar',
    (tester) async {
      final core = FakeExportKeveraCore(
        conversations: [
          const ConversationView(
            id: 'conv-1',
            title: 'My Story',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
          ),
        ],
      );

      MethodCall? saveCall;
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
            const MethodChannel('kevera/platform/document'),
            (MethodCall methodCall) async {
              if (methodCall.method == 'saveDocument') {
                saveCall = methodCall;
                return true;
              }
              return null;
            },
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

      await tester.tap(find.byTooltip('Conversation options'));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Export Conversation'));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Markdown (.md)'));
      await tester.pumpAndSettle();

      expect(core.lastExportConversationId, 'conv-1');
      expect(core.lastExportFormat, ExportFormatView.markdown);
      expect(saveCall?.arguments, {
        'sourcePath': '/tmp/exports/fake_export.md',
        'suggestedName': 'Test Chat.md',
        'mimeType': 'text/markdown',
      });
      expect(core.lastCleanedUpPath, contains('/tmp/exports/fake_export.md'));
      expect(find.text('Conversation exported'), findsOneWidget);
    },
  );

  testWidgets(
    'Exporting as JSON calls platform bridge and handles user cancellation silently',
    (tester) async {
      final core = FakeExportKeveraCore(
        conversations: [
          const ConversationView(
            id: 'conv-1',
            title: 'My Story',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
          ),
        ],
      );

      MethodCall? saveCall;
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
            const MethodChannel('kevera/platform/document'),
            (MethodCall methodCall) async {
              if (methodCall.method == 'saveDocument') {
                saveCall = methodCall;
                // User cancelled document picker
                return false;
              }
              return null;
            },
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

      await tester.tap(find.byTooltip('Conversation options'));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Export Conversation'));
      await tester.pumpAndSettle();

      await tester.tap(find.text('JSON (.json)'));
      await tester.pumpAndSettle();

      expect(core.lastExportFormat, ExportFormatView.json);
      expect(saveCall?.arguments, {
        'sourcePath': '/tmp/exports/fake_export.json',
        'suggestedName': 'Test Chat.json',
        'mimeType': 'application/json',
      });
      expect(core.lastCleanedUpPath, contains('/tmp/exports/fake_export.json'));
      // No success snackbar when cancelled
      expect(find.byType(SnackBar), findsNothing);
    },
  );

  testWidgets('Exporting during active generation shows busy message', (
    tester,
  ) async {
    final core = FakeExportKeveraCore(
      conversations: [
        const ConversationView(
          id: 'conv-1',
          title: 'My Story',
          isPinned: false,
          isArchived: false,
          createdAtMs: 0,
          updatedAtMs: 0,
          lastActivityAtMs: 0,
          promptPresetId: 'preset-1',
        ),
      ],
      busyOnExport: true,
    );

    await tester.pumpWidget(
      MaterialApp(
        home: ChatPage(core: core, credentialStore: ProviderCredentialStore()),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byTooltip('Conversation options'));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Export Conversation'));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Markdown (.md)'));
    await tester.pumpAndSettle();

    expect(
      find.text('A generation is running. Stop it before exporting.'),
      findsOneWidget,
    );
  });
}
