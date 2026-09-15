import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/chat/chat_timeline.dart';
import 'package:kevera_next/chat/widgets/ke_markdown.dart';

import '../benchmark/markdown_stream_replay.dart' as replay;

void main() {
  testWidgets('long replay fixtures render complete prose, fence and table', (
    tester,
  ) async {
    final theme = KeveraTheme.light();
    for (final entry in replay.markdownReplayCases.entries) {
      await tester.pumpWidget(
        MaterialApp(
          theme: theme,
          home: Scaffold(
            body: SingleChildScrollView(child: KeMarkdown(data: entry.value)),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      if (entry.key == 'code') {
        final block = tester.widget<KeCodeBlock>(find.byType(KeCodeBlock));
        expect(block.code.split('\n').length, 300);
        expect(block.code, contains('final value299'));
        expect(find.text('After the fence.'), findsOneWidget);
      } else if (entry.key == 'table') {
        expect(tester.widget<Table>(find.byType(Table)).children.length, 301);
      } else {
        expect(
          find.text(
            'A paragraph with bold, emphasis, and a link. More words for wrapping across several lines.',
          ),
          findsNWidgets(100),
        );
      }
    }
  });

  testWidgets('profile replay streams fixed chunks and cancels cleanly', (
    tester,
  ) async {
    replay.main();
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    await tester.pump(const Duration(milliseconds: 20));
    await tester.pump();
    final timeline = tester.widget<ChatTimeline>(find.byType(ChatTimeline));
    expect(
      timeline.live.text,
      replay.markdownReplayCases['prose']!.substring(0, 96),
    );
    // The first warm-up uses the actual assistant Markdown setting switched off.
    expect(find.byType(KeMarkdown), findsNothing);
    expect(find.text(timeline.live.text), findsOneWidget);
    await tester.pumpWidget(const SizedBox.shrink());
    await tester.pump(const Duration(seconds: 2));
    expect(tester.takeException(), isNull);
  });
}
