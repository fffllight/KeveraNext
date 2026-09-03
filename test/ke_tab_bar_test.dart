import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/shell/ke_tab_bar.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

void main() {
  testWidgets('KeTabBar switches tab and fires onSelected callback', (
    tester,
  ) async {
    int selectedIndex = 0;

    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: Scaffold(
          body: StatefulBuilder(
            builder: (context, setState) {
              return Stack(
                children: [
                  Align(
                    alignment: Alignment.bottomCenter,
                    child: KeTabBar(
                      currentIndex: selectedIndex,
                      items: const [
                        KeTabItem(
                          label: 'Chats',
                          icon: Icons.chat_bubble_outline,
                        ),
                        KeTabItem(
                          label: 'RP',
                          icon: Icons.auto_stories_outlined,
                        ),
                        KeTabItem(label: 'Search', icon: Icons.search),
                      ],
                      onSelected: (idx) => setState(() => selectedIndex = idx),
                    ),
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );

    expect(find.text('Chats'), findsOneWidget);
    expect(find.text('RP'), findsOneWidget);
    expect(find.text('Search'), findsOneWidget);

    await tester.tap(find.text('RP'));
    await tester.pumpAndSettle();

    expect(selectedIndex, 1);
  });
}
