import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/shell/ke_tab_bar.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

void main() {
  const defaultItems = [
    KeTabItem(
      label: 'Chats',
      icon: Icons.chat_bubble_outline_rounded,
      selectedIcon: Icons.chat_bubble_rounded,
    ),
    KeTabItem(
      label: 'Characters',
      icon: Icons.person_outline_rounded,
      selectedIcon: Icons.person_rounded,
    ),
    KeTabItem(
      label: 'Discover',
      icon: Icons.explore_outlined,
      selectedIcon: Icons.explore,
    ),
    KeTabItem(
      label: 'Settings',
      icon: Icons.settings_outlined,
      selectedIcon: Icons.settings,
    ),
  ];

  Widget buildTestTabBar({
    required int currentIndex,
    required ValueChanged<int> onSelected,
    List<KeTabItem> items = defaultItems,
    bool isMinimized = false,
    bool forceGlassFallback = false,
    TextDirection textDirection = TextDirection.ltr,
  }) {
    return MaterialApp(
      theme: KeveraTheme.light(),
      home: Directionality(
        textDirection: textDirection,
        child: Scaffold(
          body: Align(
            alignment: Alignment.bottomCenter,
            child: KeTabBar(
              currentIndex: currentIndex,
              isMinimized: isMinimized,
              forceGlassFallback: forceGlassFallback,
              items: items,
              onSelected: onSelected,
            ),
          ),
        ),
      ),
    );
  }

  Finder item(int index) => find.byKey(ValueKey('ke-tab-item-$index'));
  Finder wineLayer() => find.byKey(const ValueKey('ke-tab-wine-layer'));
  Finder neutralLayer() => find.byKey(const ValueKey('ke-tab-neutral-layer'));
  Finder lens() => find.byKey(const ValueKey('ke-tab-selection-lens'));
  Finder lensFilter() =>
      find.byKey(const ValueKey('ke-tab-selection-lens-filter'));

  testWidgets('tap selection commits and the spring lens reaches its tab', (
    tester,
  ) async {
    int selectedIndex = 0;

    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => buildTestTabBar(
          currentIndex: selectedIndex,
          onSelected: (index) => setState(() => selectedIndex = index),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final targetCenter = tester.getCenter(item(1));
    await tester.tap(item(1));
    await tester.pumpAndSettle();

    expect(selectedIndex, 1);
    expect(tester.getCenter(lens()).dx, closeTo(targetCenter.dx, 0.1));
  });

  testWidgets(
    'Wine selected content is a clipped duplicate over a neutral row',
    (tester) async {
      int selectedIndex = 0;

      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) => buildTestTabBar(
            currentIndex: selectedIndex,
            onSelected: (index) => setState(() => selectedIndex = index),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final context = tester.element(find.byType(KeTabBar));
      final tokens = context.keTokens;
      final expectedNeutral = Color.lerp(
        tokens.colors.textTertiary,
        tokens.colors.textSecondary,
        0.35,
      );

      final baseChat = tester.widget<Icon>(
        find.descendant(
          of: neutralLayer(),
          matching: find.byIcon(Icons.chat_bubble_outline_rounded),
        ),
      );
      final wineChat = tester.widget<Icon>(
        find.descendant(
          of: wineLayer(),
          matching: find.byIcon(Icons.chat_bubble_rounded),
        ),
      );
      expect(baseChat.color, expectedNeutral);
      expect(wineChat.color, tokens.colors.accent);

      await tester.tap(item(1));
      await tester.pumpAndSettle();

      expect(
        find.descendant(
          of: wineLayer(),
          matching: find.byIcon(Icons.person_rounded),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: neutralLayer(),
          matching: find.byIcon(Icons.person_outline_rounded),
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets('badge is rendered once in the neutral layer', (tester) async {
    await tester.pumpWidget(
      buildTestTabBar(
        currentIndex: 0,
        onSelected: (_) {},
        items: const [
          KeTabItem(
            label: 'Chats',
            icon: Icons.chat_bubble_outline_rounded,
            selectedIcon: Icons.chat_bubble_rounded,
            badgeCount: 3,
          ),
          KeTabItem(
            label: 'Characters',
            icon: Icons.person_outline_rounded,
            selectedIcon: Icons.person_rounded,
          ),
        ],
      ),
    );
    await tester.pumpAndSettle();

    final badges = find.descendant(
      of: neutralLayer(),
      matching: find.byWidgetPredicate((widget) {
        if (widget is! Container || widget.decoration is! BoxDecoration) {
          return false;
        }
        return (widget.decoration! as BoxDecoration).shape == BoxShape.circle;
      }),
    );
    expect(badges, findsOneWidget);
    expect(
      find.descendant(
        of: wineLayer(),
        matching: find.byWidgetPredicate((widget) {
          return widget is Container &&
              widget.decoration is BoxDecoration &&
              (widget.decoration! as BoxDecoration).shape == BoxShape.circle;
        }),
      ),
      findsNothing,
    );
  });

  testWidgets('external currentIndex rebuild springs to the new destination', (
    tester,
  ) async {
    await tester.pumpWidget(
      buildTestTabBar(currentIndex: 0, onSelected: (_) {}),
    );
    await tester.pumpAndSettle();

    await tester.pumpWidget(
      buildTestTabBar(currentIndex: 3, onSelected: (_) {}),
    );
    await tester.pumpAndSettle();

    expect(
      tester.getCenter(lens()).dx,
      closeTo(tester.getCenter(item(3)).dx, 0.1),
    );
    expect(
      find.descendant(of: wineLayer(), matching: find.byIcon(Icons.settings)),
      findsOneWidget,
    );
  });

  testWidgets('full destination allocations remain tappable', (tester) async {
    int selectedIndex = 0;

    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => buildTestTabBar(
          currentIndex: selectedIndex,
          onSelected: (index) => setState(() => selectedIndex = index),
        ),
      ),
    );
    await tester.pumpAndSettle();

    for (int index = 1; index < defaultItems.length; index++) {
      await tester.tap(item(index));
      await tester.pumpAndSettle();
      expect(selectedIndex, index);
    }
  });

  testWidgets('minimized state keeps real compact geometry and selection', (
    tester,
  ) async {
    int selectedIndex = 0;
    bool isMinimized = false;

    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => buildTestTabBar(
          currentIndex: selectedIndex,
          isMinimized: isMinimized,
          onSelected: (index) => setState(() {
            selectedIndex = index;
            isMinimized = false;
          }),
        ),
      ),
    );
    await tester.pumpAndSettle();
    final expandedSize = tester.getSize(neutralLayer());

    isMinimized = true;
    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => buildTestTabBar(
          currentIndex: selectedIndex,
          isMinimized: isMinimized,
          onSelected: (index) => setState(() {
            selectedIndex = index;
            isMinimized = false;
          }),
        ),
      ),
    );
    await tester.pumpAndSettle();
    final minimizedSize = tester.getSize(neutralLayer());

    expect(minimizedSize.height, closeTo(43.2, 0.1));
    expect(minimizedSize.width, closeTo(expandedSize.width * 0.80, 0.5));

    await tester.tap(item(1));
    await tester.pumpAndSettle();
    expect(selectedIndex, 1);
    expect(isMinimized, isFalse);
  });

  testWidgets('drag uses damped following, previews Wine, and snaps nearest', (
    tester,
  ) async {
    int selectedIndex = 0;

    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => buildTestTabBar(
          currentIndex: selectedIndex,
          onSelected: (index) => setState(() => selectedIndex = index),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final initialLensX = tester.getCenter(lens()).dx;
    final targetX = tester.getCenter(item(2)).dx;
    final gesture = await tester.startGesture(tester.getCenter(item(0)));
    await tester.pump(const Duration(milliseconds: 40));
    await gesture.moveBy(const Offset(30, 0));
    await tester.pump(const Duration(milliseconds: 16));
    await gesture.moveBy(const Offset(270, 0));
    await tester.pump(const Duration(milliseconds: 24));
    await tester.pump(const Duration(milliseconds: 24));

    final followingX = tester.getCenter(lens()).dx;
    expect(followingX, greaterThan(initialLensX));
    expect(followingX, lessThan(targetX));
    final movingTransform = tester.widget<Transform>(lens()).transform;
    expect(movingTransform.storage[0], greaterThan(movingTransform.storage[5]));
    expect(
      find.descendant(of: wineLayer(), matching: find.byIcon(Icons.explore)),
      findsOneWidget,
    );

    await gesture.up();
    await tester.pumpAndSettle();

    expect(selectedIndex, 2);
    expect(tester.getCenter(lens()).dx, closeTo(targetX, 0.1));
    final restTransform = tester.widget<Transform>(lens()).transform;
    expect(restTransform.storage[0], closeTo(1, 0.001));
    expect(restTransform.storage[5], closeTo(1, 0.001));
  });

  testWidgets('drag target remains constrained at both tab-bar edges', (
    tester,
  ) async {
    int selectedIndex = 0;

    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => buildTestTabBar(
          currentIndex: selectedIndex,
          onSelected: (index) => setState(() => selectedIndex = index),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.drag(item(0), const Offset(-400, 0));
    await tester.pumpAndSettle();
    expect(selectedIndex, 0);
    expect(
      tester.getCenter(lens()).dx,
      closeTo(tester.getCenter(item(0)).dx, 0.1),
    );

    await tester.drag(item(0), const Offset(900, 0));
    await tester.pumpAndSettle();
    expect(selectedIndex, 3);
    expect(
      tester.getCenter(lens()).dx,
      closeTo(tester.getCenter(item(3)).dx, 0.1),
    );
  });

  testWidgets('one press progress drives lens optics and returns to rest', (
    tester,
  ) async {
    await tester.pumpWidget(
      buildTestTabBar(currentIndex: 0, onSelected: (_) {}),
    );
    await tester.pumpAndSettle();

    final restFilter = tester.widget<KeveraLiquidGlassFilter>(lensFilter());
    expect(restFilter.spec.dispersion, closeTo(0.04, 0.001));
    expect(restFilter.spec.innerShadowAlpha, closeTo(0, 0.001));

    final gesture = await tester.startGesture(tester.getCenter(item(0)));
    await tester.pump(const Duration(milliseconds: 80));
    await tester.pump(const Duration(milliseconds: 80));
    final pressedFilter = tester.widget<KeveraLiquidGlassFilter>(lensFilter());
    expect(pressedFilter.spec.dispersion, greaterThan(0.4));
    expect(pressedFilter.spec.innerShadowAlpha, greaterThan(0.08));
    expect(
      find.byWidgetPredicate(
        (widget) =>
            widget is DecoratedBox &&
            widget.decoration is BoxDecoration &&
            (widget.decoration as BoxDecoration).gradient is RadialGradient,
      ),
      findsOneWidget,
    );

    await gesture.up();
    await tester.pumpAndSettle();
    final releasedFilter = tester.widget<KeveraLiquidGlassFilter>(lensFilter());
    expect(releasedFilter.spec.dispersion, closeTo(0.04, 0.001));
    expect(releasedFilter.spec.innerShadowAlpha, closeTo(0, 0.001));
  });

  testWidgets('RTL mirrors lens placement and logical drag direction', (
    tester,
  ) async {
    int selectedIndex = 0;

    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => buildTestTabBar(
          currentIndex: selectedIndex,
          textDirection: TextDirection.rtl,
          onSelected: (index) => setState(() => selectedIndex = index),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(
      tester.getCenter(lens()).dx,
      closeTo(tester.getCenter(item(0)).dx, 0.1),
    );

    final gesture = await tester.startGesture(tester.getCenter(item(0)));
    await gesture.moveBy(const Offset(-30, 0));
    await tester.pump(const Duration(milliseconds: 16));
    await gesture.moveBy(const Offset(-270, 0));
    await gesture.up();
    await tester.pumpAndSettle();

    expect(selectedIndex, 2);
    expect(
      tester.getCenter(lens()).dx,
      closeTo(tester.getCenter(item(2)).dx, 0.1),
    );
  });

  testWidgets(
    'forced shader fallback preserves drag selection and Wine state',
    (tester) async {
      int selectedIndex = 0;

      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) => buildTestTabBar(
            currentIndex: selectedIndex,
            forceGlassFallback: true,
            onSelected: (index) => setState(() => selectedIndex = index),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        tester.widget<KeveraLiquidGlassFilter>(lensFilter()).forceFallback,
        isTrue,
      );
      await tester.drag(item(0), const Offset(150, 0));
      await tester.pumpAndSettle();

      expect(selectedIndex, 1);
      expect(
        find.descendant(
          of: wineLayer(),
          matching: find.byIcon(Icons.person_rounded),
        ),
        findsOneWidget,
      );
    },
  );
}
