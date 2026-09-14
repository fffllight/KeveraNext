import 'dart:async';
import 'dart:io';
import 'dart:ui' show Tristate;

import 'package:flutter/cupertino.dart'
    show CupertinoSlider, CupertinoTextMagnifier;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'toast_test_support.dart';

Widget host(Widget child, {bool dark = false}) => MaterialApp(
  theme: dark ? KeveraTheme.dark() : KeveraTheme.light(),
  locale: const Locale('en'),
  localizationsDelegates: AppLocalizations.localizationsDelegates,
  supportedLocales: AppLocalizations.supportedLocales,
  home: Scaffold(body: Center(child: child)),
);

void main() {
  setUpToastMock();
  testWidgets(
    'overflowing Android menus paint token scrollbars and retain selection',
    (tester) async {
      tester.view.physicalSize = const Size(852, 393);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      for (final dark in [false, true]) {
        int? selected;
        await tester.pumpWidget(
          host(
            KeSelect<int>(
              value: 0,
              items: List.generate(
                6,
                (index) => KeSelectItem(value: index, label: 'Option $index'),
              ),
              onChanged: (value) => selected = value,
            ),
            dark: dark,
          ),
        );
        await tester.tap(find.byType(KeButton));
        await tester.pumpAndSettle();

        final scrollbar = find.byType(Scrollbar);
        final tokens = tester.element(scrollbar).keTokens;
        final painter =
            tester
                    .widget<CustomPaint>(
                      find.descendant(
                        of: scrollbar,
                        matching: find.byWidgetPredicate(
                          (widget) =>
                              widget is CustomPaint &&
                              widget.foregroundPainter is ScrollbarPainter,
                        ),
                      ),
                    )
                    .foregroundPainter!
                as ScrollbarPainter;
        final scrollView = find.descendant(
          of: scrollbar,
          matching: find.byType(SingleChildScrollView),
        );
        final controller = tester
            .widget<SingleChildScrollView>(scrollView)
            .controller!;
        expect(controller.position.maxScrollExtent, greaterThan(0));
        expect(tester.widget<Scrollbar>(scrollbar).thumbVisibility, isTrue);
        expect(painter.color, tokens.colors.textTertiary);
        expect(painter.thickness, tokens.spacing.xs);
        expect(painter.radius, Radius.circular(tokens.radii.full));

        await tester.drag(scrollView, const Offset(0, -160));
        await tester.pumpAndSettle();
        expect(controller.offset, greaterThan(0));
        await tester.tap(find.text('Option 5'));
        await tester.pumpAndSettle();
        expect(selected, 5);
        expect(find.byType(MenuItemButton), findsNothing);
        expect(tester.takeException(), isNull);
      }
    },
    variant: TargetPlatformVariant.only(TargetPlatform.android),
  );

  testWidgets(
    'Android editor shows a Cupertino magnifier while selecting text',
    (tester) async {
      final controller = TextEditingController(text: 'Select this text');
      addTearDown(controller.dispose);
      await tester.pumpWidget(host(KeTextField(controller: controller)));
      final editable = tester.widget<EditableText>(find.byType(EditableText));
      final info = ValueNotifier<MagnifierInfo>(MagnifierInfo.empty);
      addTearDown(info.dispose);
      expect(
        editable.magnifierConfiguration.magnifierBuilder(
          tester.element(find.byType(EditableText)),
          MagnifierController(),
          info,
        ),
        isA<CupertinoTextMagnifier>(),
      );
      final gesture = await tester.startGesture(
        tester.getTopLeft(find.byType(EditableText)) + const Offset(30, 10),
      );
      await tester.pump(const Duration(milliseconds: 600));
      await gesture.moveBy(const Offset(20, 0));
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byType(CupertinoTextMagnifier), findsOneWidget);
      expect(find.byType(TextMagnifier), findsNothing);
      await gesture.up();
      await tester.pumpAndSettle();
      expect(controller.selection.isCollapsed, isFalse);
    },
    variant: TargetPlatformVariant.only(TargetPlatform.android),
  );

  testWidgets('switch handles keyboard input and ignores disabled gestures', (
    tester,
  ) async {
    bool value = false;
    bool enabled = true;
    late StateSetter update;
    await tester.pumpWidget(
      host(
        StatefulBuilder(
          builder: (context, setState) {
            update = setState;
            return KeSwitch(
              value: value,
              enabled: enabled,
              onChanged: (next) => setState(() => value = next),
            );
          },
        ),
      ),
    );
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    await tester.pumpAndSettle();
    expect(value, isTrue);
    update(() => enabled = false);
    await tester.pumpAndSettle();
    await tester.tap(find.byType(KeSwitch));
    await tester.drag(find.byType(KeSwitch), const Offset(-40, 0));
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    await tester.pumpAndSettle();
    expect(value, isTrue);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Ke buttons activate by keyboard and skip disabled actions', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    int calls = 0;
    await tester.pumpWidget(
      host(
        Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            KeButton(label: 'Enabled', onPressed: () => calls++),
            const KeButton(label: 'Disabled', onPressed: null),
            KeIconButton(
              icon: Icons.add,
              tooltip: 'Add',
              onPressed: () => calls++,
            ),
          ],
        ),
      ),
    );
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(calls, 1);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    await tester.pumpAndSettle();
    expect(calls, 2);
    await tester.tap(find.text('Disabled'));
    expect(calls, 2);
    expect(
      tester
          .getSemantics(find.widgetWithText(KeButton, 'Disabled'))
          .getSemanticsData()
          .flagsCollection
          .isEnabled,
      Tristate.isFalse,
    );
    semantics.dispose();
  });

  testWidgets('notices submit every message to the system without painting', (
    tester,
  ) async {
    await tester.pumpWidget(
      host(
        Builder(
          builder: (context) => KeButton(
            label: 'Notify',
            onPressed: () {
              showKeNotice(context, 'First');
              showKeNotice(
                context,
                '第二条\n完整文案',
                duration: const Duration(seconds: 2),
              );
            },
          ),
        ),
      ),
    );
    await tester.tap(find.text('Notify'));
    await tester.pumpAndSettle();
    expect(toastCalls.map((call) => call.method), ['show', 'show']);
    expect(toastCalls.map((call) => call.arguments), [
      {'message': 'First', 'duration': 'long'},
      {'message': '第二条\n完整文案', 'duration': 'short'},
    ]);
    expect(find.text('First'), findsNothing);
    expect(find.text('第二条\n完整文案'), findsNothing);
    expect(find.byType(SnackBar), findsNothing);
  });

  testWidgets(
    'toast channel failures do not interrupt the caller or leak text',
    (tester) async {
      final diagnostics = <String>[];
      final originalDebugPrint = debugPrint;
      debugPrint = (message, {wrapWidth}) => diagnostics.add(message ?? '');
      addTearDown(() => debugPrint = originalDebugPrint);
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        toastChannel,
        (call) async {
          throw PlatformException(
            code: 'FAILED',
            message: 'private notice text',
          );
        },
      );
      var completed = false;
      await tester.pumpWidget(
        host(
          Builder(
            builder: (context) => KeButton(
              label: 'Notify',
              onPressed: () async {
                await showKeNotice(context, 'private notice text');
                completed = true;
              },
            ),
          ),
        ),
      );
      await tester.tap(find.text('Notify'));
      await tester.pumpAndSettle();
      debugPrint = originalDebugPrint;
      expect(completed, isTrue);
      expect(tester.takeException(), isNull);
      expect(diagnostics.join(), contains('PlatformException'));
      expect(diagnostics.join(), isNot(contains('private notice text')));
      expect(find.byType(SnackBar), findsNothing);
    },
  );

  testWidgets('glass text menu cuts and pastes using the existing selection', (
    tester,
  ) async {
    final controller = TextEditingController(text: 'keep selected');
    addTearDown(controller.dispose);
    String? clipboard;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        switch (call.method) {
          case 'Clipboard.setData':
            clipboard = (call.arguments as Map)['text'] as String;
            return null;
          case 'Clipboard.getData':
            return {'text': clipboard};
          case 'Clipboard.hasStrings':
            return {'value': clipboard?.isNotEmpty ?? false};
        }
        return null;
      },
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        null,
      ),
    );
    await tester.pumpWidget(
      host(KeTextField(controller: controller, label: 'Editor')),
    );
    await tester.tap(find.byType(TextField));
    controller.selection = const TextSelection(baseOffset: 5, extentOffset: 13);
    await tester.pump();
    final editor = tester.state<EditableTextState>(find.byType(EditableText));
    editor.showToolbar();
    await tester.pumpAndSettle();
    expect(find.byType(KeSelectionToolbar), findsOneWidget);
    await tester.tap(find.text('Cut'));
    await tester.pumpAndSettle();
    expect(controller.text, 'keep ');
    expect(clipboard, 'selected');
    editor.showToolbar();
    await tester.pumpAndSettle();
    await tester.tap(find.text('Paste'));
    await tester.pumpAndSettle();
    expect(controller.text, 'keep selected');
  });

  test('retired Material presentations have no remaining constructors', () {
    final oldControls = RegExp(
      r'\b(?:AlertDialog|SimpleDialog(?:Option)?|DropdownButton(?:FormField)?|PopupMenuButton|Switch(?:ListTile)?|Checkbox(?:ListTile)?|Slider|(?:Action|Filter|Input)?Chip|Card|ListTile|ExpansionTile|RefreshIndicator|(?:Circular|Linear)ProgressIndicator|AppBar|Material|InkWell|InkResponse|CircleAvatar|TextButton|FilledButton|OutlinedButton|ElevatedButton|IconButton|FloatingActionButton)(?:<[^>]+>)?(?:\.(?:icon|tonal|tonalIcon|filled|filledTonal|small|large))?\s*\(',
    );
    final offenders = <String>[];
    for (final file in Directory(
      'lib',
    ).listSync(recursive: true).whereType<File>()) {
      if (!file.path.endsWith('.dart') || file.path.contains('/src/rust/')) {
        continue;
      }
      final source = file.readAsStringSync();
      if (oldControls.hasMatch(source) ||
          RegExp(
            r'Icons\.(?:radio_button_checked|radio_button_unchecked|check_box|check_box_outline_blank)\b',
          ).hasMatch(source)) {
        offenders.add(file.path);
      }
    }
    expect(offenders, isEmpty);
  });

  testWidgets('Cupertino selection controls retain callbacks and range', (
    tester,
  ) async {
    bool checked = false;
    double value = 0;
    await tester.pumpWidget(
      host(
        StatefulBuilder(
          builder: (context, setState) => Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              KeCheckbox(
                value: checked,
                onChanged: (next) => setState(() => checked = next!),
              ),
              KeSlider(
                value: value,
                max: 100,
                divisions: 100,
                onChanged: (next) => setState(() => value = next),
              ),
            ],
          ),
        ),
      ),
    );
    await tester.tap(find.byType(KeCheckbox));
    await tester.pumpAndSettle();
    expect(checked, isTrue);
    await tester.dragFrom(
      tester.getTopLeft(find.byType(CupertinoSlider)) + const Offset(20, 22),
      const Offset(160, 0),
    );
    await tester.pumpAndSettle();
    expect(value, greaterThan(0));
    expect(value, lessThanOrEqualTo(100));
  });

  testWidgets(
    'refresh invokes once and dismisses its indicator on completion',
    (tester) async {
      final pending = Completer<void>();
      int calls = 0;
      await tester.pumpWidget(
        host(
          SizedBox(
            height: 300,
            child: KeRefresh(
              onRefresh: () {
                calls++;
                return pending.future;
              },
              child: ListView(
                physics: const AlwaysScrollableScrollPhysics(),
                children: const [Text('Item')],
              ),
            ),
          ),
        ),
      );
      await tester.drag(find.byType(ListView), const Offset(0, 400));
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      expect(calls, 1);
      expect(find.byType(KeActivityIndicator), findsOneWidget);
      pending.complete();
      await tester.pumpAndSettle();
      expect(find.byType(KeActivityIndicator), findsNothing);
    },
  );

  testWidgets(
    'disclosure keeps an unsaved editor when maintainState is enabled',
    (tester) async {
      await tester.pumpWidget(
        host(
          const KeDisclosure(
            title: Text('Advanced'),
            initiallyExpanded: true,
            maintainState: true,
            children: [KeTextField(label: 'Draft')],
          ),
        ),
      );
      await tester.enterText(find.byType(TextField), 'unsaved');
      await tester.tap(find.text('Advanced'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Advanced'));
      await tester.pumpAndSettle();
      expect(find.text('unsaved'), findsOneWidget);
    },
  );

  testWidgets(
    'fixed label preserves editing, secret toggle and disabled input',
    (tester) async {
      final controller = TextEditingController(text: 'secret');
      addTearDown(controller.dispose);
      bool hidden = true;
      bool enabled = true;
      late StateSetter update;
      await tester.pumpWidget(
        host(
          StatefulBuilder(
            builder: (context, setState) {
              update = setState;
              return Padding(
                padding: const EdgeInsets.all(16),
                child: KeTextField(
                  controller: controller,
                  label: 'API key',
                  obscureText: hidden,
                  enabled: enabled,
                  suffixIcon: IconButton(
                    onPressed: () => setState(() => hidden = !hidden),
                    icon: const Icon(Icons.visibility),
                  ),
                ),
              );
            },
          ),
        ),
      );
      final labelY = tester.getTopLeft(find.text('API key')).dy;
      await tester.enterText(find.byType(TextField), 'changed');
      await tester.pumpAndSettle();
      expect(tester.getTopLeft(find.text('API key')).dy, labelY);
      await tester.tap(find.byIcon(Icons.visibility));
      await tester.pumpAndSettle();
      expect(controller.text, 'changed');
      expect(
        tester.widget<TextField>(find.byType(TextField)).obscureText,
        false,
      );
      update(() => enabled = false);
      await tester.pump();
      expect(tester.widget<TextField>(find.byType(TextField)).enabled, false);
    },
  );

  testWidgets('short select distinguishes choosing null from dismissing', (
    tester,
  ) async {
    String? value = 'one';
    int changes = 0;
    await tester.pumpWidget(
      host(
        StatefulBuilder(
          builder: (context, setState) => KeSelect<String>(
            value: value,
            items: const [
              KeSelectItem(value: null, label: 'None'),
              KeSelectItem(value: 'one', label: 'One'),
            ],
            onChanged: (next) => setState(() {
              value = next;
              changes++;
            }),
          ),
        ),
      ),
    );
    await tester.tap(find.text('One'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('None'));
    await tester.pumpAndSettle();
    expect(value, null);
    expect(changes, 1);
    await tester.tap(find.text('None'));
    await tester.pumpAndSettle();
    await tester.tapAt(const Offset(5, 5));
    await tester.pumpAndSettle();
    expect(changes, 1);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
    'long select searches and keeps null selection distinct from cancel',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(360, 780);
      addTearDown(tester.view.reset);
      String? value = 'one';
      int changes = 0;
      await tester.pumpWidget(
        host(
          StatefulBuilder(
            builder: (context, setState) => KeSelect<String>(
              value: value,
              items: [
                const KeSelectItem(value: null, label: 'None'),
                const KeSelectItem(value: 'one', label: 'One'),
                for (var i = 0; i < 10; i++)
                  KeSelectItem(value: '$i', label: 'Model $i'),
              ],
              onChanged: (next) => setState(() {
                value = next;
                changes++;
              }),
            ),
          ),
        ),
      );
      await tester.tap(find.text('One'));
      await tester.pumpAndSettle();
      tester.view.viewInsets = const FakeViewPadding(bottom: 300);
      await tester.pumpAndSettle();
      expect(tester.getBottomLeft(find.byType(TextField)).dy, lessThan(480));
      await tester.enterText(find.byType(TextField), 'None');
      await tester.pumpAndSettle();
      await tester.tap(find.widgetWithText(KeListRow, 'None'));
      await tester.pumpAndSettle();
      expect(value, null);
      expect(changes, 1);
      await tester.tap(find.text('None'));
      await tester.pumpAndSettle();
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(changes, 1);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('disabled select does not open a menu or change value', (
    tester,
  ) async {
    await tester.pumpWidget(
      host(
        const KeSelect<String>(
          value: 'one',
          items: [KeSelectItem(value: 'one', label: 'One')],
          onChanged: null,
        ),
      ),
    );
    await tester.tap(find.text('One'));
    await tester.pumpAndSettle();
    expect(find.byType(MenuItemButton), findsNothing);
    expect(find.byType(BottomSheet), findsNothing);
  });

  testWidgets(
    'dialog actions remain reachable on narrow screen with keyboard',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(360, 780);
      tester.view.viewInsets = const FakeViewPadding(bottom: 300);
      addTearDown(tester.view.reset);
      bool saved = false;
      await tester.pumpWidget(
        host(
          Builder(
            builder: (context) => KeButton(
              onPressed: () => showDialog<void>(
                context: context,
                builder: (context) => MediaQuery(
                  data: MediaQuery.of(context)
                      .copyWith(textScaler: TextScaler.linear(1.3)),
                  child: KeDialog(
                    title: const Text('Edit configuration'),
                    content: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        for (var i = 0; i < 5; i++)
                          const Padding(
                            padding: EdgeInsets.only(bottom: 12),
                            child: KeTextField(
                              label: 'Configuration field',
                              minLines: 2,
                              maxLines: 4,
                            ),
                          ),
                      ],
                    ),
                    actions: [
                      KeButton(
                        onPressed: () {
                          saved = true;
                          Navigator.pop(context);
                        },
                        label: 'Save',
                        role: KeButtonRole.plain,
                      ),
                    ],
                  ),
                ),
              ),
              label: 'Open',
              role: KeButtonRole.plain,
            ),
          ),
          dark: true,
        ),
      );
      await tester.tap(find.text('Open'));
      await tester.pumpAndSettle();
      expect(tester.getBottomLeft(find.text('Save')).dy, lessThan(480));
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(saved, true);
      expect(tester.takeException(), isNull);
    },
  );
}
