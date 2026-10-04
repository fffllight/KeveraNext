import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/logging/log_viewer_page.dart';
import 'package:kevera_next/moments/moment_repository.dart';
import 'package:kevera_next/moments/moment_settings_page.dart';
import 'package:kevera_next/rp/album/album_photo_viewer.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/search/local_search_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/shell/ke_tab_bar.dart';
import 'package:kevera_next/shell/kevera_shell_page.dart';
import 'package:kevera_next/src/rust/api/album.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/generation.dart';
import 'package:kevera_next/src/rust/api/logging.dart';
import 'package:kevera_next/src/rust/api/moments.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/api/providers.dart';
import 'package:kevera_next/src/rust/api/scene_state.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'character_card_interop_ui_test.dart' as interop;
import 'chat_consolidation_ui_test.dart' as existing;
import 'conversation_backup_restore_ui_test.dart' as backup;
import 'local_search_ui_test.dart' as search;
import 'rp/album_photo_viewer_test.dart' as album;
import 'toast_test_support.dart';

class SlowRepo extends album.FakeAlbumRepository {
  final pending = Completer<void>();
  @override
  Future<void> setFavorite(String id, bool value) async {
    await pending.future;
    favoriteMap[id] = value;
  }
}

void searchAndAlbumRegressions() {
  testWidgets('clearing during debounce must not restart old search', (
    tester,
  ) async {
    FlutterSecureStorage.setMockInitialValues({});
    final core = search.FakeSearchKeveraCore();
    await tester.pumpWidget(
      MaterialApp(
        home: LocalSearchPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
        ),
      ),
    );
    await tester.enterText(find.byType(TextField), 'old query');
    await tester.pump(const Duration(milliseconds: 50));
    await tester.tap(find.byTooltip('Clear search'));
    await tester.pump(const Duration(milliseconds: 350));
    expect(
      core.searchCallCount,
      0,
      reason: 'Cleared input must cancel queued query',
    );
  });
  testWidgets('favorite completion must retain identity after page change', (
    tester,
  ) async {
    final repo = SlowRepo();
    final photos = List.generate(
      2,
      (i) => AlbumPhotoView(
        assetId: 'asset-$i',
        conversationId: 'c',
        messageId: 'm-$i',
        takenAtMs: 0,
        displayTitle: '图片',
        width: 1,
        height: 1,
        byteSize: BigInt.one,
        isFavorite: false,
      ),
    );
    String? navigated;
    await tester.pumpWidget(
      MaterialApp(
        home: AlbumPhotoViewer(
          repository: repo,
          photos: photos,
          onNavigateToMessage: (_, id) => navigated = id,
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(
      find.byKey(const ValueKey('photo_viewer_favorite_button')),
    );
    final page = tester.widget<PageView>(find.byType(PageView));
    page.controller!.jumpToPage(1);
    await tester.pumpAndSettle();
    expect(page.controller!.page, 1);
    repo.pending.complete();
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('More'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Go to Message'));
    await tester.pump();
    expect(navigated, 'm-1', reason: 'Current photo must remain second photo');
  });
}

const conv = ConversationView(
  id: 'c',
  title: 'Chat',
  isPinned: false,
  isArchived: false,
  createdAtMs: 0,
  updatedAtMs: 0,
  lastActivityAtMs: 0,
  promptPresetId: 'p',
);

class ChatCore extends existing.FakeConsolidationCore {
  ChatCore(List<MessageView> messages)
    : super(conversations: [conv], messages: messages);
  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => [];
  @override
  Future<List<SwipeGroupView>> listSwipeGroups({
    required String conversationId,
  }) async => [
    const SwipeGroupView(
      groupId: 'g',
      variants: [
        SwipeVariantView(
          id: 'm-0',
          isActive: true,
          status: MessageStatusView.complete,
          createdAtMs: 0,
        ),
        SwipeVariantView(
          id: 'alternate',
          isActive: false,
          status: MessageStatusView.complete,
          createdAtMs: 0,
        ),
      ],
    ),
  ];
  @override
  Future<SceneStateSettingsView> getSceneStateSettings() async =>
      const SceneStateSettingsView(
        enabled: false,
        allowModelUpdates: false,
        injectIntoPrompt: false,
        showStateChanges: false,
      );
}

MessageView msg(int i) => MessageView(
  id: 'm-$i',
  conversationId: 'c',
  role: MessageRoleView.assistant,
  status: MessageStatusView.complete,
  parts: [
    MessagePartView(
      kind: MessagePartKindView.text,
      text: 'Message $i\nLine two\nLine three',
    ),
  ],
  createdAtMs: 0,
);
void chatRegressions() {
  setUp(() => FlutterSecureStorage.setMockInitialValues({}));
  testWidgets('opening existing chat must load variant controls', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        home: ChatPage(
          core: ChatCore([msg(0)]),
          credentialStore: ProviderCredentialStore(),
          initialConversationId: 'c',
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byTooltip('Next variant'), findsOneWidget);
  });
  testWidgets('message deep link must position the requested old message', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        home: ChatPage(
          core: ChatCore(List.generate(40, msg)),
          credentialStore: ProviderCredentialStore(),
          initialConversationId: 'c',
          initialMessageId: 'm-20',
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(
      find
          .byWidgetPredicate(
            (widget) => widget is MessageBubble && widget.message.id == 'm-20',
          )
          .hitTestable(),
      findsOneWidget,
    );
    await tester.pump(const Duration(seconds: 3));
  });
}

class SettingsCore implements KeveraCore {
  final pending = Completer<MomentSettingsView>();
  @override
  Future<MomentSettingsView> getMomentSettings() => pending.future;
  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

void momentSettingsRegressions() {
  testWidgets('Moments save must stay disabled until initial settings load', (
    tester,
  ) async {
    final core = SettingsCore();
    await tester.pumpWidget(
      MaterialApp(
        home: MomentSettingsPage(repository: MomentRepository(core: core)),
      ),
    );
    final save = tester.widget<KeButton>(find.byType(KeButton));
    expect(
      save.onPressed,
      isNull,
      reason: 'Saving defaults before load overwrites persisted configuration',
    );
    core.pending.completeError(StateError('settings unavailable'));
    await tester.pumpAndSettle();
    expect(find.text('Could not load settings.'), findsWidgets);
    expect(
      tester.widget<KeButton>(find.widgetWithText(KeButton, 'Save')).onPressed,
      isNull,
    );
  });
}

void main() {
  setUpToastMock();
  searchAndAlbumRegressions();
  chatRegressions();
  momentSettingsRegressions();
  loadingAndRestoreRegressions();
}

class SlowLogs implements LoggingDataSource {
  final request = Completer<List<LogEntryView>>();
  @override
  Future<LogPageView> listEntries(
    LogCategoryView category, {
    String? cursor,
  }) async => LogPageView(
    entries: category == LogCategoryView.request ? await request.future : [],
    warnings: const [],
  );
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class FailingProfilesCore implements KeveraCore {
  bool fail = true;
  @override
  Future<List<ModelView>> listModels({String? providerId}) async => [];
  @override
  Future<List<SupplierView>> listSuppliers() async {
    if (fail) throw StateError('load failed');
    return [];
  }

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async {
    if (fail) throw StateError('Read failed');
    return [];
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class RestoreCore extends backup.FakeBackupRestoreKeveraCore {
  RestoreCore() : super(summaries: []);
  int characterLoads = 0;
  @override
  Future<List<CharacterView>> listCharacters() async {
    characterLoads++;
    return [];
  }

  @override
  Future<List<PersonaView>> listPersonas() async => [];
  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async => [];
}

void loadingAndRestoreRegressions() {
  testWidgets('late logs cannot overwrite the selected category', (
    tester,
  ) async {
    final source = SlowLogs();
    await tester.pumpWidget(
      MaterialApp(
        home: LogViewerPage(core: FailingProfilesCore(), dataSource: source),
      ),
    );
    await tester.tap(find.text('App'));
    await tester.pumpAndSettle();
    source.request.complete([
      const LogEntryView(
        id: 'old',
        timestampMs: 0,
        level: 'info',
        title: 'Old request',
        summary: 'stale',
      ),
    ]);
    await tester.pumpAndSettle();
    expect(find.text('Old request'), findsNothing);
  });
  testWidgets('provider load failure offers a working retry', (tester) async {
    final core = FailingProfilesCore();
    await tester.pumpWidget(
      MaterialApp(
        home: ProviderProfilesPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Something went wrong.'), findsOneWidget);
    core.fail = false;
    await tester.tap(find.text('Retry'));
    await tester.pumpAndSettle();
    expect(find.text('Connect your model provider'), findsOneWidget);
  });
  testWidgets('oversized card is rejected before crossing the bridge', (
    tester,
  ) async {
    final dir = Directory.systemTemp.createTempSync('card-limit-');
    addTearDown(() => dir.deleteSync(recursive: true));
    final file = File('${dir.path}/large.json');
    final output = file.openSync(mode: FileMode.write);
    output.truncateSync(10 * 1024 * 1024 + 1);
    output.closeSync();
    final core = interop.FakeInteropCore();
    final bridge = interop.FakeInteropBridge(openDocumentResult: file.path);
    await tester.pumpWidget(
      MaterialApp(
        home: RpLibraryPage(core: core, documentBridge: bridge),
      ),
    );
    await tester.pumpAndSettle();
    await tester.runAsync(() async {
      // Start the menu action outside the fake async zone for real file I/O.
      tester
          .widget<KeMenuButton<String>>(
            find.byKey(const ValueKey('rp_library_overflow_menu')),
          )
          .onSelected!('import_card');
      await bridge.importCleanup.future.timeout(const Duration(seconds: 5));
    });
    await tester.pumpAndSettle();
    expect(core.importCalled, isFalse);
    expect(bridge.deletedPaths, contains(file.path));
    expectToast('Character card exceeds 10 MiB.');
  });
  testWidgets('restore reloads mounted chat and character tabs', (
    tester,
  ) async {
    final core = RestoreCore();
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      const MethodChannel('kevera/platform/document'),
      (call) async =>
          call.method == 'openDocument' ? '/tmp/test-restore.zip' : null,
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        const MethodChannel('kevera/platform/document'),
        null,
      ),
    );
    await tester.pumpWidget(
      MaterialApp(
        home: KeveraShellPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(core.characterLoads, 1);
    tester.widget<KeTabBar>(find.byType(KeTabBar)).onSelected(3);
    await tester.pumpAndSettle();
    await Scrollable.ensureVisible(
      tester.element(find.text('Restore Kevera')),
      alignment: 0.4,
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text('Restore Kevera'));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(KeButton, 'Restore'));
    await tester.pumpAndSettle();
    expect(core.characterLoads, 2);
    tester.widget<KeTabBar>(find.byType(KeTabBar)).onSelected(0);
    await tester.pumpAndSettle();
    expect(find.text('Restored Tale'), findsOneWidget);
  });
}
