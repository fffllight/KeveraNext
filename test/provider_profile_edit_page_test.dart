import 'dart:async';

import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profile_edit_page.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/api/providers.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

const supplier = SupplierView(
  id: 'provider',
  config: SupplierInput(
    displayName: 'Gateway',
    kind: 'openai_compatible',
    baseUrl: 'https://example.com/v1',
    allowInsecureHttp: false,
    customBody: '{}',
  ),
);

Widget _zhApp({required Widget home, TransitionBuilder? builder}) =>
    MaterialApp(
      theme: KeveraTheme.light(),
      darkTheme: KeveraTheme.dark(),
      locale: const Locale('zh'),
      localizationsDelegates: AppLocalizations.localizationsDelegates,
      supportedLocales: AppLocalizations.supportedLocales,
      builder: builder,
      home: home,
    );

class EditorCore implements KeveraCore {
  bool failSave = false;
  int saves = 0;
  final deleted = <String>[];
  ModelInput? tested;
  final models = <ModelView>[];
  final suppliers = <SupplierView>[supplier];
  final testedModels = <String>[];
  Completer<ProviderTestResult>? pendingTest;
  String? activated;
  @override
  Future<List<SupplierView>> listSuppliers() async => suppliers;
  @override
  Future<List<ModelView>> addDiscoveredModels({
    required String providerId,
    required List<ModelInput> inputs,
    required List<RequestHeader> headers,
  }) async {
    return [
      for (final input in inputs)
        await saveModel(providerId: providerId, input: input, headers: headers),
    ];
  }

  @override
  Future<ProviderSummaryView> activateModel({
    required String credentialTarget,
    required String id,
    required String apiKey,
    required List<RequestHeader> headers,
  }) async {
    activated = id;
    return const ProviderSummaryView(
      kind: ProviderKindView.openAiCompatible,
      model: 'upstream',
    );
  }

  @override
  Future<void> cancelModelTest({required String id}) async {
    pendingTest?.complete(
      const ProviderTestResult(
        ok: false,
        latencyMs: 1,
        code: 'model_test_cancelled',
      ),
    );
    pendingTest = null;
  }

  @override
  Future<SupplierView> saveSupplier({
    String? id,
    required SupplierInput input,
    String? apiKey,
    required List<RequestHeader> headers,
  }) async {
    saves++;
    if (failSave) throw StateError('save failed');
    final saved = SupplierView(id: id ?? 'created', config: input);
    suppliers.removeWhere((p) => p.id == saved.id);
    suppliers.add(saved);
    return saved;
  }

  @override
  Future<List<ModelView>> listModels({String? providerId}) async => models;
  @override
  Future<List<DiscoveredModel>> discoverModels({
    required SupplierInput input,
    required String apiKey,
    required List<RequestHeader> headers,
  }) async => const [
    DiscoveredModel(id: 'upstream-one', displayName: 'First model'),
    DiscoveredModel(id: 'upstream-two', displayName: 'Second model'),
  ];
  @override
  Future<ModelView> saveModel({
    required String providerId,
    String? id,
    required ModelInput input,
    String? apiKey,
    required List<RequestHeader> headers,
  }) async {
    final model = ModelView(
      id: id ?? 'new-model-${models.length}',
      providerId: providerId,
      config: input,
      isActive: false,
    );
    models.add(model);
    return model;
  }

  @override
  Future<void> deleteSupplier({required String id}) async {
    deleted.add(id);
  }

