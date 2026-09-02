import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/main.dart';
import 'package:kevera_next/src/rust/api/core.dart';

void main() {
  testWidgets(
    'User message shows edit and delete actions and triggers callbacks',
    (tester) async {
      var editCalled = false;
      var deleteCalled = false;

      final message = MessageView(
        id: 'msg-u1',
        conversationId: 'conv-1',
        role: MessageRoleView.user,
        status: MessageStatusView.complete,
        parts: const [
          MessagePartView(kind: MessagePartKindView.text, text: 'Hello world'),
        ],
        createdAtMs: 0,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: MessageBubbleForTesting(
              message: message,
              actionsEnabled: true,
              onEdit: () => editCalled = true,
              onDelete: () => deleteCalled = true,
            ),
          ),
        ),
      );

      expect(find.byIcon(Icons.edit_outlined), findsOneWidget);
      expect(find.byIcon(Icons.delete_outline), findsOneWidget);
      expect(find.byIcon(Icons.refresh), findsNothing);
      expect(find.byIcon(Icons.replay), findsNothing);

      await tester.tap(find.byIcon(Icons.edit_outlined));
      await tester.pump();
      expect(editCalled, isTrue);

      await tester.tap(find.byIcon(Icons.delete_outline));
      await tester.pump();
      expect(deleteCalled, isTrue);
    },
  );

  testWidgets(
    'Complete assistant message shows regenerate and delete actions',
    (tester) async {
      var regenerateCalled = false;
      var deleteCalled = false;

      final message = MessageView(
        id: 'msg-a1',
        conversationId: 'conv-1',
        role: MessageRoleView.assistant,
        status: MessageStatusView.complete,
        parts: const [
          MessagePartView(
            kind: MessagePartKindView.text,
            text: 'Assistant response',
          ),
        ],
        createdAtMs: 0,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: MessageBubbleForTesting(
              message: message,
              actionsEnabled: true,
              onRegenerate: () => regenerateCalled = true,
              onDelete: () => deleteCalled = true,
            ),
          ),
        ),
      );

      expect(find.byIcon(Icons.refresh), findsOneWidget);
      expect(find.byIcon(Icons.delete_outline), findsOneWidget);
      expect(find.byIcon(Icons.edit_outlined), findsNothing);
      expect(find.byIcon(Icons.replay), findsNothing);

      await tester.tap(find.byIcon(Icons.refresh));
      await tester.pump();
      expect(regenerateCalled, isTrue);

      await tester.tap(find.byIcon(Icons.delete_outline));
      await tester.pump();
      expect(deleteCalled, isTrue);
    },
  );

  testWidgets(
    'Failed, interrupted, and cancelled assistant messages show Retry button',
    (tester) async {
      for (final status in [
        MessageStatusView.failed,
        MessageStatusView.interrupted,
        MessageStatusView.cancelled,
      ]) {
        var retryCalled = false;

        final message = MessageView(
          id: 'msg-fail',
          conversationId: 'conv-1',
          role: MessageRoleView.assistant,
          status: status,
          parts: const [
            MessagePartView(
              kind: MessagePartKindView.error,
              text: 'Generation stopped',
            ),
          ],
          createdAtMs: 0,
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: MessageBubbleForTesting(
                message: message,
                actionsEnabled: true,
                onRetry: () => retryCalled = true,
              ),
            ),
          ),
        );

        expect(find.byIcon(Icons.replay), findsOneWidget);
        expect(find.text('Retry'), findsOneWidget);
        expect(find.byIcon(Icons.refresh), findsNothing);

        await tester.tap(find.byIcon(Icons.replay));
        await tester.pump();
        expect(retryCalled, isTrue);
      }
    },
  );

  testWidgets('Actions are disabled when actionsEnabled is false', (
    tester,
  ) async {
    var editCalled = false;
    var regenerateCalled = false;

    final userMsg = MessageView(
      id: 'msg-u1',
      conversationId: 'conv-1',
      role: MessageRoleView.user,
      status: MessageStatusView.complete,
      parts: const [
        MessagePartView(kind: MessagePartKindView.text, text: 'User prompt'),
      ],
      createdAtMs: 0,
    );

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: MessageBubbleForTesting(
            message: userMsg,
            actionsEnabled: false,
            onEdit: () => editCalled = true,
          ),
        ),
      ),
    );

    final editBtn = tester.widget<IconButton>(
      find.ancestor(
        of: find.byIcon(Icons.edit_outlined),
        matching: find.byType(IconButton),
      ),
    );
    expect(editBtn.onPressed, isNull);

    final assistantMsg = MessageView(
      id: 'msg-a1',
      conversationId: 'conv-1',
      role: MessageRoleView.assistant,
      status: MessageStatusView.complete,
      parts: const [
        MessagePartView(kind: MessagePartKindView.text, text: 'Response'),
      ],
      createdAtMs: 0,
    );

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: MessageBubbleForTesting(
            message: assistantMsg,
            actionsEnabled: false,
            onRegenerate: () => regenerateCalled = true,
          ),
        ),
      ),
    );

    final regenBtn = tester.widget<IconButton>(
      find.ancestor(
        of: find.byIcon(Icons.refresh),
        matching: find.byType(IconButton),
      ),
    );
    expect(regenBtn.onPressed, isNull);
    expect(editCalled, isFalse);
    expect(regenerateCalled, isFalse);
  });
}
