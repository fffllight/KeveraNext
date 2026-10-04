import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/moments/moment_feed_page.dart';
import 'package:kevera_next/moments/moment_jobs_page.dart';
import 'package:kevera_next/moments/moment_repository.dart';
import 'package:kevera_next/moments/moment_settings_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/mcp.dart';
import 'package:kevera_next/src/rust/api/moments.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/moments/domain.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'toast_test_support.dart';

class _FakeMomentsCore implements KeveraCore {
  final List<MomentPostView> feed = [];
  final Map<String, AssetView> assets = {};

  @override
  Future<AssetView?> getAsset({required String id}) async => assets[id];
  Object? feedError;
  Future<List<MomentJobView>> Function()? onListJobs;
  final List<MomentJobView> jobs = [];
  final List<CharacterView> characters = [
    const CharacterView(
      id: 'c1',
      name: 'Alice',
      definition: 'Painter',
      alternateGreetings: [],
      createdAtMs: 1000,
      updatedAtMs: 1000,
    ),
  ];

  MomentSettingsView settings = const MomentSettingsView(
    postPrompt: 'post prompt',
    commentPrompt: 'comment prompt',
    replyPrompt: 'reply prompt',
    outreachPrompt: 'outreach prompt',
    autoReply: true,
    staggerEnabled: false,
    pullToPost: false,
    banterLevel: 'normal',
    concurrency: 2,
    userDisplayName: '我',
  );

  final StreamController<MomentWatchEvent> watchController =
      StreamController<MomentWatchEvent>.broadcast();

  @override
  Future<List<MomentPostView>> momentFeed() async {
    final error = feedError;
    if (error != null) {
      throw error;
    }
    return feed;
  }

  @override
  Stream<MomentWatchEvent> watchMoments() => watchController.stream;

  List<ProviderProfileView> providerProfiles = [];
  List<McpServerView> mcpServers = [];
  Future<List<McpToolView>> Function(String id)? onListMcpServerTools;
  String? lastUpdatePatchJson;
  String? presetApiKey;
  Object? updateSettingsError;

  @override
  Future<void> setMomentsPresetApiKey({String? apiKey}) async {
    presetApiKey = apiKey;
  }

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async =>
      providerProfiles;

  @override
  Future<List<McpServerView>> listMcpServers() async => mcpServers;

  @override
  Future<List<McpToolView>> listMcpServerTools({required String id}) async {
    return onListMcpServerTools?.call(id) ?? const [];
  }

  @override
  Future<List<CharacterView>> listCharacters() async => characters;

  @override
  Future<List<MomentJobView>> listMomentJobs() async =>
      onListJobs == null ? jobs : await onListJobs!();

  @override
  Future<MomentSettingsView> getMomentSettings() async => settings;

  @override
  Future<MomentSettingsView> updateMomentSettings({
    required String patchJson,
  }) async {
    lastUpdatePatchJson = patchJson;
    final error = updateSettingsError;
    if (error != null) throw error;
    return settings;
  }

  @override
  Future<bool> toggleUserMomentLike({required String momentId}) async {
    return true;
  }

  @override
  Future<MomentReactionView> addUserMomentComment({
    required String momentId,
    required String body,
    String? replyToId,
  }) async {
    return MomentReactionView(
      id: 'rx-new',
      momentId: momentId,
      author: const MomentAuthorView.user(name: '我'),
      kind: 'comment',
      body: body,
      replyToId: replyToId,
      createdAtMs: DateTime.now().millisecondsSinceEpoch,
    );
  }

  @override
  Future<bool> cancelMomentJob({required String jobId}) async => true;

  @override
  Future<bool> retryMomentJob({required String jobId}) async => true;

  @override
  Future<String> startMomentBanter({required String momentId}) async =>
      'job-ban';

