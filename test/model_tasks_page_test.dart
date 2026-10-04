import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/settings/model_tasks_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/settings_icon.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/model_tasks.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/frb_generated.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

class _Api implements RustLibApi {
  @override
  Future<String> crateApiModelTasksDefaultTaskPrompt({
    required ModelTask task,
  }) async => 'Preset ${task.name}';
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _Core implements KeveraCore {
  bool summaryEnabled = false;
  @override
  Future<bool> getContextSummaryEnabled() async => summaryEnabled;
  @override
  Future<void> setContextSummaryEnabled({required bool enabled}) async {
    summaryEnabled = enabled;
  }

  final settings = {
    for (final task in ModelTask.values)
      task: ModelTaskSettings(task: task, prompt: 'Custom ${task.name}'),
  };
  @override
  Future<ModelTaskSettings> getModelTaskSettings({
    required ModelTask task,
  }) async => settings[task]!;
  @override
  Future<void> saveModelTaskSettings({
    required ModelTaskSettings settings,
  }) async {
    this.settings[settings.task] = settings;
  }

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => const [
    ProviderProfileView(
      id: 'model',
      displayName: 'Test Model',
      kind: ProviderKindView.openAiCompatible,
      baseUrl: 'https://example.com',
      model: 'upstream',
      allowInsecureHttp: false,
      isActive: false,
      position: 0,
      createdAtMs: 0,
      updatedAtMs: 0,
      useResponsesApi: false,
    ),
  ];
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  testWidgets('all task selectors and editable preset prompts are reachable', (
    tester,
  ) async {
    RustLib.initMock(api: _Api());
    final core = _Core();
    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('zh'),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: const [Locale('en'), Locale('zh')],
        theme: KeveraTheme.light(),
        home: ModelTasksPage(
          core: core,
          credentialStore: ProviderProfileCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();
    for (final row in tester.widgetList<KeListRow>(find.byType(KeListRow))) {
      expect(row.leading, isA<SettingsIcon>());
    }
    expect(find.byIcon(LucideIcons.bot), findsWidgets);
    expect(find.byIcon(LucideIcons.filePenLine), findsWidgets);
    expect(find.text('全局默认聊天模型'), findsOneWidget);
    expect(find.text('标题总结'), findsOneWidget);
    expect(find.text('聊天建议'), findsOneWidget);
    expect(find.text('场景状态（SCENE STATE）'), findsOneWidget);
    await tester.tap(find.text('Prompt').first);
    await tester.pumpAndSettle();
    await tester.tap(find.text('恢复预设'));
    await tester.pump();
    expect(find.text('Preset chat'), findsOneWidget);
    await tester.enterText(find.byType(TextField), 'My new global prompt');
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(core.settings[ModelTask.chat]!.prompt, 'My new global prompt');
    final selector = find.text('选择模型').at(2);
    await tester.ensureVisible(selector);
    await tester.tap(selector);
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField), 'upstream');
    await tester.pump();
    await tester.tap(find.text('Test Model'));
    await tester.pumpAndSettle();
    expect(core.settings[ModelTask.suggestions]!.modelId, 'model');
    expect(core.settings[ModelTask.suggestions]!.prompt, 'Custom suggestions');
    final toggle = find.byType(KeSwitch);
    await tester.ensureVisible(toggle);
    expect(core.summaryEnabled, isFalse);
    expect(find.byIcon(LucideIcons.fileText), findsOneWidget);
    await tester.tap(toggle);
    await tester.pumpAndSettle();
    expect(core.summaryEnabled, isTrue);
    final summaryModel = find.text('选择模型').last;
    await tester.ensureVisible(summaryModel);
    await tester.tap(summaryModel);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Test Model'));
    await tester.pumpAndSettle();
    expect(core.settings[ModelTask.contextSummary]!.modelId, 'model');
  });
}
