import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_composer.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/chat/widgets/chat_image_viewer.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'helpers/message_bubble_for_testing.dart';

class _AvatarCore implements KeveraCore {
  final Map<String, Completer<AssetView?>> requests = {};

  @override
  Future<AssetView?> getAsset({required String id}) {
    return (requests[id] ??= Completer<AssetView?>()).future;
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('Chat Pure Frontend Features', () {
    testWidgets('MessageBubble context menu has Copy text and Quote reply', (
      tester,
    ) async {
      final message = MessageView(
        id: 'msg-1',
        conversationId: 'conv-1',
        role: MessageRoleView.assistant,
        status: MessageStatusView.complete,
        parts: const [
          MessagePartView(
            kind: MessagePartKindView.text,
            text: 'Hello from Kevera Next!',
          ),
        ],
        createdAtMs: 0,
      );

      String? quotedText;
      String? copiedClipboardText;

      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (MethodCall methodCall) async {
          if (methodCall.method == 'Clipboard.setData') {
            final args = methodCall.arguments as Map<dynamic, dynamic>;
            copiedClipboardText = args['text'] as String?;
            return null;
          }
          return null;
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(
            body: MessageBubbleForTesting(
              message: message,
              onQuote: (text) => quotedText = text,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Verify overflow affordance is hidden in default unselected state
      expect(find.byIcon(Icons.more_horiz), findsNothing);

      // Tap non-interactive message bubble surface to select it and reveal temporary overflow affordance
      final bubbleFinder = find.byType(AnimatedContainer);
      await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
      await tester.pumpAndSettle();

      final moreButton = find.byIcon(Icons.more_horiz);
      expect(moreButton, findsOneWidget);
      await tester.tap(moreButton);
      await tester.pumpAndSettle();

      expect(find.text('Copy text'), findsOneWidget);
      expect(find.text('Quote reply'), findsOneWidget);

      // Tap Copy text
      await tester.tap(find.text('Copy text'));
      await tester.pumpAndSettle();

      expect(copiedClipboardText, equals('Hello from Kevera Next!'));

      // Reopen menu directly via long-press to tap Quote reply
      await tester.longPressAt(
        tester.getTopLeft(bubbleFinder) + const Offset(8, 8),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.text('Quote reply'));
      await tester.pumpAndSettle();

      expect(quotedText, equals('Hello from Kevera Next!'));
    });

    testWidgets('ChatComposer does not render clear button and handles text', (
      tester,
    ) async {
      final controller = TextEditingController(text: 'Initial message');
      final focusNode = FocusNode();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(
            body: ChatComposer(
              composer: controller,
              composerFocus: focusNode,
              isEditing: false,
              isGenerating: false,
              isLoading: false,
              retainedAssets: const [],
              pendingImagePaths: const [],
              onPickImages: () {},
              onCancelEdit: () {},
              onSaveEditOnly: () {},
              onSaveEditAndRegenerate: () {},
              onSendMessage: () {},
              onCancelGeneration: () {},
              onRemoveRetainedAsset: (_) {},
              onRemovePendingImage: (_) {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byIcon(Icons.cancel), findsNothing);
      expect(controller.text, equals('Initial message'));
    });

    testWidgets('CharacterAvatar displays monogram for character', (
      tester,
    ) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: const Scaffold(
            body: CharacterAvatar(assetId: null, name: 'Alice', size: 40),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('A'), findsOneWidget);
    });

    testWidgets('CharacterAvatar discards stale asset resolutions', (
      tester,
    ) async {
      final tempDirectory = Directory.systemTemp.createTempSync(
        'kevera-avatar-test-',
      );
      addTearDown(() => tempDirectory.deleteSync(recursive: true));
      final pngBytes = base64Decode(
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
      );
      final firstFile = File('${tempDirectory.path}/first.png')
        ..writeAsBytesSync(pngBytes);
      final secondFile = File('${tempDirectory.path}/second.png')
        ..writeAsBytesSync(pngBytes);
      final core = _AvatarCore();

      Widget build(String assetId) {
        return MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(
            body: CharacterAvatar(
              core: core,
              assetId: assetId,
              name: 'Alice',
              size: 40,
            ),
          ),
        );
      }

      await tester.pumpWidget(build('asset-first'));
      await tester.pumpWidget(build('asset-second'));
      core.requests['asset-second']!.complete(
        AssetView(
          id: 'asset-second',
          mimeType: 'image/png',
          byteSize: BigInt.from(pngBytes.length),
          width: 1,
          height: 1,
          displayPath: secondFile.path,
        ),
      );
      await tester.pump();

      var image = tester.widget<Image>(find.byType(Image));
      expect(
        ((image.image as ResizeImage).imageProvider as FileImage).file.path,
        secondFile.path,
      );

      core.requests['asset-first']!.complete(
        AssetView(
          id: 'asset-first',
          mimeType: 'image/png',
          byteSize: BigInt.from(pngBytes.length),
          width: 1,
          height: 1,
          displayPath: firstFile.path,
        ),
      );
      await tester.pump();

      image = tester.widget<Image>(find.byType(Image));
      expect(
        ((image.image as ResizeImage).imageProvider as FileImage).file.path,
        secondFile.path,
      );
    });

    testWidgets(
      'MessageBubble displays inline Continue button for last completed assistant message and invokes callback on tap',
      (tester) async {
        var continued = false;
        final message = MessageView(
          id: 'msg-ast-1',
          conversationId: 'conv-1',
          role: MessageRoleView.assistant,
          status: MessageStatusView.complete,
          parts: const [
            MessagePartView(
              kind: MessagePartKindView.text,
              text: 'Here is the story continuation.',
            ),
          ],
          createdAtMs: 1000,
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: Scaffold(
              body: MessageBubbleForTesting(
                message: message,
                isLastAssistantMessage: true,
                onContinue: () => continued = true,
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        // The inline Continue button should be visible directly on the bubble
        final continueButton = find.widgetWithText(KeButton, 'Continue');
        expect(continueButton, findsOneWidget);

        await tester.tap(continueButton);
        await tester.pumpAndSettle();
        expect(continued, isTrue);
      },
    );

    testWidgets(
      'MessageBubble does not display inline Continue button for non-last assistant message',
      (tester) async {
        final message = MessageView(
          id: 'msg-ast-historical',
          conversationId: 'conv-1',
          role: MessageRoleView.assistant,
          status: MessageStatusView.complete,
          parts: const [
            MessagePartView(
              kind: MessagePartKindView.text,
              text: 'Old response.',
            ),
          ],
          createdAtMs: 500,
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: Scaffold(
              body: MessageBubbleForTesting(
                message: message,
                isLastAssistantMessage: false,
                onContinue: () {},
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.widgetWithText(KeButton, 'Continue'), findsNothing);
      },
    );

    testWidgets('MessageBubble action row only occupies space while selected', (
      tester,
    ) async {
      final message = MessageView(
        id: 'msg-1',
        conversationId: 'conv-1',
        role: MessageRoleView.assistant,
        status: MessageStatusView.complete,
        parts: const [
          MessagePartView(
            kind: MessagePartKindView.text,
            text: 'A fixed response text.',
          ),
        ],
        createdAtMs: 0,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(
            body: SingleChildScrollView(
              child: MessageBubbleForTesting(message: message),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final bubbleFinder = find.byType(MessageBubble);
      final initialHeight = tester.getSize(bubbleFinder).height;

      // Tap to select
      await tester.tap(find.text('A fixed response text.'));
      await tester.pumpAndSettle();

      final selectedHeight = tester.getSize(bubbleFinder).height;
      expect(selectedHeight, closeTo(initialHeight + 48, 0.01));
      final actions = find.byTooltip('Message actions');
      expect(actions, findsOneWidget);
      final size = tester.getSize(actions);
      expect(size.width, greaterThanOrEqualTo(48));
      expect(size.height, greaterThanOrEqualTo(48));
      // Separate taps must not invoke SelectableText's double-tap selection.
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tap(find.text('A fixed response text.'));
      await tester.pumpAndSettle();
      expect(actions, findsNothing);
      expect(tester.getSize(bubbleFinder).height, initialHeight);
    });

    testWidgets('ChatImageViewer renders InteractiveViewer and close button', (
      tester,
    ) async {
      final testFile =
          File('${Directory.systemTemp.path}/test_bubble_image.png')
            ..writeAsBytesSync(
              base64Decode(
                'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
              ),
            );
      addTearDown(() {
        if (testFile.existsSync()) testFile.deleteSync();
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(body: ChatImageViewer(imagePath: testFile.path)),
        ),
      );
      await tester.pump();

      expect(find.byType(InteractiveViewer), findsOneWidget);
      expect(find.byIcon(Icons.close), findsOneWidget);
    });

    testWidgets('MessageBubble renders image part with file image', (
      tester,
    ) async {
      final testFile =
          File('${Directory.systemTemp.path}/test_bubble_image.png')
            ..writeAsBytesSync(
              base64Decode(
                'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
              ),
            );
      addTearDown(() {
        if (testFile.existsSync()) testFile.deleteSync();
      });

      final message = MessageView(
        id: 'msg-img',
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
          theme: KeveraTheme.light(),
          home: Scaffold(body: MessageBubbleForTesting(message: message)),
        ),
      );
      await tester.pump();

      final imageFinder = find.byType(Image);
      expect(imageFinder, findsOneWidget);
      final imageWidget = tester.widget<Image>(imageFinder);
      expect(
        ((imageWidget.image as ResizeImage).imageProvider as FileImage)
            .file
            .path,
        equals(testFile.path),
      );
    });
  });
}
