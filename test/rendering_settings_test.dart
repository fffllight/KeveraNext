import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/widgets/ke_markdown.dart';
import 'package:kevera_next/chat/widgets/reasoning_drawer.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/display_settings_page.dart';
import 'package:kevera_next/settings/display_settings_scope.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/mcp.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import 'helpers/message_bubble_for_testing.dart';

class _FakeCore implements KeveraCore {
  _FakeCore(this.stored);

  DisplaySettings stored;
  int setCallCount = 0;

  @override
  Future<DisplaySettings> getDisplaySettings() async => stored;

  @override
  Future<void> setDisplaySettings({required DisplaySettings settings}) async {
    setCallCount++;
    stored = settings;
  }

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => const [];

  @override
  Future<List<McpServerView>> listMcpServers() async => const [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _StubController extends ChangeNotifier
    implements DisplaySettingsController {
  _StubController(this._settings);

  DisplaySettings _settings;

  @override
  DisplaySettings get settings => _settings;

  @override
  bool get loaded => true;

  @override
  ThemeMode get themeMode => ThemeMode.system;

  @override
  Future<void> load() async {}

  @override
  Future<void> setThemeMode(ThemeMode mode) async {}

  @override
  Future<void> setMarkdownUser(bool v) async {
    _settings = _settings.copyWith(markdownUser: v);
    notifyListeners();
  }

  @override
  Future<void> setMarkdownAssistant(bool v) async {
    _settings = _settings.copyWith(markdownAssistant: v);
    notifyListeners();
  }

  @override
  Future<void> setMarkdownReasoning(bool v) async {
    _settings = _settings.copyWith(markdownReasoning: v);
    notifyListeners();
  }

  @override
  Future<void> setAutoCollapseCodeBlock(bool v) async {
    _settings = _settings.copyWith(autoCollapseCodeBlock: v);
    notifyListeners();
  }

  @override
  Future<void> setAutoCollapseCodeBlockLines(int v) async {
    _settings = _settings.copyWith(autoCollapseCodeBlockLines: v);
    notifyListeners();
  }

  @override
  Future<void> setCodeBlockWrap(bool v) async {
    _settings = _settings.copyWith(codeBlockWrap: v);
    notifyListeners();
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

Widget wrapDisplay(
  Widget child, {
  required DisplaySettings settings,
  DisplaySettingsController? controller,
}) {
  final effectiveController = controller ?? _StubController(settings);
  return MaterialApp(
    theme: KeveraTheme.light(),
    builder: (_, c) => DisplaySettingsScope(
      notifier: effectiveController,
      child: c ?? const SizedBox.shrink(),
    ),
    home: Scaffold(body: child),
  );
}

void main() {
  const baseSettings = DisplaySettings(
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

  group('KeCodeBlock collapse and wrap', () {
    testWidgets('KeCodeBlock collapses long code and toggles expand/collapse', (
      tester,
    ) async {
      const code = 'line1\nline2\nline3\nline4\nline5';
      final settings = baseSettings.copyWith(
        autoCollapseCodeBlock: true,
        autoCollapseCodeBlockLines: 3,
      );

      await tester.pumpWidget(
        wrapDisplay(
          const KeCodeBlock(code: code, language: 'dart'),
          settings: settings,
        ),
      );
      await tester.pumpAndSettle();

      // Lines 1-3 visible, line 4 hidden
      expect(find.textContaining('line1'), findsOneWidget);
      expect(find.textContaining('line3'), findsOneWidget);
      expect(find.textContaining('line4'), findsNothing);
      expect(find.text('Expand 2 more lines'), findsOneWidget);

      // Tap expand
      await tester.tap(find.text('Expand 2 more lines'));
      await tester.pumpAndSettle();

      // All lines visible and toggle shows Collapse
      expect(find.textContaining('line4'), findsOneWidget);
      expect(find.textContaining('line5'), findsOneWidget);
      expect(find.text('Collapse'), findsOneWidget);

      // Tap collapse
      await tester.tap(find.text('Collapse'));
      await tester.pumpAndSettle();

      expect(find.textContaining('line4'), findsNothing);
      expect(find.text('Expand 2 more lines'), findsOneWidget);
    });

    testWidgets('KeCodeBlock does not collapse when line count <= threshold', (
      tester,
    ) async {
      const code = 'line1\nline2\nline3';
      final settings = baseSettings.copyWith(
        autoCollapseCodeBlock: true,
        autoCollapseCodeBlockLines: 3,
      );

      await tester.pumpWidget(
        wrapDisplay(
          const KeCodeBlock(code: code, language: 'dart'),
          settings: settings,
        ),
      );
      await tester.pumpAndSettle();

      expect(find.textContaining('line3'), findsOneWidget);
      expect(find.textContaining('Expand'), findsNothing);
      expect(find.text('Collapse'), findsNothing);
    });

    testWidgets('KeCodeBlock does not collapse when autoCollapse is false', (
      tester,
    ) async {
      const code = 'line1\nline2\nline3\nline4\nline5';
      final settings = baseSettings.copyWith(
        autoCollapseCodeBlock: false,
        autoCollapseCodeBlockLines: 3,
      );

      await tester.pumpWidget(
        wrapDisplay(
          const KeCodeBlock(code: code, language: 'dart'),
          settings: settings,
        ),
      );
      await tester.pumpAndSettle();

      expect(find.textContaining('line5'), findsOneWidget);
      expect(find.textContaining('Expand'), findsNothing);
    });

    testWidgets('KeCodeBlock wrap toggles horizontal SingleChildScrollView', (
      tester,
    ) async {
      const code = 'long line of code that exceeds width';
      final wrapSettings = baseSettings.copyWith(codeBlockWrap: true);

      await tester.pumpWidget(
        wrapDisplay(
          const KeCodeBlock(code: code, language: 'dart'),
          settings: wrapSettings,
        ),
      );
      await tester.pumpAndSettle();

      final horizontalScrollView = find.byWidgetPredicate(
        (widget) =>
            widget is SingleChildScrollView &&
            widget.scrollDirection == Axis.horizontal,
      );
      expect(horizontalScrollView, findsNothing);

      // With wrap disabled, horizontal scroll is used
      final scrollSettings = baseSettings.copyWith(codeBlockWrap: false);
      await tester.pumpWidget(
        wrapDisplay(
          const KeCodeBlock(code: code, language: 'dart'),
          settings: scrollSettings,
        ),
      );
      await tester.pumpAndSettle();

      expect(horizontalScrollView, findsOneWidget);
    });
  });

  group('MessageBubble rendering branch', () {
    testWidgets('User message respects markdownUser setting', (tester) async {
      const text = '**bold user message**';
      final message = MessageView(
        id: 'msg-u1',
        conversationId: 'conv-1',
        role: MessageRoleView.user,
        status: MessageStatusView.complete,
        parts: const [
          MessagePartView(kind: MessagePartKindView.text, text: text),
        ],
        createdAtMs: 0,
      );

      // Markdown off -> SelectableText
      await tester.pumpWidget(
        wrapDisplay(
          MessageBubbleForTesting(message: message),
          settings: baseSettings.copyWith(markdownUser: false),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byType(KeMarkdown), findsNothing);
      expect(find.text(text), findsOneWidget);
      expect(find.byType(SelectableText), findsOneWidget);

      // Markdown on -> KeMarkdown
      await tester.pumpWidget(
        wrapDisplay(
          MessageBubbleForTesting(message: message),
          settings: baseSettings.copyWith(markdownUser: true),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byType(KeMarkdown), findsOneWidget);
    });

    testWidgets('Assistant message respects markdownAssistant setting', (
      tester,
    ) async {
      const text = '**bold assistant reply**';
      final message = MessageView(
        id: 'msg-a1',
        conversationId: 'conv-1',
        role: MessageRoleView.assistant,
        status: MessageStatusView.complete,
        parts: const [
          MessagePartView(kind: MessagePartKindView.text, text: text),
        ],
        createdAtMs: 0,
      );

      // Markdown off -> SelectableText
      await tester.pumpWidget(
        wrapDisplay(
          MessageBubbleForTesting(message: message),
          settings: baseSettings.copyWith(markdownAssistant: false),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byType(KeMarkdown), findsNothing);
      expect(find.text(text), findsOneWidget);
      expect(find.byType(SelectableText), findsOneWidget);

      // Markdown on -> KeMarkdown
      await tester.pumpWidget(
        wrapDisplay(
          MessageBubbleForTesting(message: message),
          settings: baseSettings.copyWith(markdownAssistant: true),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byType(KeMarkdown), findsOneWidget);
    });
  });

  group('ReasoningDrawer rendering branch', () {
    testWidgets('ReasoningDrawer respects markdownReasoning setting', (
      tester,
    ) async {
      const text = '**thinking process**';

      // Markdown off -> SelectableText
      await tester.pumpWidget(
        wrapDisplay(
          const ReasoningDrawer(text: text, isLive: false),
          settings: baseSettings.copyWith(markdownReasoning: false),
        ),
      );
      await tester.pumpAndSettle();

      // Tap to expand drawer
      await tester.tap(find.text('Thought process'));
      await tester.pumpAndSettle();

      expect(find.byType(KeMarkdown), findsNothing);
      expect(find.text(text), findsOneWidget);
      expect(find.byType(SelectableText), findsOneWidget);

      // Markdown on -> KeMarkdown
      await tester.pumpWidget(
        wrapDisplay(
          const ReasoningDrawer(text: text, isLive: false),
          settings: baseSettings.copyWith(markdownReasoning: true),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byType(KeMarkdown), findsOneWidget);
    });
  });

  group('DisplaySettingsController setters', () {
    test(
      'Setters optimistically update state and write through to core',
      () async {
        final core = _FakeCore(baseSettings);
        final controller = DisplaySettingsController(core);
        await controller.load();

        await controller.setMarkdownUser(false);
        expect(controller.settings.markdownUser, isFalse);
        expect(core.stored.markdownUser, isFalse);

        await controller.setMarkdownAssistant(false);
        expect(controller.settings.markdownAssistant, isFalse);
        expect(core.stored.markdownAssistant, isFalse);

        await controller.setMarkdownReasoning(true);
        expect(controller.settings.markdownReasoning, isTrue);
        expect(core.stored.markdownReasoning, isTrue);

        await controller.setAutoCollapseCodeBlock(true);
        expect(controller.settings.autoCollapseCodeBlock, isTrue);
        expect(core.stored.autoCollapseCodeBlock, isTrue);

        await controller.setAutoCollapseCodeBlockLines(10);
        expect(controller.settings.autoCollapseCodeBlockLines, 10);
        expect(core.stored.autoCollapseCodeBlockLines, 10);

        await controller.setCodeBlockWrap(true);
        expect(controller.settings.codeBlockWrap, isTrue);
        expect(core.stored.codeBlockWrap, isTrue);

        expect(core.setCallCount, 6);
      },
    );
  });

  group('DisplaySettingsPage threshold input', () {
    testWidgets(
      'Invalid input reverts to old value, valid input updates controller',
      (tester) async {
        final initial = baseSettings.copyWith(
          autoCollapseCodeBlock: true,
          autoCollapseCodeBlockLines: 5,
        );
        final core = _FakeCore(initial);
        final controller = DisplaySettingsController(core);
        await controller.load();

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: DisplaySettingsPage(controller: controller),
          ),
        );
        await tester.pumpAndSettle();

        final textField = find.byType(TextField);
        expect(textField, findsOneWidget);
        expect(find.text('5'), findsOneWidget);
        expect(find.byIcon(LucideIcons.monitor), findsOneWidget);

        // Enter invalid value 'abc'
        await tester.enterText(textField, 'abc');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pumpAndSettle();

        // Reverts to 5, controller remains 5
        expect(find.text('5'), findsOneWidget);
        expect(controller.settings.autoCollapseCodeBlockLines, 5);

        // Enter valid value 7
        await tester.enterText(textField, '7');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pumpAndSettle();

        expect(find.text('7'), findsOneWidget);
        expect(controller.settings.autoCollapseCodeBlockLines, 7);
        expect(core.stored.autoCollapseCodeBlockLines, 7);
        await controller.setAutoCollapseCodeBlock(false);
        await tester.pumpAndSettle();
        final thresholdIcon = tester.widget<Icon>(
          find.byIcon(LucideIcons.listOrdered),
        );
        expect(
          thresholdIcon.color,
          tester
              .element(find.byType(DisplaySettingsPage))
              .keTokens
              .colors
              .textTertiary,
        );
      },
    );
  });
}
