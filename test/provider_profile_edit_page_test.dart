import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profile_edit_page.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/providers.dart';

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

class EditorCore implements KeveraCore {
  bool failSave = false;
  int saves = 0;
  final deleted = <String>[];
  ModelInput? tested;
  final models = <ModelView>[];
  @override
  Future<SupplierView> saveSupplier({
    String? id,
    required SupplierInput input,
    String? apiKey,
    required List<RequestHeader> headers,
  }) async {
    saves++;
    if (failSave) throw StateError('save failed');
    return SupplierView(id: id ?? 'created', config: input);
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
      id: id ?? 'new-model',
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
    return const ProviderTestResult(ok: true, latencyMs: 5, message: 'OK');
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
      MaterialApp(
        home: ProviderProfileEditPage(
          core: core,
          credentialStore: FailingCredentials(failRead: true),
          supplier: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Could not load credentials.'), findsOneWidget);
    expect(find.text('Retry'), findsOneWidget);
    await tester.tap(find.text('Save'));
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
      MaterialApp(
        home: ProviderProfileEditPage(
          core: core,
          credentialStore: credentials,
          supplier: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(
      find.widgetWithText(TextField, 'API key'),
      'changed',
    );
    await tester.tap(find.text('Save'));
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
      MaterialApp(
        home: ProviderProfileEditPage(
          core: core,
          credentialStore: FailingCredentials(failWrite: true),
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(
      find.widgetWithText(TextField, 'Provider name'),
      'Gateway',
    );
    await tester.tap(find.text('Save'));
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
      MaterialApp(
        home: ModelEditPage(
          core: core,
          credentials: ProviderProfileCredentialStore(),
          provider: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(
      find.widgetWithText(TextField, 'Display name'),
      'Draft',
    );
    await tester.enterText(
      find.widgetWithText(TextField, 'Upstream model ID'),
      'draft-model',
    );
    await tester.ensureVisible(find.text('Test connection'));
    await tester.tap(find.text('Test connection'));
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
      MaterialApp(
        home: ProviderModelsPage(
          core: core,
          credentials: ProviderProfileCredentialStore(),
          provider: supplier,
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Fetch models'));
    await tester.pumpAndSettle();
    expect(core.models, isEmpty);
    await tester.tap(find.widgetWithText(CheckboxListTile, 'Second model'));
    await tester.tap(find.text('Add selected'));
    await tester.pumpAndSettle();
    expect(core.models.single.config.model, 'upstream-two');
    expect(core.models.single.providerId, supplier.id);
    expect(find.text('Second model'), findsOneWidget);
  });
}
