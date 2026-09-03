import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/src/rust/api/core.dart';

void main() {
  testWidgets('renders image unavailable when file does not exist', (
    tester,
  ) async {
    final message = MessageView(
      id: 'msg-1',
      conversationId: 'conv-1',
      role: MessageRoleView.user,
      status: MessageStatusView.complete,
      parts: const [
        MessagePartView(
          kind: MessagePartKindView.image,
          reference: '/non/existent/path.png',
        ),
      ],
      createdAtMs: 0,
    );

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: MessageBubbleForTesting(message: message)),
      ),
    );

    expect(find.text('Image unavailable'), findsOneWidget);
    expect(find.byIcon(Icons.broken_image_outlined), findsOneWidget);
  });

  testWidgets('renders Image.file when image file exists on disk', (
    tester,
  ) async {
    await tester.runAsync(() async {
      final tempDir = await Directory.systemTemp.createTemp('attachment_test');
      final testFile = File('${tempDir.path}/test.png');
      // 1x1 transparent PNG
      await testFile.writeAsBytes([
        0x89,
        0x50,
        0x4E,
        0x47,
        0x0D,
        0x0A,
        0x1A,
        0x0A,
        0x00,
        0x00,
        0x00,
        0x0D,
        0x49,
        0x48,
        0x44,
        0x52,
        0x00,
        0x00,
        0x00,
        0x01,
        0x00,
        0x00,
        0x00,
        0x01,
        0x08,
        0x02,
        0x00,
        0x00,
        0x00,
        0x90,
        0x77,
        0x53,
        0xDE,
        0x00,
        0x00,
        0x00,
        0x0C,
        0x49,
        0x44,
        0x41,
        0x54,
        0x08,
        0xD7,
        0x63,
        0x60,
        0x60,
        0x60,
        0x00,
        0x00,
        0x00,
        0x04,
        0x00,
        0x01,
        0x27,
        0x34,
        0x27,
        0x0A,
        0x00,
        0x00,
        0x00,
        0x00,
        0x49,
        0x45,
        0x4E,
        0x44,
        0xAE,
        0x42,
        0x60,
        0x82,
      ]);

      final message = MessageView(
        id: 'msg-2',
        conversationId: 'conv-1',
        role: MessageRoleView.user,
        status: MessageStatusView.complete,
        parts: [
          MessagePartView(
            kind: MessagePartKindView.image,
            reference: testFile.path,
          ),
        ],
        createdAtMs: 0,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(body: MessageBubbleForTesting(message: message)),
        ),
      );

      expect(find.byType(Image), findsOneWidget);
      expect(find.text('Image unavailable'), findsNothing);

      await tempDir.delete(recursive: true);
    });
  });
}
