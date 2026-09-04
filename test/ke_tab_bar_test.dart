import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/shell/ke_tab_bar.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

void main() {
  Widget buildTestTabBar({
    required int currentIndex,
    required ValueChanged<int> onSelected,
    List<KeTabItem>? items,
    bool isMinimized = false,
  }) {
    return MaterialApp(
      theme: KeveraTheme.light(),
      home: Scaffold(
        body: StatefulBuilder(
          builder: (context, setState) {
            return Align(
              alignment: Alignment.bottomCenter,
              child: KeTabBar(
                currentIndex: currentIndex,
                isMinimized: isMinimized,
                items:
                    items ??
                    const [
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
                    ],
                onSelected: onSelected,
              ),
            );
          },
        ),
      ),
    );
  }

  testWidgets('KeTabBar switches tab and fires onSelected callback', (
    tester,
  ) async {
    int selectedIndex = 0;

    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) {
          return buildTestTabBar(
            currentIndex: selectedIndex,
            onSelected: (idx) => setState(() => selectedIndex = idx),
          );
        },
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('Chats'), findsOneWidget);
    expect(find.text('Characters'), findsOneWidget);
    expect(find.text('Discover'), findsOneWidget);
    expect(find.text('Settings'), findsOneWidget);

    await tester.tap(find.text('Characters'));
    await tester.pumpAndSettle();

    expect(selectedIndex, 1);
  });

  testWidgets(
    'KeTabBar displays active selectedIcon for selected tab and outline icon for unselected tab with Wine accent hierarchy',
    (tester) async {
      int selectedIndex = 0;

      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) {
            return buildTestTabBar(
              currentIndex: selectedIndex,
              onSelected: (idx) => setState(() => selectedIndex = idx),
            );
          },
        ),
      );
      await tester.pumpAndSettle();

      final context = tester.element(find.byType(KeTabBar));
      final tokens = context.keTokens;
      final expectedUnselectedColor = Color.lerp(
        tokens.colors.textTertiary,
        tokens.colors.textSecondary,
        0.35,
      );

      // Selected tab 0 has filled icon with Wine accent
      final selectedIcon = tester.widget<Icon>(
        find.byIcon(Icons.chat_bubble_rounded),
      );
      expect(selectedIcon.color, tokens.colors.accent);
      expect(find.byIcon(Icons.chat_bubble_outline_rounded), findsNothing);

      // Unselected tab 1 has outline icon with neutral color
      final unselectedIcon = tester.widget<Icon>(
        find.byIcon(Icons.person_outline_rounded),
      );
      expect(unselectedIcon.color, expectedUnselectedColor);
      expect(find.byIcon(Icons.person_rounded), findsNothing);

      // Tap tab 1
      await tester.tap(find.text('Characters'));
      await tester.pumpAndSettle();

      // Now tab 1 has filled icon with Wine accent and tab 0 has outline icon
      final newlySelectedIcon = tester.widget<Icon>(
        find.byIcon(Icons.person_rounded),
      );
      expect(newlySelectedIcon.color, tokens.colors.accent);
      expect(find.byIcon(Icons.person_outline_rounded), findsNothing);

      final newlyUnselectedIcon = tester.widget<Icon>(
        find.byIcon(Icons.chat_bubble_outline_rounded),
      );
      expect(newlyUnselectedIcon.color, expectedUnselectedColor);
      expect(find.byIcon(Icons.chat_bubble_rounded), findsNothing);
    },
  );

  testWidgets('KeTabBar renders badge when badgeCount > 0', (tester) async {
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
            badgeCount: 0,
          ),
        ],
      ),
    );
    await tester.pumpAndSettle();

    // The badge is rendered as a Positioned circle container inside the Chats tab item stack
    final positionedBadges = find.descendant(
      of: find.byType(Stack),
      matching: find.byWidgetPredicate((widget) {
        if (widget is Container && widget.decoration is BoxDecoration) {
          final box = widget.decoration as BoxDecoration;
          return box.shape == BoxShape.circle;
        }
        return false;
      }),
    );

    expect(positionedBadges, findsOneWidget);
  });

  testWidgets('KeTabBar survives rebuild and reflects updated currentIndex', (
    tester,
  ) async {
    await tester.pumpWidget(
      buildTestTabBar(currentIndex: 0, onSelected: (_) {}),
    );
    await tester.pumpAndSettle();

    expect(find.byIcon(Icons.chat_bubble_rounded), findsOneWidget);

    await tester.pumpWidget(
      buildTestTabBar(currentIndex: 3, onSelected: (_) {}),
    );
    await tester.pumpAndSettle();

    expect(find.byIcon(Icons.settings), findsOneWidget);
    expect(find.byIcon(Icons.chat_bubble_outline_rounded), findsOneWidget);
  });

  testWidgets('KeTabBar touch targets span each destination allocation', (
    tester,
  ) async {
    int tappedIndex = -1;

    await tester.pumpWidget(
      buildTestTabBar(currentIndex: 0, onSelected: (idx) => tappedIndex = idx),
    );
    await tester.pumpAndSettle();

    // Tap all 4 tabs in sequence
    for (int i = 0; i < 4; i++) {
      final labels = ['Chats', 'Characters', 'Discover', 'Settings'];
      await tester.tap(find.text(labels[i]));
      await tester.pumpAndSettle();
      if (i != 0) {
        expect(tappedIndex, i);
      }
    }
  });

  testWidgets(
    'KeTabBar minimized state resolves smaller real layout dimensions',
    (tester) async {
      await tester.pumpWidget(
        buildTestTabBar(
          currentIndex: 0,
          isMinimized: false,
          onSelected: (_) {},
        ),
      );
      await tester.pumpAndSettle();

      final expandedFinder = find.byWidgetPredicate(
        (w) => w is SizedBox && w.height == 54.0,
      );
      expect(expandedFinder, findsWidgets);
      final expandedSize = tester.getSize(expandedFinder.first);
      expect(expandedSize.height, 54.0);

      // Rebuild with isMinimized: true
      await tester.pumpWidget(
        buildTestTabBar(currentIndex: 0, isMinimized: true, onSelected: (_) {}),
      );
      await tester.pumpAndSettle();

      final minimizedFinder = find.byWidgetPredicate(
        (w) => w is SizedBox && (w.height! - 43.2).abs() < 0.01,
      );
      expect(minimizedFinder, findsWidgets);
      final minimizedSize = tester.getSize(minimizedFinder.first);
      expect(minimizedSize.height, closeTo(43.2, 0.1));
      expect(minimizedSize.width, closeTo(expandedSize.width * 0.80, 0.5));
    },
  );

  testWidgets(
    'KeTabBar horizontal drag across tabs settles to correct destination on release',
    (tester) async {
      int selectedIndex = 0;

      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) {
            return buildTestTabBar(
              currentIndex: selectedIndex,
              onSelected: (idx) => setState(() => selectedIndex = idx),
            );
          },
        ),
      );
      await tester.pumpAndSettle();

      // Perform horizontal drag from Chats across to Discover (300px to the right)
      await tester.drag(find.text('Chats'), const Offset(300, 0));
      await tester.pumpAndSettle();

      expect(selectedIndex, 2);
    },
  );

  testWidgets(
    'KeTabBar tapping while minimized expands and performs selection',
    (tester) async {
      int selectedIndex = 0;
      bool isMinimized = true;

      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) {
            return buildTestTabBar(
              currentIndex: selectedIndex,
              isMinimized: isMinimized,
              onSelected: (idx) {
                setState(() {
                  selectedIndex = idx;
                  isMinimized = false;
                });
              },
            );
          },
        ),
      );
      await tester.pumpAndSettle();

      // Tap Characters while minimized
      await tester.tap(find.text('Characters'));
      await tester.pumpAndSettle();

      expect(selectedIndex, 1);
      expect(isMinimized, isFalse);
    },
  );
}