  @override
  Future<String> startMomentOutreach({
    required String momentId,
    required String characterId,
  }) async => 'job-out';

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUpToastMock();
  group('Moments UI and Repository Tests', () {
    late _FakeMomentsCore fakeCore;
    late MomentRepository repository;
    late ProviderCredentialStore credentialStore;

    setUp(() {
      FlutterSecureStorage.setMockInitialValues({});
      fakeCore = _FakeMomentsCore();
      repository = MomentRepository(core: fakeCore);
      credentialStore = ProviderCredentialStore();
    });

    tearDown(() {
      repository.dispose();
      fakeCore.watchController.close();
    });

    test('MomentRepository forwards revision events', () async {
      repository.startWatching();

      final events = <int>[];
      final sub = repository.revisionStream.listen(events.add);

      fakeCore.watchController.add(MomentWatchEvent(revision: BigInt.from(42)));
      await Future<void>.delayed(const Duration(milliseconds: 50));

      expect(events, contains(42));

      await sub.cancel();
    });

    testWidgets('MomentFeedPage renders empty state when no posts exist', (
      tester,
    ) async {
      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: MomentFeedPage(
            core: fakeCore,
            credentialStore: credentialStore,
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('朋友圈'), findsOneWidget);
      expect(find.text('还没有任何朋友圈动态'), findsOneWidget);
      expect(find.text('发第一条动态'), findsOneWidget);
    });

    testWidgets('MomentFeedPage reports an initial feed failure', (
      tester,
    ) async {
      fakeCore.feedError = StateError('feed unavailable');

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: MomentFeedPage(
            core: fakeCore,
            credentialStore: credentialStore,
          ),
        ),
      );
      await tester.pumpAndSettle();

      expectToast('加载动态失败。');
    });

