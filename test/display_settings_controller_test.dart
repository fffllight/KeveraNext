import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/display_settings_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/settings_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/mcp.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

class FakeDisplayCore implements KeveraCore {
  FakeDisplayCore(this._stored);

  DisplaySettings _stored;
  Object? throwOnSet;
  Object? throwOnGet;
  int setCallCount = 0;

  /// When > 0, the next [setDisplaySettings] calls fail (decrementing).
  /// Unlike [throwOnSet] this gates a specific write regardless of when the
  /// serialized write queue actually invokes it.
  int failNextWrites = 0;

  @override
  Future<DisplaySettings> getDisplaySettings() async {
    if (throwOnGet != null) throw throwOnGet!;
    return _stored;
  }

  @override
  Future<void> setDisplaySettings({required DisplaySettings settings}) async {
    setCallCount++;
    if (failNextWrites > 0) {
      failNextWrites--;
      throw Exception('Disk error');
    }
    if (throwOnSet != null) throw throwOnSet!;
    _stored = settings;
  }

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => const [];

  @override
  Future<List<McpServerView>> listMcpServers() async => const [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  test('refresh mode saves and failed writes roll back', () async {
    final core = FakeDisplayCore(
      const DisplaySettings(
        refreshRateMode: 'adaptive',
        locale: 'system',
        themeMode: 'system',
        markdownUser: true,
        markdownReasoning: false,
        markdownAssistant: true,
        autoCollapseCodeBlock: false,
        autoCollapseCodeBlockLines: 2,
        codeBlockWrap: false,
      ),
    );
    final controller = DisplaySettingsController(core);
    await controller.load();
    await controller.setRefreshRateMode('balanced');
    expect((await core.getDisplaySettings()).refreshRateMode, 'balanced');
    core.failNextWrites = 1;
    await controller.setRefreshRateMode('adaptive');
    expect(controller.settings.refreshRateMode, 'balanced');
    controller.dispose();
  });

  const defaultSettings = DisplaySettings(
    refreshRateMode: 'adaptive',
    locale: 'system',
    themeMode: 'system',
    markdownUser: true,
    markdownReasoning: false,
    markdownAssistant: true,
    autoCollapseCodeBlock: false,
    autoCollapseCodeBlockLines: 2,
    codeBlockWrap: false,
  );

  group('DisplaySettingsController', () {
    test('load() restores saved settings and reports themeMode', () async {
      final core = FakeDisplayCore(defaultSettings);
      final controller = DisplaySettingsController(core);

      expect(controller.loaded, isFalse);
      expect(controller.themeMode, ThemeMode.system);

      await controller.load();

      expect(controller.loaded, isTrue);
      expect(controller.themeMode, ThemeMode.system);
      expect(controller.settings, defaultSettings);
    });

    test('load() falls back to default on read failure', () async {
      final core = FakeDisplayCore(defaultSettings);
      core.throwOnGet = Exception('DB corrupted');
      final controller = DisplaySettingsController(core);

      await controller.load();

      expect(controller.loaded, isTrue);
      expect(controller.themeMode, ThemeMode.system);
    });

    test('setThemeMode updates state immediately and writes to core', () async {
      final core = FakeDisplayCore(defaultSettings);
      final controller = DisplaySettingsController(core);
      await controller.load();

      int notifyCount = 0;
      controller.addListener(() => notifyCount++);

      await controller.setThemeMode(ThemeMode.dark);

      expect(controller.themeMode, ThemeMode.dark);
      expect(core._stored.themeMode, 'dark');
      expect(notifyCount, 1);
      expect(core.setCallCount, 1);
    });

    test('setThemeMode rolls back and re-notifies on write error', () async {
      final core = FakeDisplayCore(defaultSettings);
      final controller = DisplaySettingsController(core);
      await controller.load();

      core.throwOnSet = Exception('Disk error');
      int notifyCount = 0;
      controller.addListener(() => notifyCount++);

      await controller.setThemeMode(ThemeMode.light);

      expect(controller.themeMode, ThemeMode.system);
      expect(core._stored.themeMode, 'system');
      expect(notifyCount, 2); // 1 for optimistic update + 1 for rollback
    });

    test('setting same themeMode is a no-op', () async {
      final core = FakeDisplayCore(defaultSettings);
      final controller = DisplaySettingsController(core);
      await controller.load();

      int notifyCount = 0;
      controller.addListener(() => notifyCount++);

      await controller.setThemeMode(ThemeMode.system);

      expect(notifyCount, 0);
      expect(core.setCallCount, 0);
    });

    test('setLocale persists the selected application locale', () async {
      final core = FakeDisplayCore(defaultSettings);
      final controller = DisplaySettingsController(core);
      await controller.load();

      await controller.setLocale('zh_Hans');

      expect(controller.settings.locale, 'zh_Hans');
      expect(controller.locale?.languageCode, 'zh');
      expect(core._stored.locale, 'zh_Hans');

      await controller.setLocale('system');
      expect(controller.locale, isNull);
      expect(core._stored.locale, 'system');
    });

    test('failed write rollback does not clobber a concurrent update', () async {
      final core = FakeDisplayCore(defaultSettings);
      final controller = DisplaySettingsController(core);
      await controller.load();

      // A: starts first, its write fails. (codeBlockWrap default is false,
      // so flipping to true is a real change.)
      core.failNextWrites = 1;
      final a = controller.setCodeBlockWrap(true);
      // B: starts while A's write is still in flight, its write succeeds.
      final b = controller.setMarkdownUser(false);

      await a;
      await b;

      // A's change rolled back...
      expect(controller.settings.codeBlockWrap, isFalse);
      // ...but B's optimistic change must survive in memory (it is persisted).
      expect(controller.settings.markdownUser, isFalse);
      expect(core._stored.markdownUser, isFalse);
      expect(core._stored.codeBlockWrap, isFalse);
    });
  });

  group('DisplaySettings UI', () {
    testWidgets('DisplaySettingsPage renders Theme segment and switches mode', (
      tester,
    ) async {
      final core = FakeDisplayCore(defaultSettings);
      final controller = DisplaySettingsController(core);
      await controller.load();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: DisplaySettingsPage(controller: controller),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Display'), findsOneWidget);
      expect(find.text('Follow system'), findsOneWidget);
      expect(find.text('Simplified Chinese'), findsOneWidget);
      expect(find.text('English'), findsOneWidget);
      expect(find.text('COLOR MODE'), findsOneWidget);
      expect(find.text('Auto'), findsOneWidget);
      expect(find.text('Light'), findsOneWidget);
      expect(find.text('Dark'), findsOneWidget);

      // Tap Dark
      await tester.tap(find.text('Dark'));
      await tester.pumpAndSettle();

      expect(controller.themeMode, ThemeMode.dark);
      expect(core._stored.themeMode, 'dark');

      await tester.tap(find.text('Simplified Chinese'));
      await tester.pumpAndSettle();
      expect(controller.settings.locale, 'zh_Hans');
      expect(core._stored.locale, 'zh_Hans');
    });

    testWidgets('SettingsPage navigates to DisplaySettingsPage on tap', (
      tester,
    ) async {
      final core = FakeDisplayCore(defaultSettings);
      final controller = DisplaySettingsController(core);
      await controller.load();
      final credentialStore = ProviderProfileCredentialStore();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: SettingsPage(
            core: core,
            credentialStore: credentialStore,
            displaySettings: controller,
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('DISPLAY & APPEARANCE'), findsOneWidget);
      expect(find.text('Color mode and rendering preferences'), findsOneWidget);

      await tester.tap(find.text('Display'));
      await tester.pumpAndSettle();

      expect(find.byType(DisplaySettingsPage), findsOneWidget);
    });

    testWidgets('external settings change syncs threshold field safely', (
      tester,
    ) async {
      final core = FakeDisplayCore(defaultSettings);
      final controller = DisplaySettingsController(core);
      await controller.load();

      final exceptions = <FlutterErrorDetails>[];
      final previousOnError = FlutterError.onError;
      FlutterError.onError = exceptions.add;
      try {
        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: DisplaySettingsPage(controller: controller),
          ),
        );
        await tester.pumpAndSettle();

        // External change while the page is open and the field is unfocused
        // (e.g. rollback after a failed write elsewhere).
        await controller.setAutoCollapseCodeBlockLines(7);
        await tester.pumpAndSettle();

        final field = find.byType(TextField);
        expect(field, findsOneWidget);
        expect(
          (field.evaluate().single.widget as TextField).controller?.text,
          '7',
        );

        // Framework contract: setting the controller text from within an
        // ancestor builder only marks descendants dirty (legal same-frame
        // rebuild); this guards against regressions raising build-phase
        // exceptions or dropping the sync.
        expect(
          exceptions.where(
            (e) =>
                e.toString().contains('markNeedsBuild') ||
                e.toString().contains('called during build'),
          ),
          isEmpty,
        );
      } finally {
        FlutterError.onError = previousOnError;
      }
    });
  });
}
