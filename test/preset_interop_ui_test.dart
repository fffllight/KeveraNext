import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/prompt_settings_page.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/src/rust/api/interop.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'character_card_interop_ui_test.dart' as support;

class PresetCore extends support.FakeInteropCore {
  PresetCore({this.canImport = true, bool hasPreset = false})
    : imports = hasPreset ? 1 : 0;

  final bool canImport;
  bool? appliedSampling;
  int imports;
  Completer<void>? listReady;
  Completer<void>? exportReady;
  PromptModuleEditInput? edit;

  PromptPresetView preset = const PromptPresetView(
    id: 'preset',
    name: 'Imported preset',
    systemPrompt: '',
    scenario: '',
    exampleDialogue: [],
    customModules: [
      CustomPromptModuleView(
        id: 'module',
        name: 'Depth prompt',
        content: 'Original content',
        enabled: true,
        order: 0,
        role: PromptModuleRoleView.system,
        placement: PromptModulePlacementView.inChat,
        injectionDepth: 4,
        triggers: [],
        interop: PromptInteropView(
          identifier: 'external-id',
          marker: false,
          extension_: false,
          injectionOrder: 1000000000000000000,
          generationTriggers: ['continue'],
          forbidOverrides: true,
        ),
      ),
    ],
    layout: [
      PromptLayoutEntryView(
        entryKind: LayoutEntryKindView.module,
        entryId: 'module',
        position: 0,
        enabled: true,
      ),
    ],
    isDefault: false,
    createdAtMs: 0,
    updatedAtMs: 0,
  );

  @override
  Future<ImportPreviewView> previewPromptPresetImport({
    required List<int> bytes,
    required String fileName,
  }) async {
    previewReady.complete();
    return ImportPreviewView(
      name: 'Imported preset',
      contentCount: 250,
      orderedCount: 249,
      enabledCount: 40,
      warnings: [
        InteropWarningView(
          code: canImport
              ? 'interop_unsupported_macro'
              : 'preset_order_unresolved',
          context: canImport ? 'setvar' : '100001',
        ),
      ],
      canImport: canImport,
      samplingParameters: const ['temperature: 0.6'],
    );
  }

  @override
  Future<PromptPresetView> importPromptPreset({
    required List<int> bytes,
    required String fileName,
    required bool applySampling,
  }) async {
    imports++;
    appliedSampling = applySampling;
    return preset;
  }

  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async {
    if (imports == 0) return [];
    listReady?.complete();
    return const [
      PromptPresetSummaryView(
        id: 'preset',
        name: 'Imported preset',
        isDefault: false,
        updatedAtMs: 0,
      ),
    ];
  }

  @override
  Future<PromptPresetView?> getPromptPreset({required String id}) async =>
      preset;

  @override
  Future<bool> presetSamplingEnabled({required String id}) async => false;

  @override
  Future<PromptPresetView> updatePromptModuleInterop({
    required String presetId,
    required String moduleId,
    required PromptModuleEditInput input,
  }) async {
    edit = input;
    return preset;
  }

  @override
  Future<List<InteropWarningView>> previewPromptPresetExport({
    required String id,
  }) async => const [];

  @override
  Future<void> exportPromptPreset({
    required String id,
    required String destPath,
  }) async {
    exportCalled = true;
    File(destPath).writeAsStringSync('{}');
    exportReady?.complete();
  }
}

Future<void> openImportPreview(
  WidgetTester tester,
  PresetCore core,
  support.FakeInteropBridge bridge,
) async {
  await tester.pumpWidget(
    MaterialApp(
      home: RpLibraryPage(core: core, documentBridge: bridge, initialTab: 2),
    ),
  );
  await tester.pumpAndSettle();
  await tester.runAsync(() async {
    core.previewReady = Completer<void>();
    core.listReady = Completer<void>();
    tester
        .widget<KeMenuButton<String>>(
          find.byKey(const ValueKey('rp_library_overflow_menu')),
        )
        .onSelected!('import_preset');
    await core.previewReady.future.timeout(const Duration(seconds: 5));
  });
  await tester.pumpAndSettle();
}