    testWidgets('MomentFeedPage renders posts with likes and comments', (
      tester,
    ) async {
      fakeCore.feed.add(
        MomentPostView(
          id: 'post-1',
          author: const MomentAuthorView.character(id: 'c1', name: 'Alice'),
          createdAtMs: DateTime.now().millisecondsSinceEpoch - 60000,
          body: 'Hello from wonderland!',
          imagePrompt: 'Internal illustration prompt: woodland in watercolor',
          promptVersion: 'moment-v1',
          images: const [],
          likes: const [MomentAuthorView.user(name: '我')],
          userLiked: true,
          comments: [
            MomentReactionView(
              id: 'rx-1',
              momentId: 'post-1',
              author: const MomentAuthorView.character(id: 'c1', name: 'Alice'),
              kind: 'comment',
              body: 'Hope everyone is doing well.',
              createdAtMs: DateTime.now().millisecondsSinceEpoch - 30000,
            ),
          ],
        ),
      );

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: MomentFeedPage(
            core: fakeCore,
            credentialStore: credentialStore,
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Alice'), findsWidgets);
      expect(find.text('Hello from wonderland!'), findsOneWidget);
      expect(find.textContaining('Internal illustration prompt'), findsNothing);
      expect(
        find.byWidgetPredicate(
          (w) =>
              w is RichText &&
              w.text.toPlainText().contains('Hope everyone is doing well.'),
        ),
        findsOneWidget,
      );
      expect(find.text('我'), findsOneWidget); // like text
    });

    testWidgets(
      'feed images retain the full source in single and multi-image posts',
      (tester) async {
        tester.view.physicalSize = const Size(390, 844);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.reset);
        final directory = Directory.systemTemp.createTempSync('moment-images-');
        addTearDown(() => directory.deleteSync(recursive: true));
        final file = File('${directory.path}/landscape.png');
        await tester.runAsync(() async {
          final recorder = ui.PictureRecorder();
          final canvas = Canvas(recorder);
          canvas.drawRect(
            const Rect.fromLTWH(0, 0, 80, 40),
            Paint()..color = Colors.blue,
          );
          final picture = recorder.endRecording();
          final image = await picture.toImage(80, 40);
          final png = await image.toByteData(format: ui.ImageByteFormat.png);
          file.writeAsBytesSync(png!.buffer.asUint8List());
          image.dispose();
          picture.dispose();
        });
        await tester.pumpWidget(
          const MaterialApp(
            locale: Locale('zh'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: [Locale('en'), Locale('zh')],
            home: SizedBox(),
          ),
        );
        await tester.runAsync(
          () => precacheImage(
            FileImage(file),
            tester.element(find.byType(MaterialApp)),
          ),
        );
        fakeCore.assets['landscape'] = AssetView(
          id: 'landscape',
          mimeType: 'image/png',
          byteSize: BigInt.from(file.lengthSync()),
          width: 80,
          height: 40,
          displayPath: file.path,
        );
        const attachment = MomentImageView(
          assetId: 'landscape',
          mimeType: 'image/png',
          width: 80,
          height: 40,
        );
        for (final count in [1, 2]) {
          fakeCore.feed
            ..clear()
            ..add(
              MomentPostView(
                id: 'with-images',
                author: const MomentAuthorView.user(name: '我'),
                createdAtMs: 0,
                body: 'A complete landscape',
                promptVersion: 'moment-v1',
                images: List.filled(count, attachment),
                likes: const [],
                userLiked: false,
                comments: const [],
              ),
            );
          await tester.pumpWidget(
            MaterialApp(
              locale: const Locale('zh'),
              localizationsDelegates: AppLocalizations.localizationsDelegates,
              supportedLocales: const [Locale('en'), Locale('zh')],
              home: MomentFeedPage(
                key: ValueKey(count),
                core: fakeCore,
                credentialStore: credentialStore,
              ),
            ),
          );
          await tester.pumpAndSettle();
          final images = find.byType(RawImage);
          expect(images, findsNWidgets(count));
          for (final element in images.evaluate()) {
            final rendered = element.renderObject! as RenderImage;
            expect(rendered.image, isNotNull);
            expect(rendered.size.width, greaterThan(count == 1 ? 320 : 150));
            if (count == 1) {
              expect(rendered.size.aspectRatio, closeTo(2, 0.01));
            }
            final sourceSize = Size(
              rendered.image!.width.toDouble(),
              rendered.image!.height.toDouble(),
            );
            expect(
              applyBoxFit(rendered.fit!, sourceSize, rendered.size).source,
              sourceSize,
            );
          }
          await tester.tap(find.byType(Image).first);
          await tester.pumpAndSettle();
          expect(find.text('1/$count'), findsOneWidget);
          expect(find.byType(InteractiveViewer), findsWidgets);
          await tester.tap(find.byTooltip('返回'));
          await tester.pumpAndSettle();
        }
      },
    );

    testWidgets('newer job refresh wins over a delayed initial load', (
      tester,
    ) async {
      final oldLoad = Completer<List<MomentJobView>>();
      var calls = 0;
      fakeCore.onListJobs = () =>
          ++calls == 1 ? oldLoad.future : Future.value(const []);
      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: MomentJobsPage(repository: repository),
        ),
      );
      await tester.pump(const Duration(seconds: 3));
      await tester.pump();
      oldLoad.complete([
        const MomentJobView(
          id: 'old-job',
          kind: 'post',
          state: 'running',
          payloadJson: '{}',
          createdAtMs: 1000,
          steps: [],
          completedSteps: 0,
          totalSteps: 1,
          failedSteps: 0,
        ),
      ]);
      await tester.pumpAndSettle();
      expect(find.text('stale job'), findsNothing);
      expect(find.byType(KeActivityIndicator), findsNothing);
    });

    testWidgets('MomentJobsPage renders job list and step status', (
      tester,
    ) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(393, 852);
      addTearDown(tester.view.reset);
      fakeCore.jobs.add(
        const MomentJobView(
          id: 'job-1',
          kind: 'post',
          state: 'cancelled',
          payloadJson: '{}',
          createdAtMs: 1000,
          steps: [
            MomentJobStepView(
              jobId: 'job-1',
              characterId: 'c1',
              characterName: 'Alice',
              action: 'post',
              state: 'answered',
              notBeforeMs: 1000,
            ),
          ],
          completedSteps: 1,
          totalSteps: 2,
          failedSteps: 1,
        ),
      );

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('en'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: MomentJobsPage(repository: repository),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Moment Job Queue'), findsOneWidget);
      expect(find.text('Publish post'), findsOneWidget);
      expect(find.text('1/2 completed · 1 failed'), findsOneWidget);
      expect(find.text('CANCELLED'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('MomentSettingsPage displays user configuration', (
      tester,
    ) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(393, 852);
      addTearDown(tester.view.reset);
      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('en'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: MomentSettingsPage(
            repository: repository,
            credentialStore: credentialStore,
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Moment Settings'), findsOneWidget);
      expect(find.text('My Moment display name'), findsOneWidget);
      await tester.ensureVisible(find.byType(KeSelect<String>).last);
      await tester.pumpAndSettle();
      expect(find.text('Character banter level:'), findsOneWidget);
      expect(find.text('Automatic replies'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets(
      'MomentSettingsPage toggles independent model and selects existing provider',
      (tester) async {
        fakeCore.providerProfiles = [
          const ProviderProfileView(
            id: 'prof-1',
            displayName: 'DeepSeek Chat',
            kind: ProviderKindView.openAiCompatible,
            baseUrl: 'https://api.deepseek.com/v1',
            model: 'deepseek-chat',
            allowInsecureHttp: false,
            contextWindowTokens: null,
            responseReserveTokens: null,
            isActive: true,
            position: 0,
            createdAtMs: 1000,
            updatedAtMs: 1000,
            reasoningEffort: null,
            useResponsesApi: false,
          ),
          const ProviderProfileView(
            id: 'prof-2',
            displayName: 'Gemini Pro',
            kind: ProviderKindView.gemini,
            baseUrl: '',
            model: 'gemini-1.5-pro',
            allowInsecureHttp: false,
            contextWindowTokens: null,
            responseReserveTokens: null,
            isActive: false,
            position: 1,
            createdAtMs: 1000,
            updatedAtMs: 1000,
            reasoningEffort: null,
            useResponsesApi: false,
          ),
        ];

        await credentialStore.writeApiKey(
          'prof-1',
          'deepseek-test-key',
          target: ProviderProfileCredentialStore.profileCredentialTarget(
            ProviderKindView.openAiCompatible,
            'https://api.deepseek.com/v1',
          ),
        );

        await tester.pumpWidget(
          MaterialApp(
            locale: const Locale('zh'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: const [Locale('en'), Locale('zh')],
            theme: KeveraTheme.light(),
            home: MomentSettingsPage(
              repository: repository,
              credentialStore: credentialStore,
            ),
          ),
        );
        await tester.pumpAndSettle();

        // Initially custom preset is off
        expect(find.text('选择供应商模型：'), findsNothing);

        // Turn on custom preset switch
        final customPresetSwitch = find.descendant(
          of: find.ancestor(
            of: find.text('使用独立模型配置'),
            matching: find.byType(KeListRow),
          ),
          matching: find.byType(KeSwitch),
        );
        await tester.drag(find.byType(ListView), const Offset(0, -250));
        await tester.pumpAndSettle();
        await tester.tap(customPresetSwitch);
        await tester.pumpAndSettle();

        // Now provider selector should be visible
        expect(find.text('选择供应商模型：'), findsOneWidget);
        expect(
          find.text('DeepSeek Chat (OpenAI · deepseek-chat)'),
          findsOneWidget,
        );
        expect(find.text('deepseek-chat'), findsOneWidget);
        expect(find.text('OpenAI 兼容'), findsOneWidget);

        // Tap Save
        await tester.tap(find.text('保存'));
        await tester.pumpAndSettle();

        // Verify patch was saved with profile_id and provider fields
        expect(fakeCore.lastUpdatePatchJson, isNotNull);
        expect(fakeCore.lastUpdatePatchJson, contains('"profile_id":"prof-1"'));
        expect(
          fakeCore.lastUpdatePatchJson,
          contains('"model":"deepseek-chat"'),
        );
      },
    );

    testWidgets(
      'MomentSettingsPage shows empty provider state when no profiles exist',
      (tester) async {
        fakeCore.providerProfiles = [];

        await tester.pumpWidget(
          MaterialApp(
            locale: const Locale('zh'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: const [Locale('en'), Locale('zh')],
            theme: KeveraTheme.light(),
            home: MomentSettingsPage(
              repository: repository,
              credentialStore: credentialStore,
            ),
          ),
        );
        await tester.pumpAndSettle();

        final customPresetSwitch = find.descendant(
          of: find.ancestor(
            of: find.text('使用独立模型配置'),
            matching: find.byType(KeListRow),
          ),
          matching: find.byType(KeSwitch),
        );
        await tester.drag(find.byType(ListView), const Offset(0, -250));
        await tester.pumpAndSettle();
        await tester.tap(customPresetSwitch);
        await tester.pumpAndSettle();

        expect(find.text('暂无已配置的供应商模型，请先前往添加。'), findsOneWidget);
        expect(find.text('前往供应商管理'), findsOneWidget);
      },
    );

    testWidgets(
      'invalid image arguments do not replace the saved Moments key',
      (tester) async {
        fakeCore.settings = const MomentSettingsView(
          imageTool: ImageToolPresetView(
            serverId: 'server-1',
            toolName: 'generate_image',
            argumentsJson: '{"prompt":"{{prompt}}"}',
          ),
          postPrompt: 'post prompt',
          commentPrompt: 'comment prompt',
          replyPrompt: 'reply prompt',
          outreachPrompt: 'outreach prompt',
          autoReply: true,
          staggerEnabled: false,
          pullToPost: false,
          banterLevel: 'normal',
          concurrency: 2,
          userDisplayName: '我',
        );
        await credentialStore.saveMomentsApiKey('existing-key');

        await tester.pumpWidget(
          MaterialApp(
            locale: const Locale('zh'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: const [Locale('en'), Locale('zh')],
            theme: KeveraTheme.light(),
            home: MomentSettingsPage(
              repository: repository,
              credentialStore: credentialStore,
            ),
          ),
        );
        await tester.pumpAndSettle();

        final argumentsField = find.byWidgetPredicate(
          (widget) => widget is KeTextField && widget.label == '工具参数 JSON',
        );
        await tester.ensureVisible(argumentsField);
        await tester.enterText(argumentsField, '{');
        await tester.tap(find.text('保存'));
        await tester.pumpAndSettle();

        expect(fakeCore.lastUpdatePatchJson, isNull);
        expect(await credentialStore.getMomentsApiKey(), 'existing-key');
        expectToast('保存设置失败。');
      },
    );

    testWidgets('failed settings commit restores the previous Moments key', (
      tester,
    ) async {
      fakeCore.providerProfiles = [
        const ProviderProfileView(
          id: 'prof-1',
          displayName: 'Provider',
          kind: ProviderKindView.openAiCompatible,
          baseUrl: 'https://example.com/v1',
          model: 'model',
          allowInsecureHttp: false,
          contextWindowTokens: null,
          responseReserveTokens: null,
          isActive: true,
          position: 0,
          createdAtMs: 1000,
          updatedAtMs: 1000,
          reasoningEffort: null,
          useResponsesApi: false,
        ),
      ];
      fakeCore.updateSettingsError = Exception('commit failed');
      await credentialStore.writeApiKey(
        'prof-1',
        'new-key',
        target: ProviderProfileCredentialStore.profileCredentialTarget(
          ProviderKindView.openAiCompatible,
          'https://example.com/v1',
        ),
      );
      await credentialStore.saveMomentsApiKey('existing-key');

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: MomentSettingsPage(
            repository: repository,
            credentialStore: credentialStore,
          ),
        ),
      );
      await tester.pumpAndSettle();

      final customPresetSwitch = find.descendant(
        of: find.ancestor(
          of: find.text('使用独立模型配置'),
          matching: find.byType(KeListRow),
        ),
        matching: find.byType(KeSwitch),
      );
      await tester.drag(find.byType(ListView), const Offset(0, -250));
      await tester.pumpAndSettle();
      await tester.tap(customPresetSwitch);
      await tester.pumpAndSettle();
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();

      expect(await credentialStore.getMomentsApiKey(), 'existing-key');
      expectToast('保存设置失败。');
    });

    testWidgets('stale MCP tool loads cannot overwrite the selected server', (
      tester,
    ) async {
      tester.view.physicalSize = const Size(900, 1800);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      const serverA = McpServerView(
        id: 'server-a',
        displayName: 'Server A',
        serverUrl: 'https://a.example/mcp',
        allowInsecureHttp: false,
        enabled: true,
        position: 0,
        state: McpConnectionStateView.disconnected,
        toolCount: 1,
        createdAtMs: 0,
        updatedAtMs: 0,
      );
      const serverB = McpServerView(
        id: 'server-b',
        displayName: 'Server B',
        serverUrl: 'https://b.example/mcp',
        allowInsecureHttp: false,
        enabled: true,
        position: 1,
        state: McpConnectionStateView.disconnected,
        toolCount: 1,
        createdAtMs: 0,
        updatedAtMs: 0,
      );
      final toolsA = Completer<List<McpToolView>>();
      final toolsB = Completer<List<McpToolView>>();
      fakeCore.mcpServers = [serverA, serverB];
      fakeCore.onListMcpServerTools = (id) =>
          id == serverA.id ? toolsA.future : toolsB.future;

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: MomentSettingsPage(
            repository: repository,
            credentialStore: credentialStore,
          ),
        ),
      );
      await tester.pumpAndSettle();

      final imageToolSwitch = find.descendant(
        of: find.ancestor(
          of: find.text('生成角色动态配图'),
          matching: find.byType(KeListRow),
        ),
        matching: find.byType(KeSwitch),
      );
      await tester.tap(imageToolSwitch);
      await tester.pumpAndSettle();

      final serverDropdown = find.byWidgetPredicate(
        (widget) => widget is KeSelect<String> && widget.label == 'MCP 服务器',
      );
      await tester.tap(serverDropdown);
      await tester.pumpAndSettle();
      await tester.tap(find.textContaining('Server A').last);
      await tester.pump();

      await tester.tap(serverDropdown);
      await tester.pump(const Duration(seconds: 1));
      await tester.tap(find.textContaining('Server B').last);
      await tester.pump();

      toolsB.complete(const [
        McpToolView(
          name: 'tool-b',
          description: '',
          inputSchemaJson: '{}',
          suggestedArgumentsJson: '{"prompt":"{{prompt}}"}',
        ),
      ]);
      await tester.pump();
      toolsA.complete(const [
        McpToolView(
          name: 'tool-a',
          description: '',
          inputSchemaJson: '{}',
          suggestedArgumentsJson: '{"prompt":"{{prompt}}"}',
        ),
      ]);
      await tester.pumpAndSettle();

      expect(find.text('tool-b'), findsOneWidget);
      expect(find.text('tool-a'), findsNothing);

      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(fakeCore.lastUpdatePatchJson, contains('"server_id":"server-b"'));
      expect(fakeCore.lastUpdatePatchJson, contains('"tool_name":"tool-b"'));
    });
  });
}
