import 'dart:ui' show Tristate;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

void main() {
  testWidgets('KeButton respects min touch target and triggers callback', (
    tester,
  ) async {
    bool tapped = false;
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: Scaffold(
          body: Center(
            child: KeButton(
              label: 'Test Button',
              onPressed: () => tapped = true,
            ),
          ),
        ),
      ),
    );

    final size = tester.getSize(find.byType(KeButton));
    expect(size.height, greaterThanOrEqualTo(44.0));
    expect(size.width, greaterThanOrEqualTo(44.0));

    await tester.tap(find.byType(KeButton));
    await tester.pumpAndSettle();
    expect(tapped, isTrue);
  });

  testWidgets('KeIconButton respects 44x44 minimum touch target', (
    tester,
  ) async {
    bool tapped = false;
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: Scaffold(
          body: Center(
            child: KeIconButton(
              icon: Icons.add,
              tooltip: 'Add',
              onPressed: () => tapped = true,
            ),
          ),
        ),
      ),
    );

    final size = tester.getSize(find.byType(KeIconButton));
    expect(size.height, greaterThanOrEqualTo(44.0));
    expect(size.width, greaterThanOrEqualTo(44.0));

    await tester.tap(find.byType(KeIconButton));
    await tester.pumpAndSettle();
    expect(tapped, isTrue);
  });

  testWidgets('KeSwitch toggles value correctly', (tester) async {
    final semantics = tester.ensureSemantics();
    bool value = false;
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: Scaffold(
          body: StatefulBuilder(
            builder: (context, setState) {
              return KeSwitch(
                value: value,
                onChanged: (val) => setState(() => value = val),
              );
            },
          ),
        ),
      ),
    );

    expect(value, isFalse);
    final size = tester.getSize(find.byType(KeSwitch));
    expect(size.height, greaterThanOrEqualTo(44.0));
    final node = tester.getSemantics(find.byType(KeSwitch));
    expect(node.getSemanticsData().flagsCollection.isToggled, Tristate.isFalse);
    await tester.tap(find.byType(KeSwitch));
    await tester.pumpAndSettle();
    expect(value, isTrue);
    semantics.dispose();
  });

  testWidgets('KeSegmentedControl switches segment', (tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(345, 852);
    addTearDown(tester.view.reset);
    String selected = 'one';
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(2)),
          child: child!,
        ),
        home: Scaffold(
          body: StatefulBuilder(
            builder: (context, setState) {
              return KeSegmentedControl<String>(
                selected: selected,
                segments: const [
                  KeSegment(value: 'one', label: 'System'),
                  KeSegment(value: 'zh', label: 'Simplified Chinese'),
                  KeSegment(value: 'two', label: 'Two'),
                ],
                onChanged: (val) => setState(() => selected = val),
              );
            },
          ),
        ),
      ),
    );

    expect(
      tester.getSize(find.byType(KeSegmentedControl<String>)).height,
      greaterThanOrEqualTo(44),
    );
    expect(selected, 'one');
    await tester.tap(find.text('Two'));
    await tester.pumpAndSettle();
    expect(selected, 'two');
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(selected, 'one');
    expect(tester.takeException(), isNull);
  });

  testWidgets('KeAppBar renders title and actions', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: const Scaffold(
          appBar: KeAppBar(
            title: 'Test Title',
            subtitle: 'Test Subtitle',
            actions: [Icon(Icons.more_vert)],
          ),
          body: SizedBox(),
        ),
      ),
    );

    expect(find.text('Test Title'), findsOneWidget);
    expect(find.text('Test Subtitle'), findsOneWidget);
    expect(find.byIcon(Icons.more_vert), findsOneWidget);
  });

  testWidgets('KeEmptyState keeps status hierarchy and optional action', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: Scaffold(
          body: KeEmptyState(
            icon: Icons.archive_outlined,
            title: 'Nothing here',
            message: 'Items will appear here later.',
            action: KeButton(label: 'Add item', onPressed: () {}),
          ),
        ),
      ),
    );

    expect(find.byIcon(Icons.archive_outlined), findsOneWidget);
    expect(find.text('Nothing here'), findsOneWidget);
    expect(find.text('Items will appear here later.'), findsOneWidget);
    expect(find.byType(KeButton), findsOneWidget);
  });
}
