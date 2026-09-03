import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/conversations/conversation_list_page.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';

/// Records import-copy deletions without touching the real file system;
/// [openDocument] is answered from [onOpenDocument] instead of the channel.
class FakeImportCleanupBridge extends DocumentPlatformBridge {
  FakeImportCleanupBridge({required this.onOpenDocument}) : super();

  final String? Function() onOpenDocument;
  final List<String> deletedPaths = [];

  @override
  Future<String?> openDocument({List<String>? mimeTypes}) async =>
      onOpenDocument();

  @override
  Future<void> deleteImportedDocument(String path) async {
    deletedPaths.add(path);
  }
}

class FakeBackupRestoreKeveraCore implements KeveraCore {
  FakeBackupRestoreKeveraCore({required this.summaries, this.busy = false});

  List<ConversationSummaryView> summaries;
  final bool busy;

  bool prepareFullBackupCalled = false;
  String? lastRestoredBackupPath;
  String? lastCleanedUpPath;

  @override
  Future<List<ConversationSummaryView>> listConversationSummaries({
    required bool archived,
  }) async => summaries;

  @override
  Future<PreparedBackupView> prepareFullBackup() async {
    prepareFullBackupCalled = true;
    if (busy) {
      throw const CoreError(
        kind: CoreErrorKind.conversationBusy,
        userMessage: 'A generation is currently running.',
        debugContext: 'busy',
      );
    }
    return const PreparedBackupView(
      localPath: '/tmp/backups/fake_backup.kevera-backup',
      suggestedFilename: 'Kevera-12345.kevera-backup',
      mimeType: 'application/octet-stream',
    );
  }

  @override
  Future<void> applyRestore({required String backupPath}) async {
    lastRestoredBackupPath = backupPath;
    if (busy) {
      throw const CoreError(
        kind: CoreErrorKind.conversationBusy,
        userMessage: 'A generation is currently running.',
        debugContext: 'busy',
      );
    }
    // Simulate restored new conversation
    summaries = [
      const ConversationSummaryView(
        id: 'restored-conv-1',
        title: 'Restored Tale',
        isPinned: false,
        isArchived: false,
        createdAtMs: 100,
        lastActivityAtMs: 100,
        promptPresetId: 'preset-1',
        promptPresetName: 'Default',
        lastMessagePreview: 'Restored message',
      ),
    ];
  }

  @override
  Future<void> cleanupPreparedFile({required String localPath}) async {
    lastCleanedUpPath = localPath;
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  testWidgets(
    'ConversationListPage displays More Options with Backup and Restore options',
    (tester) async {
      final core = FakeBackupRestoreKeveraCore(
        summaries: [
          const ConversationSummaryView(
            id: 'c-1',
            title: 'Story 1',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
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

      final moreButton = find.byTooltip('Backup and restore');
      expect(moreButton, findsOneWidget);

      await tester.tap(moreButton);
      await tester.pumpAndSettle();

      expect(find.text('Backup'), findsOneWidget);
      expect(find.text('Restore'), findsOneWidget);
    },
  );

  testWidgets(
    'Backup flow prompts user, saves via platform bridge, cleans up, and shows snackbar',
    (tester) async {
      final core = FakeBackupRestoreKeveraCore(
        summaries: [
          const ConversationSummaryView(
            id: 'c-1',
            title: 'Story 1',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
            promptPresetName: 'Default',
          ),
        ],
      );

      var saveDocumentCalled = false;
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
            const MethodChannel('kevera/platform/document'),
            (MethodCall methodCall) async {
              if (methodCall.method == 'saveDocument') {
                saveDocumentCalled = true;
                expect(
                  methodCall.arguments['suggestedName'],
                  'Kevera-12345.kevera-backup',
                );
                expect(
                  methodCall.arguments['mimeType'],
                  'application/octet-stream',
                );
                return true;
              }
              return null;
            },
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

      await tester.tap(find.byTooltip('Backup and restore'));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Backup'));
      await tester.pumpAndSettle();

      // Expect Backup Kevera explanation dialog
      expect(find.text('Backup Kevera'), findsOneWidget);
      expect(
        find.textContaining(
          'API keys and secure credentials are not included.',
        ),
        findsOneWidget,
      );

      // Confirm backup
      final backupButtons = find.widgetWithText(FilledButton, 'Backup');
      await tester.tap(backupButtons);
      await tester.pumpAndSettle();

      expect(core.prepareFullBackupCalled, isTrue);
      expect(saveDocumentCalled, isTrue);
      expect(
        core.lastCleanedUpPath,
        contains('/tmp/backups/fake_backup.kevera-backup'),
      );
      expect(find.text('Backup saved'), findsOneWidget);
    },
  );

  testWidgets(
    'Restore flow warns user, opens via platform bridge, applies restore, reloads, and cleans up',
    (tester) async {
      final core = FakeBackupRestoreKeveraCore(
        summaries: [
          const ConversationSummaryView(
            id: 'c-1',
            title: 'Old Story',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
            promptPresetName: 'Default',
          ),
        ],
      );

      var openDocumentCalled = false;
      // A fake bridge records the import-copy deletion; the real file
      // removal (including the defensive path guard) is covered by the
      // document bridge unit test.
      final bridge = FakeImportCleanupBridge(
        onOpenDocument: () {
          openDocumentCalled = true;
          return '/cache/imports/import_123.kevera-backup';
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ConversationListPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
            documentBridge: bridge,
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Old Story'), findsOneWidget);

      await tester.tap(find.byTooltip('Backup and restore'));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Restore'));
      await tester.pumpAndSettle();

      // Expect Restore Backup warning dialog
      expect(find.text('Restore Backup'), findsOneWidget);
      expect(
        find.textContaining(
          'Restoring will replace all current local conversations',
        ),
        findsOneWidget,
      );

      // Confirm restore
      final restoreButton = find.widgetWithText(FilledButton, 'Restore');
      await tester.tap(restoreButton);
      await tester.pumpAndSettle();

      expect(openDocumentCalled, isTrue);
      expect(
        core.lastRestoredBackupPath,
        '/cache/imports/import_123.kevera-backup',
      );
      // The SAF import copy must be deleted after the restore instead of the
      // old no-op Rust cleanup call (which targeted the Kevera data directory
      // and never matched the cache import path, leaking the archive).
      expect(bridge.deletedPaths, ['/cache/imports/import_123.kevera-backup']);
      expect(
        find.text(
          'Backup restored. Reconfigure provider credentials if needed.',
        ),
        findsOneWidget,
      );
      // Reloaded state
      expect(find.text('Restored Tale'), findsOneWidget);
      expect(find.text('Old Story'), findsNothing);
    },
  );

  testWidgets('Backup and restore show busy snackbar when system is busy', (
    tester,
  ) async {
    final core = FakeBackupRestoreKeveraCore(
      summaries: [
        const ConversationSummaryView(
          id: 'c-1',
          title: 'Active Story',
          isPinned: false,
          isArchived: false,
          createdAtMs: 0,
          lastActivityAtMs: 0,
          promptPresetId: 'preset-1',
          promptPresetName: 'Default',
        ),
      ],
      busy: true,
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

    // Try Backup while busy
    await tester.tap(find.byTooltip('Backup and restore'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Backup'));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, 'Backup'));
    await tester.pumpAndSettle();

    expect(
      find.text('A generation is running. Stop it before backing up.'),
      findsOneWidget,
    );
  });
}
