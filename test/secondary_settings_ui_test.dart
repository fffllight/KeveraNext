import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/settings/about_page.dart';
import 'package:kevera_next/settings/mcp_servers_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/settings/settings_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/mcp.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/api/providers.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import 'toast_test_support.dart';

class _SecondarySettingsCore implements KeveraCore {
  _SecondarySettingsCore({
    this.profiles = const [],
    this.servers = const [],
    this.connectError,
  });

  final List<ProviderProfileView> profiles;
  final List<McpServerView> servers;
  Object? connectError;

  @override
  Future<McpServerView> connectMcpServer({required String id}) async {
    if (connectError case final error?) throw error;
    return servers.singleWhere((server) => server.id == id);
  }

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
          allowInsecureHttp: p.allowInsecureHttp,
          customBody: '{}',
        ),
      ),
  ];

  @override
  Future<List<ModelView>> listModels({String? providerId}) async => [];

  @override
  Future<List<McpServerView>> listMcpServers() async => servers;

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUpToastMock();
  setUp(() => FlutterSecureStorage.setMockInitialValues({}));

  for (final dark in [false, true]) {
    testWidgets('settings icons remain complete and aligned (dark: $dark)', (
      tester,
    ) async {
      await tester.binding.setSurfaceSize(const Size(360, 800));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await tester.pumpWidget(
        MaterialApp(
          theme: dark ? KeveraTheme.dark() : KeveraTheme.light(),
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: AppLocalizations.supportedLocales,
          builder: (context, child) => MediaQuery(
            data: MediaQuery.of(context)
                .copyWith(textScaler: const TextScaler.linear(1.5)),
            child: child!,
          ),
          home: SettingsPage(
            core: _SecondarySettingsCore(),
            credentialStore: ProviderProfileCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();
      final context = tester.element(find.byType(SettingsPage));
      final l10n = context.l10n;
      final icons = {
        l10n.modelSettings: LucideIcons.slidersHorizontal,
        l10n.modelProvider: LucideIcons.network,
        l10n.mcpTools: LucideIcons.plug,
        l10n.display: LucideIcons.palette,
        l10n.userPersonas: LucideIcons.user,
        l10n.promptPresets: LucideIcons.fileSliders,
        l10n.archivedChats: LucideIcons.archive,
        l10n.backupKevera: LucideIcons.upload,
        l10n.restoreKevera: LucideIcons.download,
        l10n.logs: LucideIcons.fileText,
        l10n.about: LucideIcons.info,
      };
      double? titleLeft;
      for (final entry in icons.entries) {
        final row = find.widgetWithText(KeListRow, entry.key);
        await tester.scrollUntilVisible(row, 180);
        await tester.pumpAndSettle();
        final iconFinder = find.descendant(
          of: row,
          matching: find.byIcon(entry.value),
        );
        expect(iconFinder, findsOneWidget);
        final icon = tester.widget<Icon>(iconFinder);
        expect(icon.size, 22);
        expect(icon.color, context.keTokens.colors.textSecondary);
        final left = tester.getTopLeft(find.text(entry.key)).dx;
        titleLeft ??= left;
        expect(left, titleLeft);
        expect(tester.takeException(), isNull);
      }
    });
  }

  testWidgets('settings opens About with reference links and returns', (
    tester,
  ) async {
    const channel = MethodChannel('kevera/platform/external_link');
    final opened = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, (
      call,
    ) async {
      expect(call.method, 'openHttpsUrl');
      opened.add((call.arguments as Map)['url'] as String);
      return null;
    });
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        channel,
        null,
      ),
    );
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        locale: const Locale('en'),
        home: SettingsPage(
          core: _SecondarySettingsCore(),
          credentialStore: ProviderProfileCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.text('About'), 400);
    await tester.tap(find.text('About'));
    await tester.pumpAndSettle();
    expect(find.byType(AboutPage), findsOneWidget);
    expect(find.text('Kevera'), findsOneWidget);
    expect(find.text('v1.0.0'), findsOneWidget);
    expect(find.text('Kevera Next'), findsNothing);

    const repositories = {
      'Project repository': 'fffllight/KeveraNext',
      'Legacy Kevera': 'fffllight/Kevera',
      'AndroidLiquidGlass': 'Kyant0/AndroidLiquidGlass',
      'ZeroAI': 'Natfii/ZeroAI',
      'ZeroClaw': 'zeroclaw-labs/zeroclaw',
      'SillyTavern': 'SillyTavern/SillyTavern',
      'Tavern Helper (JS-Slash-Runner)': 'N0VI028/JS-Slash-Runner',
      'Character Card V2': 'malfoyslastname/character-card-spec-v2',
      'Character Card V3': 'kwaroran/character-card-spec-v3',
      'SillyTavern Docs': 'SillyTavern/SillyTavern-Docs',
      'Extension-GroupGreetings': 'SillyTavern/Extension-GroupGreetings',
    };
    for (final entry in repositories.entries) {
      final row = find.widgetWithText(KeListRow, entry.key);
      await Scrollable.ensureVisible(tester.element(row), alignment: 0.5);
      await tester.pumpAndSettle();
      expect(
        tester.widget<KeListRow>(row).subtitle,
        contains('https://github.com/${entry.value}'),
      );
      await tester.tap(row);
      await tester.pumpAndSettle();
    }
    expect(
      opened,
      repositories.values.map((repository) => 'https://github.com/$repository'),
    );
    expect(toastCalls, isEmpty);
    expect(tester.takeException(), isNull);
    await tester.tap(find.byTooltip('Back'));
    await tester.pumpAndSettle();
    expect(find.byType(AboutPage), findsNothing);
    expect(find.byType(SettingsPage), findsOneWidget);
  });

  testWidgets(
    'About supports Chinese, dark theme, large text and link failure',
    (tester) async {
      tester.view.physicalSize = const Size(360, 800);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      const channel = MethodChannel('kevera/platform/external_link');
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, (
        call,
      ) async {
        throw PlatformException(code: 'LINK_OPEN_FAILED');
      });
      addTearDown(
        () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          channel,
          null,
        ),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.dark(),
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: AppLocalizations.supportedLocales,
          builder: (context, child) => MediaQuery(
            data: MediaQuery.of(context)
                .copyWith(textScaler: const TextScaler.linear(2)),
            child: child!,
          ),
          home: const AboutPage(),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('关于'), findsOneWidget);
      await Scrollable.ensureVisible(
        tester.element(find.text('项目仓库')),
        alignment: 0.5,
      );
      await tester.pumpAndSettle();
      await tester.tap(find.text('项目仓库'));
      await tester.pumpAndSettle();
      expectToast('无法打开链接，请检查是否有可用的浏览器。');
      await tester.scrollUntilVisible(find.text('AndroidLiquidGlass'), 400);
      expect(
        tester
            .widget<KeListRow>(
              find.widgetWithText(KeListRow, 'AndroidLiquidGlass'),
            )
            .subtitle,
        contains('液态玻璃着色算法与底部导航交互参考，部分算法适配至 Flutter/Impeller。'),
      );
      await tester.ensureVisible(find.text('Extension-GroupGreetings'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('provider menu uses the shared secondary-page vocabulary', (
    tester,
  ) async {
    final core = _SecondarySettingsCore(
      profiles: const [
        ProviderProfileView(
          id: 'provider-1',
          displayName: 'Daily model',
          kind: ProviderKindView.openAiCompatible,
          baseUrl: 'https://example.com/v1',
          model: 'model-1',
          allowInsecureHttp: false,
          isActive: true,
          position: 0,
          createdAtMs: 0,
          updatedAtMs: 0,
          useResponsesApi: false,
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: ProviderProfilesPage(
          core: core,
          credentialStore: ProviderProfileCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(KeAppBar), findsOneWidget);
    expect(find.widgetWithText(KeCard, 'Daily model'), findsOneWidget);
    expect(find.widgetWithText(KeListRow, 'Daily model'), findsOneWidget);
    expect(find.text('OpenAI Chat Completions · 0 models'), findsOneWidget);
    expect(find.byIcon(LucideIcons.network), findsOneWidget);
    expect(find.byTooltip('Add Provider'), findsOneWidget);
    expect(find.byType(ListTile), findsNothing);
  });

  testWidgets('MCP menu uses Ke rows and the shared switch', (tester) async {
    final core = _SecondarySettingsCore(
      servers: const [
        McpServerView(
          id: 'server-1',
          displayName: 'Local tools',
          serverUrl: 'https://example.com/mcp',
          allowInsecureHttp: false,
          enabled: true,
          position: 0,
          state: McpConnectionStateView.disconnected,
          toolCount: 0,
          createdAtMs: 0,
          updatedAtMs: 0,
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: McpServersPage(core: core),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(KeAppBar), findsOneWidget);
    expect(find.byType(KeListGroup), findsOneWidget);
    expect(find.byType(KeListRow), findsOneWidget);
    expect(find.byType(KeSwitch), findsOneWidget);
    expect(find.byIcon(LucideIcons.plug), findsOneWidget);
    expect(find.text('Disconnected'), findsOneWidget);
    await tester.tap(
      find.byTooltip(
        tester.element(find.byType(McpServersPage)).l10n.addServer,
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byIcon(LucideIcons.power), findsOneWidget);
    expect(find.byIcon(LucideIcons.shieldAlert), findsOneWidget);
    final enabledSwitch = find.byType(KeSwitch).first;
    expect(tester.widget<KeSwitch>(enabledSwitch).value, isTrue);
    await tester.tap(enabledSwitch);
    await tester.pumpAndSettle();
    expect(tester.widget<KeSwitch>(enabledSwitch).value, isFalse);
    expect(find.byType(ListTile), findsNothing);
  });

  testWidgets('MCP connection explains runtime busy and permits retry', (
    tester,
  ) async {
    final core = _SecondarySettingsCore(
      connectError: const CoreError(
        kind: CoreErrorKind.runtimeBusy,
        code: 'runtime_busy',
        debugContext: 'Core configuration is currently being updated.',
      ),
      servers: const [
        McpServerView(
          id: 'server-1',
          displayName: 'Local tools',
          serverUrl: 'https://example.com/mcp',
          allowInsecureHttp: false,
          enabled: true,
          position: 0,
          state: McpConnectionStateView.disconnected,
          toolCount: 0,
          createdAtMs: 0,
          updatedAtMs: 0,
        ),
      ],
    );
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: McpServersPage(core: core),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Connect'));
    await tester.pumpAndSettle();
    expectToast('Another operation is still running. Try again shortly.');
    expect(
      toastCalls.map((call) => call.arguments['message']),
      isNot(contains('Could not connect to the MCP server.')),
    );

    core.connectError = null;
    toastCalls.clear();
    await tester.tap(find.byTooltip('Connect'));
    await tester.pumpAndSettle();
    expectToast('Connected to Local tools (0 tools)');
  });
}