void main() {
  late Directory temp;

  setUp(() => temp = Directory.systemTemp.createTempSync('preset_ui_'));
  tearDown(() => temp.deleteSync(recursive: true));

  testWidgets(
    'preset library previews counts and warnings before optional sampling import',
    (tester) async {
      final file = File('${temp.path}/preset.json')..writeAsStringSync('{}');
      final core = PresetCore();
      final bridge = support.FakeInteropBridge(openDocumentResult: file.path);
      await openImportPreview(tester, core, bridge);

      expect(core.imports, 0);
      expect(find.text('Content entries: 250'), findsOneWidget);
      expect(find.text('Ordered entries: 249; enabled: 40'), findsOneWidget);
      await tester.tap(find.text('Apply preset sampling parameters'));
      await tester.pumpAndSettle();
      await tester.tap(find.widgetWithText(KeButton, 'Confirm import'));
      await tester.runAsync(() async {
        await bridge.importCleanup.future.timeout(const Duration(seconds: 5));
        await core.listReady!.future.timeout(const Duration(seconds: 5));
      });
      await tester.pumpAndSettle();

      expect(core.imports, 1);
      expect(core.appliedSampling, true);
      expect(find.text('Imported preset'), findsOneWidget);
      expect(bridge.deletedPaths, [file.path]);
    },
  );

  testWidgets(
    'ambiguous global order disables confirmation and cancellation imports nothing',
    (tester) async {
      final file = File('${temp.path}/bad.json')..writeAsStringSync('{}');
      final core = PresetCore(canImport: false);
      final bridge = support.FakeInteropBridge(openDocumentResult: file.path);
      await openImportPreview(tester, core, bridge);

      final confirm = tester.widget<KeButton>(
        find.widgetWithText(KeButton, 'Confirm import'),
      );
      expect(confirm.onPressed, isNull);
      await tester.tap(find.widgetWithText(KeButton, 'Cancel'));
      await tester.runAsync(
        () => bridge.importCleanup.future.timeout(const Duration(seconds: 5)),
      );
      await tester.pumpAndSettle();

      expect(core.imports, 0);
      expect(bridge.deletedPaths, [file.path]);
    },
  );

  testWidgets(
    'imported prompt editor retains order, generation triggers and override policy',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(393, 852);
      addTearDown(tester.view.reset);
      final core = PresetCore(hasPreset: true);
      await tester.pumpWidget(
        MaterialApp(
          home: PromptPresetEditorPage(core: core, presetId: 'preset'),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.text('Depth prompt'));
      await tester.pumpAndSettle();

      final fields = tester
          .widgetList<KeTextField>(find.byType(KeTextField))
          .toList();
      expect(
        fields.any((field) => field.controller?.text == '1000000000000000000'),
        isTrue,
      );
      expect(
        fields.any((field) => field.controller?.text == 'continue'),
        isTrue,
      );
      await tester.tap(
        find.descendant(
          of: find.byType(KeDialog),
          matching: find.widgetWithText(KeButton, 'Save'),
        ),
      );
      await tester.pumpAndSettle();

      expect(core.edit?.injectionOrder, 1000000000000000000);
      expect(core.edit?.generationTriggers, ['continue']);
      expect(core.edit?.keywordTriggers, isEmpty);
      expect(core.edit?.forbidOverrides, true);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('preset library exports through the selected document provider', (
    tester,
  ) async {
    final core = PresetCore(hasPreset: true);
    final bridge = support.FakeInteropBridge();
    await tester.pumpWidget(
      MaterialApp(
        home: RpLibraryPage(core: core, documentBridge: bridge, initialTab: 2),
      ),
    );
    await tester.pumpAndSettle();
    await tester.runAsync(() async {
      core.exportReady = Completer<void>();
      tester
          .widget<KeMenuButton<String>>(
            find.byKey(const ValueKey('preset_popup_preset')),
          )
          .onSelected!('export');
      await core.exportReady!.future.timeout(const Duration(seconds: 5));
    });
    await tester.pumpAndSettle();

    expect(core.exportCalled, isTrue);
    expect(bridge.lastSavedSuggestedName, 'Imported preset.json');
    expect(bridge.lastSavedMimeType, 'application/json');
  });
}
