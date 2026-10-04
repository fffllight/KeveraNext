import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/conversations/conversation_list_page.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/settings_page.dart';
import 'package:kevera_next/src/rust/api/backup.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/mcp.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'toast_test_support.dart';

/// Records import-copy deletions without touching the real file system;
/// [openDocument] is answered from [onOpenDocument] instead of the channel.
class FakeImportCleanupBridge extends DocumentPlatformBridge {
  FakeImportCleanupBridge({required this.onOpenDocument}) : super();

  final String? Function() onOpenDocument;
  final List<String> deletedPaths = [];

  @override
  Future<String?> openDocument({
    List<String>? mimeTypes,
    int? maxBytes,
  }) async => onOpenDocument();

  @override
  Future<void> deleteImportedDocument(String path) async {
    deletedPaths.add(path);
  }
}

class FakeBackupRestoreKeveraCore implements KeveraCore {
  FakeBackupRestoreKeveraCore({required this.summaries, this.busy = false});

  List<ConversationSummaryView> summaries;
  final bool busy;
  bool committedFailure = false;

  Completer<void>? prepareDelay;
  String? backupApiKeys;
  String? restoredApiKeys;
  bool prepareFullBackupCalled = false;
  bool createConversationCalled = false;
  String? lastRestoredBackupPath;
  String? lastCleanedUpPath;

  @override
  Future<List<ConversationSummaryView>> listConversationSummaries({
    required bool archived,
  }) async => summaries;

  @override
  Future<ConversationView> createConversation({
    required String title,
    bool? autoTitle,
  }) async {
    createConversationCalled = true;
    return ConversationView(
      id: 'new-conv',
      title: title,
      createdAtMs: 100,
      updatedAtMs: 100,
      lastActivityAtMs: 100,
      isArchived: false,
      isPinned: false,
      promptPresetId: 'preset-1',
    );
  }

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => [];

  @override
  Future<List<McpServerView>> listMcpServers() async => [];

  @override
  Future<PreparedBackupView> prepareFullBackup({String? apiKeysJson}) async {
    prepareFullBackupCalled = true;
    backupApiKeys = apiKeysJson;
    await prepareDelay?.future;
    if (busy) {
      throw const CoreError(
        kind: CoreErrorKind.conversationBusy,
        code: 'A generation is currently running.',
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
  Future<RestoredBackupView> applyRestore({required String backupPath}) async {
    lastRestoredBackupPath = backupPath;
    if (busy) {
      throw const CoreError(
        kind: CoreErrorKind.conversationBusy,
        code: 'A generation is currently running.',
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
    return RestoredBackupView(
      apiKeysJson: restoredApiKeys,
      needsRestart: committedFailure,
    );
  }

  @override
  Future<void> cleanupPreparedFile({required String localPath}) async {
    lastCleanedUpPath = localPath;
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
    'ConversationListPage appBar only has search and new chat actions and no FAB',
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
          theme: KeveraTheme.light(),
          home: ConversationListPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Top right only has Search and New chat
      expect(find.byTooltip('Search'), findsOneWidget);
      expect(find.byTooltip('New chat'), findsOneWidget);
      expect(find.byTooltip('Archived chats'), findsNothing);
      expect(find.byTooltip('Backup and restore'), findsNothing);

      // Bottom right has no FAB
      expect(find.byType(FloatingActionButton), findsNothing);
    },
  );

  testWidgets(
    'Backup flow prompts user, saves via platform bridge, cleans up, and shows toast',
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

      final prepareDelay = Completer<void>();
      final saveDelay = Completer<bool>();
      core.prepareDelay = prepareDelay;
      await ProviderCredentialStore().writeApiKey(
        'p1',
        'example-key',
        target: 'endpoint-1',
      );
      MethodCall? saveCall;
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
            const MethodChannel('kevera/platform/document'),
            (MethodCall methodCall) async {
              if (methodCall.method == 'saveDocument') {
                saveCall = methodCall;
                return saveDelay.future;
              }
              return null;
            },
          );

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: SettingsPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.ensureVisible(find.text('Back Up Kevera'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Back Up Kevera'));
      await tester.pumpAndSettle();

      // Expect Back Up Kevera explanation dialog
      expect(find.text('Back Up Kevera'), findsNWidgets(2));
      expect(
        find.textContaining('This backup is not encrypted.'),
        findsOneWidget,
      );

      // Confirm backup
      final backupButtons = find.widgetWithText(KeButton, 'Back Up');
      await tester.tap(backupButtons);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      expect(find.byType(KeActivityIndicator), findsOneWidget);
      await tester.binding.handlePopRoute();
      await tester.pump();
      expect(find.byType(KeActivityIndicator), findsOneWidget);
      expect(saveCall, isNull);
      prepareDelay.complete();
      await tester.pump();
      expect(saveCall, isNotNull);
      expect(find.byType(KeActivityIndicator), findsOneWidget);
      saveDelay.complete(true);
      await tester.pumpAndSettle();
      expect(find.byType(KeActivityIndicator), findsNothing);
      expect(jsonDecode(core.backupApiKeys!), contains('profile.p1.api_key'));

      expect(core.prepareFullBackupCalled, isTrue);
      expect(saveCall?.arguments, {
        'sourcePath': '/tmp/backups/fake_backup.kevera-backup',
        'suggestedName': 'Kevera-12345.kevera-backup',
        'mimeType': 'application/octet-stream',
      });
      expect(
        core.lastCleanedUpPath,
        contains('/tmp/backups/fake_backup.kevera-backup'),
      );
      expectToast('Backup saved');
    },
  );

  for (final committedFailure in [false, true]) {
    testWidgets(
      'Restore flow warns user, opens via platform bridge, applies restore, reloads, and cleans up (maintenance failure: $committedFailure)',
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

        core.committedFailure = committedFailure;
        core.restoredApiKeys = jsonEncode({
          'profile.p1.api_key': jsonEncode({
            'api_key': 'restored-key',
            'target': 'endpoint-1',
          }),
        });
        var refreshed = false;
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
            theme: KeveraTheme.light(),
            home: SettingsPage(
              core: core,
              credentialStore: ProviderCredentialStore(),
              documentBridge: bridge,
              onRestored: () => refreshed = true,
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.ensureVisible(find.text('Restore Kevera'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Restore Kevera'));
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
        final restoreButton = find.widgetWithText(KeButton, 'Restore');
        await tester.tap(restoreButton);
        await tester.pumpAndSettle();

        expect(openDocumentCalled, isTrue);
        expect(refreshed, isTrue);
        expect(
          await ProviderCredentialStore().readApiKey(
            'p1',
            target: 'endpoint-1',
          ),
          'restored-key',
        );
        expect(
          core.lastRestoredBackupPath,
          '/cache/imports/import_123.kevera-backup',
        );
        // The SAF import copy must be deleted after the restore instead of the
        // old no-op Rust cleanup call (which targeted the Kevera data directory
        // and never matched the cache import path, leaking the archive).
        expect(bridge.deletedPaths, [
          '/cache/imports/import_123.kevera-backup',
        ]);
        expectToast(
          committedFailure
              ? 'Backup restored, but runtime initialization failed. Restart the app before generating again.'
              : 'Backup restored.',
        );
      },
    );
  }

  testWidgets('Backup and restore show busy toast when system is busy', (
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
        theme: KeveraTheme.light(),
        home: SettingsPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    // Try Backup while busy
    await tester.ensureVisible(find.text('Back Up Kevera'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Back Up Kevera'));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(KeButton, 'Back Up'));
    await tester.pumpAndSettle();

    expectToast('A generation is running. Stop it before backing up.');
  });
}
