import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/display_settings_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/settings_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

class FakeDisplayCore implements KeveraCore {
  FakeDisplayCore(this._stored);

  DisplaySettings _stored;
  Object? throwOnSet;
  Object? throwOnGet;
  int setCallCount = 0;

  @override
  Future<DisplaySettings> getDisplaySettings() async {
    if (throwOnGet != null) throw throwOnGet!;
    return _stored;
  }

  @override
  Future<void> setDisplaySettings({required DisplaySettings settings}) async {
    setCallCount++;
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
  const defaultSettings = DisplaySettings(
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
      expect(find.text('COLOR MODE'), findsOneWidget);
      expect(find.text('Auto'), findsOneWidget);
      expect(find.text('Light'), findsOneWidget);
      expect(find.text('Dark'), findsOneWidget);

      // Tap Dark
      await tester.tap(find.text('Dark'));
      await tester.pumpAndSettle();

      expect(controller.themeMode, ThemeMode.dark);
      expect(core._stored.themeMode, 'dark');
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
  });
}
