import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/widgets/chat_suggestion_chips.dart';

void main() {
  testWidgets('suggestions append to draft and user edits allow reselection', (
    tester,
  ) async {
    final composer = TextEditingController(text: '原草稿');
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: ChatSuggestionChips(
            suggestions: const ['好呀', '几点出发？', '一起走吧'],
            composer: composer,
            status: '期待',
          ),
        ),
      ),
    );
    await tester.tap(find.byKey(const ValueKey('好呀')));
    await tester.pump();
    expect(composer.text, '原草稿\n好呀');
    await tester.tap(find.byKey(const ValueKey('好呀')));
    expect(composer.text, '原草稿\n好呀');
    await tester.tap(find.byKey(const ValueKey('几点出发？')));
    await tester.pump();
    expect(composer.text, '原草稿\n好呀\n几点出发？');
    composer.text = '手动编辑';
    await tester.pump();
    await tester.tap(find.byKey(const ValueKey('好呀')));
    expect(composer.text, '手动编辑\n好呀');
    expect(composer.selection.baseOffset, composer.text.length);
    await tester.pumpWidget(const SizedBox());
    composer.dispose();
  });
}
