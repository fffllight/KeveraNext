import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';

void main() {
  testWidgets(
    'PromptPreviewEntriesView renders history truncation banner in place',
    (tester) async {
      final entries = [
        PromptInspectionEntryView(
          role: PromptMessageRoleView.system,
          source: 'system',
          sourceName: null,
          content: 'You are a helpful assistant.',
          estimatedTokens: BigInt.from(7),
        ),
        PromptInspectionEntryView(
          role: PromptMessageRoleView.system,
          source: 'history_truncation',
          sourceName: null,
          content: '',
          estimatedTokens: BigInt.zero,
          droppedMessageCount: 2,
          droppedEstimatedTokens: BigInt.from(96),
        ),
        PromptInspectionEntryView(
          role: PromptMessageRoleView.user,
          source: 'conversation',
          sourceName: 'msg-3',
          content: 'latest kept message',
          estimatedTokens: BigInt.from(5),
        ),
        PromptInspectionEntryView(
          role: PromptMessageRoleView.user,
          source: 'current_user',
          sourceName: null,
          content: 'current draft',
          estimatedTokens: BigInt.from(4),
        ),
        PromptInspectionEntryView(
          role: PromptMessageRoleView.system,
          source: 'scene_state',
          sceneSnapshotId: 'snapshot-1',
          sceneAnchorMessageId: 'message-2',
          content: 'scene payload',
          estimatedTokens: BigInt.from(3),
        ),
      ];

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(body: PromptPreviewEntriesView(entries: entries)),
        ),
      );

      // 截断条目渲染为琥珀横幅，位于普通卡片之间
      expect(
        find.byKey(const ValueKey('history_truncation_banner')),
        findsOneWidget,
      );
      expect(
        find.text('Dropped 2 oldest history messages (about 96 tokens)'),
        findsOneWidget,
      );
      expect(find.byIcon(Icons.content_cut), findsOneWidget);

      // 普通条目仍然渲染为卡片
      expect(find.text('You are a helpful assistant.'), findsOneWidget);
      expect(find.text('latest kept message'), findsOneWidget);
      expect(find.text('current draft'), findsOneWidget);
      expect(find.text('~7 tokens'), findsOneWidget);
      expect(
        find.text(
          'Scene State · snapshot: snapshot-1 (anchor variant: message-2)',
        ),
        findsOneWidget,
      );
    },
  );
}