  @override
  Future<ProviderTestResult> testModel({
    String? testId,
    required SupplierInput provider,
    required ModelInput model,
    required String apiKey,
    required List<RequestHeader> headers,
  }) async {
    tested = model;
    testedModels.add(model.model);
    if (pendingTest != null) return pendingTest!.future;
    return const ProviderTestResult(
      ok: true,
      latencyMs: 5,
      code: 'connection_successful',
    );
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class FailingCredentials extends ProviderProfileCredentialStore {
  FailingCredentials({this.failRead = false, this.failWrite = false});
  final bool failRead, failWrite;
  @override
  Future<String?> readApiKey(String id, {required String target}) async {
    if (failRead) throw StateError('read failed');
    return super.readApiKey(id, target: target);
  }

  @override
  Future<void> writeApiKey(
    String id,
    String key, {
    required String target,
  }) async {
    if (failWrite) throw StateError('write failed');
    return super.writeApiKey(id, key, target: target);
  }
}

void main() {
  setUp(() => FlutterSecureStorage.setMockInitialValues({}));
  testWidgets('credential read failure blocks saving and offers retry', (
    tester,
  ) async {
    final core = EditorCore();
    await tester.pumpWidget(
      _zhApp(
        home: ProviderProfileEditPage(
          core: core,
          credentialStore: FailingCredentials(failRead: true),
          supplier: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('无法读取安全凭据，请重试。'), findsOneWidget);
    expect(find.text('重试'), findsOneWidget);
    await tester.tap(find.text('保存'));
    await tester.pump();
    expect(core.saves, 0);
  });
  testWidgets('failed provider update restores key and secure headers', (
    tester,
  ) async {
    final core = EditorCore()..failSave = true;
    final credentials = ProviderProfileCredentialStore();
    final target = ProviderProfileCredentialStore.supplierTarget(
      supplier.config,
    );
    await credentials.writeApiKey(supplier.id, 'original', target: target);
    await credentials.writeHeaders(
      'provider.${supplier.id}',
      target,
      '{"x-test":"original"}',
    );
    await tester.pumpWidget(
      _zhApp(
        home: ProviderProfileEditPage(
          core: core,
          credentialStore: credentials,
          supplier: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(
      find.descendant(
        of: find.widgetWithText(KeTextField, 'API 密钥'),
        matching: find.byType(TextField),
      ),
      'changed',
    );
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(core.saves, 1);
    expect(
      await credentials.readApiKey(supplier.id, target: target),
      'original',
    );
    expect(
      await credentials.readHeaders('provider.${supplier.id}', target),
      '{"x-test":"original"}',
    );
  });
  testWidgets('new supplier is rolled back if credential storage fails', (
    tester,
  ) async {
    final core = EditorCore();
    await tester.pumpWidget(
      _zhApp(
        home: ProviderProfileEditPage(
          core: core,
          credentialStore: FailingCredentials(failWrite: true),
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(
      find.descendant(
        of: find.widgetWithText(KeTextField, '供应商名称'),
        matching: find.byType(TextField),
      ),
      'Gateway',
    );
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(core.deleted, ['created']);
  });
  testWidgets('model connection test uses unsaved model and protocol', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(900, 1800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final core = EditorCore();
    await tester.pumpWidget(
      _zhApp(
        home: ModelEditPage(
          core: core,
          credentials: ProviderProfileCredentialStore(),
          provider: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(
      find.descendant(
        of: find.widgetWithText(KeTextField, '显示名称'),
        matching: find.byType(TextField),
      ),
      'Draft',
    );
    await tester.enterText(
      find.descendant(
        of: find.widgetWithText(KeTextField, '模型 ID'),
        matching: find.byType(TextField),
      ),
      'draft-model',
    );
    await tester.ensureVisible(find.text('测试连接'));
    await tester.tap(find.text('测试连接'));
    await tester.pumpAndSettle();
    expect(core.tested?.model, 'draft-model');
    expect(core.tested?.protocol, 'openai_compatible');
    expect(core.saves, 0);
  });
  testWidgets('discovered models are saved only after explicit selection', (
    tester,
  ) async {
    final core = EditorCore();
    await tester.pumpWidget(
      _zhApp(
        home: ProviderModelsPage(
          core: core,
          credentials: ProviderProfileCredentialStore(),
          provider: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('获取模型'));
    await tester.pumpAndSettle();
    expect(core.models, isEmpty);
    await tester.tap(find.widgetWithText(KeCheckboxRow, 'Second model'));
    await tester.pump();
    await tester.tap(find.text('添加所选'));
    await tester.pumpAndSettle();
    expect(core.models.single.config.model, 'upstream-two');
    expect(core.models.single.providerId, supplier.id);
    expect(find.text('Second model'), findsOneWidget);
  });
  testWidgets(
    'discovery selects filtered results and excludes existing models',
    (tester) async {
      final core = EditorCore();
      await core.saveModel(
        providerId: supplier.id,
        input: defaultModel('openai_compatible', 'upstream-one', 'First model'),
        headers: [],
      );
      await tester.pumpWidget(
        _zhApp(
          home: ProviderModelsPage(
            core: core,
            credentials: ProviderProfileCredentialStore(),
            provider: supplier,
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('获取模型'));
      await tester.pumpAndSettle();
      final dialog = find.byType(KeDialog);
      await tester.enterText(
        find.descendant(of: dialog, matching: find.byType(TextField)),
        'Second',
      );
      await tester.tap(find.text('全选当前结果'));
      await tester.pump();
      expect(find.text('已选择 1 个'), findsOneWidget);
      await tester.tap(find.text('添加所选'));
      await tester.pumpAndSettle();
      expect(core.models.map((m) => m.config.model), [
        'upstream-one',
        'upstream-two',
      ]);
    },
  );

  testWidgets('batch test cancellation stops before the next model', (
    tester,
  ) async {
    final core = EditorCore()..pendingTest = Completer<ProviderTestResult>();
    for (final id in ['one', 'two']) {
      await core.saveModel(
        providerId: supplier.id,
        input: defaultModel('openai_compatible', id, id),
        headers: [],
      );
    }
    await tester.pumpWidget(
      _zhApp(
        home: ProviderModelsPage(
          core: core,
          credentials: ProviderProfileCredentialStore(),
          provider: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byType(KeCheckbox), findsNothing);
    await tester.tap(find.text('批量管理'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('全选当前结果'));
    await tester.pump();
    await tester.tap(find.text('测试'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(core.testedModels, ['one']);
    await tester.tap(find.text('取消测试'));
    await tester.pumpAndSettle();
    expect(core.testedModels, ['one']);
    expect(find.text('已取消'), findsOneWidget);
    expect(find.text('取消测试'), findsNothing);
  });

  testWidgets(
    'supplier search matches model IDs and narrow layout remains usable',
    (tester) async {
      tester.view.physicalSize = const Size(360, 800);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      final core = EditorCore();
      await core.saveModel(
        providerId: supplier.id,
        input: defaultModel('openai_compatible', 'needle-model', 'Custom'),
        headers: [],
      );
      await tester.pumpWidget(
        _zhApp(
          home: ProviderProfilesPage(
            core: core,
            credentialStore: ProviderProfileCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField), 'needle');
      await tester.pumpAndSettle();
      expect(find.text('Gateway'), findsOneWidget);
      await tester.tap(find.text('Gateway'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.tap(find.byTooltip('模型操作'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('设为默认模型'));
      await tester.pumpAndSettle();
      expect(core.activated, core.models.single.id);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('quick start sets protocol and secrets can be revealed', (
    tester,
  ) async {
    await tester.pumpWidget(
      _zhApp(
        home: ProviderProfileEditPage(
          core: EditorCore(),
          credentialStore: ProviderProfileCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(KeChip, 'Google Gemini'));
    await tester.pump();
    expect(
      tester
          .widget<TextField>(
            find.descendant(
              of: find.widgetWithText(KeTextField, '供应商名称'),
              matching: find.byType(TextField),
            ),
          )
          .controller!
          .text,
      'Google Gemini',
    );
    final keyField = find.descendant(
      of: find.widgetWithText(KeTextField, 'API 密钥'),
      matching: find.byType(TextField),
    );
    await tester.ensureVisible(keyField);
    expect(tester.widget<TextField>(keyField).obscureText, isTrue);
    await tester.tap(find.byTooltip('显示密钥'));
    await tester.pump();
    expect(tester.widget<TextField>(keyField).obscureText, isFalse);
  });
  testWidgets('saving a new supplier opens its model manager', (tester) async {
    final core = EditorCore();
    await tester.pumpWidget(
      _zhApp(
        home: ProviderProfilesPage(
          core: core,
          credentialStore: ProviderProfileCredentialStore(),
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('添加供应商'));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.descendant(
        of: find.widgetWithText(KeTextField, '供应商名称'),
        matching: find.byType(TextField),
      ),
      'My provider',
    );
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(core.saves, 1);
    expect(find.byType(ProviderModelsPage), findsOneWidget);
    expect(find.text('My provider'), findsOneWidget);
  });

  testWidgets('single system switch defaults off and persists per model', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(900, 1800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final core = EditorCore();
    await tester.pumpWidget(
      _zhApp(
        home: ModelEditPage(
          core: core,
          credentials: ProviderProfileCredentialStore(),
          provider: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(
      find.descendant(
        of: find.widgetWithText(KeTextField, '模型 ID'),
        matching: find.byType(TextField),
      ),
      'qwen-local',
    );
    final toggle = find.widgetWithText(KeSwitchRow, 'Qwen 模板兼容（单 System）');
    await tester.ensureVisible(toggle);
    expect(
      tester
          .widget<CupertinoSwitch>(
            find.descendant(of: toggle, matching: find.byType(CupertinoSwitch)),
          )
          .value,
      isFalse,
    );
    await tester.tap(toggle);
    await tester.pumpAndSettle();
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(core.models.single.config.singleSystemMessage, isTrue);
  });

  testWidgets('single system switch is hidden for other protocols', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(900, 1800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await tester.pumpWidget(
      _zhApp(
        home: ModelEditPage(
          core: EditorCore(),
          credentials: ProviderProfileCredentialStore(),
          provider: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(
      find.widgetWithText(KeSwitchRow, 'Qwen 模板兼容（单 System）'),
      findsOneWidget,
    );
    await tester.tap(find.text('OpenAI Chat Completions'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('OpenAI Responses').last);
    await tester.pumpAndSettle();
    expect(
      find.widgetWithText(KeSwitchRow, 'Qwen 模板兼容（单 System）'),
      findsNothing,
    );
  });

  testWidgets('model editor fits narrow screens with enlarged text', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(360, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await tester.pumpWidget(
      _zhApp(
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(1.3)),
          child: child!,
        ),
        home: ModelEditPage(
          core: EditorCore(),
          credentials: ProviderProfileCredentialStore(),
          provider: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    await tester.scrollUntilVisible(
      find.text('模型能力'),
      200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.tap(find.text('模型能力'));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  });
}
