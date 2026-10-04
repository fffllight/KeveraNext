import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/prompt_settings_page.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class MockKeveraCore implements KeveraCore {
  MockKeveraCore({this.conversations = const [], this.presets = const []});

  final List<ConversationView> conversations;
  final List<PromptPresetSummaryView> presets;

  @override
  Future<List<ConversationView>> listConversations() async => conversations;

  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async => presets;

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  testWidgets(
    'PromptSettingsPage shows error when conversation does not exist without fallback',
    (tester) async {
      final core = MockKeveraCore(
        conversations: [
          const ConversationView(
            id: 'other-conv',
            title: 'Other Conversation',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'other-preset',
          ),
        ],
        presets: [
          const PromptPresetSummaryView(
            id: 'default-preset',
            name: 'Default',
            isDefault: true,
            updatedAtMs: 0,
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          home: PromptSettingsPage(
            core: core,
            conversationId: 'missing-conv',
            currentUserInput: '',
          ),
        ),
      );

      await tester.pumpAndSettle();

      expect(find.text('Conversation no longer exists.'), findsOneWidget);
      expect(find.text('Prompt Settings'), findsOneWidget);
      // Ensure it did NOT fall back to other-preset or default-preset editor
      expect(find.text('System Prompt'), findsNothing);
    },
  );

  testWidgets(
    'PromptPresetEditorPage renders layout cards and opens edit dialog on tap',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(393, 852);
      addTearDown(tester.view.reset);
      final samplePreset = PromptPresetView(
        id: 'preset-1',
        name: 'Fantasy RP',
        systemPrompt: 'You are a wise mage.',
        scenario: 'A dusty library.',
        exampleDialogue: const [
          ExampleDialogueTurnView(
            role: ExampleDialogueRoleView.user,
            content: 'Hello traveler',
          ),
        ],
        customModules: const [
          CustomPromptModuleView(
            id: 'mod-1',
            name: 'Spellbook Lore',
            content: 'Contains ancient spells.',
            enabled: true,
            order: 0,
            role: PromptModuleRoleView.assistant,
            placement: PromptModulePlacementView.inChat,
            injectionDepth: 2,
            triggers: ['fireball', 'teleport'],
          ),
        ],
        layout: const [
          PromptLayoutEntryView(
            entryKind: LayoutEntryKindView.anchor,
            entryId: 'system',
            position: 0,
            enabled: true,
          ),
          PromptLayoutEntryView(
            entryKind: LayoutEntryKindView.anchor,
            entryId: 'scenario',
            position: 1,
            enabled: true,
          ),
          PromptLayoutEntryView(
            entryKind: LayoutEntryKindView.module,
            entryId: 'mod-1',
            position: 2,
            enabled: true,
          ),
          PromptLayoutEntryView(
            entryKind: LayoutEntryKindView.anchor,
            entryId: 'chat_history',
            position: 3,
            enabled: true,
          ),
        ],
        isDefault: false,
        createdAtMs: 0,
        updatedAtMs: 0,
      );

      final core = _MockEditorCore(preset: samplePreset);

      await tester.pumpWidget(
        MaterialApp(
          home: PromptPresetEditorPage(core: core, presetId: 'preset-1'),
        ),
      );

      await tester.pumpAndSettle();

      // 验证预设名称
      expect(find.text('Edit Preset: Fantasy RP'), findsOneWidget);

      // 验证卡片与标签
      expect(find.text('System Prompt'), findsOneWidget);
      expect(find.text('Scenario'), findsOneWidget);
      expect(find.text('Spellbook Lore'), findsOneWidget);
      expect(find.text('Chat History'), findsOneWidget);

      // 必需锚点（system / chat_history）显示锁图标而非开关；
      // 其余锚点（scenario）与模块保留开关
      expect(find.byIcon(Icons.lock_outline), findsNWidgets(2));
      expect(find.byType(KeSwitch), findsNWidgets(2));

      // 验证 Module 的徽标：Assistant, In-Chat, Triggers
      expect(find.text('assistant'), findsOneWidget);
      expect(find.text('In-Chat (D=2)'), findsOneWidget);
      expect(find.text('Triggers (2)'), findsOneWidget);

      // 点击 System Prompt 卡片，打开多行文本弹窗
      await tester.tap(find.text('System Prompt'));
      await tester.pumpAndSettle();

      expect(find.byType(KeDialog), findsOneWidget);
      expect(find.widgetWithText(KeDialog, 'System Prompt'), findsOneWidget);
      expect(
        find.descendant(
          of: find.byType(KeDialog),
          matching: find.byType(TextField),
        ),
        findsOneWidget,
      );

      // 点击 Cancel 关闭弹窗
      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
      expect(find.byType(KeDialog), findsNothing);

      // 点击 Add Custom Prompt 按钮，打开新增自定义提示词弹窗
      await tester.tap(find.byTooltip('Add custom prompt'));
      await tester.pumpAndSettle();

      expect(find.text('Add custom prompt'), findsOneWidget);
      expect(find.text('Placement'), findsOneWidget);
      expect(find.text('Trigger words (optional)'), findsOneWidget);

      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
    },
  );

  testWidgets('Layout updates preserve unsaved preset field drafts', (
    tester,
  ) async {
    final preset = PromptPresetView(
      id: 'preset-1',
      name: 'Saved name',
      systemPrompt: 'System',
      scenario: 'Scenario',
      exampleDialogue: const [],
      customModules: const [],
      layout: const [
        PromptLayoutEntryView(
          entryKind: LayoutEntryKindView.anchor,
          entryId: 'system',
          position: 0,
          enabled: true,
        ),
        PromptLayoutEntryView(
          entryKind: LayoutEntryKindView.anchor,
          entryId: 'scenario',
          position: 1,
          enabled: true,
        ),
        PromptLayoutEntryView(
          entryKind: LayoutEntryKindView.anchor,
          entryId: 'chat_history',
          position: 2,
          enabled: true,
        ),
      ],
      isDefault: false,
      createdAtMs: 0,
      updatedAtMs: 0,
    );
    final core = _MockEditorCore(preset: preset);

    await tester.pumpWidget(
      MaterialApp(
        home: PromptPresetEditorPage(core: core, presetId: 'preset-1'),
      ),
    );
    await tester.pumpAndSettle();

    final nameField = find.byWidgetPredicate(
      (widget) => widget is KeTextField && widget.label == 'Preset name',
    );
    await tester.enterText(nameField, 'Unsaved name');
    await tester.tap(find.byType(KeSwitch).first);
    await tester.pumpAndSettle();

    expect(find.text('Unsaved name'), findsOneWidget);
  });
}

class _MockEditorCore implements KeveraCore {
  _MockEditorCore({required this.preset});

  PromptPresetView preset;

  @override
  Future<PromptPresetView?> getPromptPreset({required String id}) async =>
      preset;

  @override
  Future<bool> presetSamplingEnabled({required String id}) async => false;

  @override
  Future<PromptPresetView> updatePromptPreset({
    required String id,
    required PromptPresetInput input,
  }) async => preset;

  @override
  Future<PromptPresetView> toggleLayoutEntry({
    required String presetId,
    required LayoutEntryKindView entryKind,
    required String entryId,
    required bool enabled,
  }) async => preset;

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}
