import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';

import 'helpers/message_bubble_for_testing.dart';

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
    // The missing file is reported by the asynchronous image load.
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 100)),
    );
    await tester.pump();

    expect(find.text('Image unavailable'), findsOneWidget);
    expect(find.byIcon(Icons.broken_image_outlined), findsOneWidget);
  });

  testWidgets('renders Image.file when image file exists on disk', (
    tester,
  ) async {
    await tester.runAsync(() async {
      final tempDir = await Directory.systemTemp.createTemp('attachment_test');
      final testFile = File('${tempDir.path}/test.png');
      addTearDown(() => tempDir.deleteSync(recursive: true));
      await testFile.writeAsBytes(
        base64Decode(
          'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
        ),
      );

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

      final image = tester.widget<Image>(find.byType(Image));
      expect(
        ((image.image as ResizeImage).imageProvider as FileImage).file.path,
        testFile.path,
      );
    });
  });
}
