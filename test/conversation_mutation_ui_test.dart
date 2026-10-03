import 'package:flutter/gestures.dart' show kDoubleTapTimeout;
import 'package:kevera_next/ui_kit/ui_kit.dart';
import 'package:kevera_next/chat/chat_timeline.dart';

import 'dart:async';

import 'package:kevera_next/chat/chat_generation_monitor.dart';

import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/chat/chat_page.dart';

import 'helpers/message_bubble_for_testing.dart';

import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';

import 'toast_test_support.dart';

void main() {
  setUpToastMock();
  testWidgets(
    'Tapping message text reveals direct actions below a compact bubble',
    (tester) async {
      tester.view.physicalSize = const Size(390, 844);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      for (final role in [MessageRoleView.user, MessageRoleView.assistant]) {
        var actionCalls = 0;
        final message = MessageView(
          id: role.name,
          conversationId: 'conv-1',
          role: role,
          status: MessageStatusView.complete,
          parts: const [
            MessagePartView(
              kind: MessagePartKindView.text,
              text: 'Tap this text',
            ),
          ],
          createdAtMs: 0,
        );
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: MessageBubbleForTesting(
                message: message,
                onEdit: () => actionCalls++,
                onRegenerate: () => actionCalls++,
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        final bubble = find.byType(AnimatedContainer);
        final collapsedSize = tester.getSize(bubble);
        if (role == MessageRoleView.user) {
          expect(collapsedSize.height, lessThan(70));
          expect(collapsedSize.width, lessThan(390));
        }
        final action = find.byTooltip(
          role == MessageRoleView.user ? 'Edit message' : 'Regenerate',
        );
        expect(action, findsNothing);
        await tester.tap(find.text('Tap this text'));
        await tester.pumpAndSettle();
        expect(action, findsOneWidget);
        expect(tester.getSize(bubble), collapsedSize);
        expect(
          tester.getTopLeft(action).dy,
          greaterThanOrEqualTo(tester.getBottomLeft(bubble).dy),
        );
        expect(tester.getSize(action).shortestSide, greaterThanOrEqualTo(48));
        await tester.tap(action);
        await tester.pumpAndSettle();
        expect(actionCalls, 1);
        expect(find.byType(BottomSheet), findsNothing);
        // These are single taps, independent of the button's animation duration.
        await tester.pump(kDoubleTapTimeout);
        await tester.tap(find.text('Tap this text'));
        await tester.pumpAndSettle();
        expect(action, findsNothing);
        expect(tester.takeException(), isNull);
      }
    },
  );

  testWidgets(
    'Chat attachments expand to bubble width and still open the viewer',
    (tester) async {
      tester.view.physicalSize = const Size(390, 844);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final directory = Directory.systemTemp.createTempSync('chat-image-');
      addTearDown(() => directory.deleteSync(recursive: true));
      final file = File('${directory.path}/small.png');
      await tester.runAsync(() async {
        final recorder = ui.PictureRecorder();
        Canvas(recorder).drawRect(
          const Rect.fromLTWH(0, 0, 80, 40),
          Paint()..color = Colors.blue,
        );
        final picture = recorder.endRecording();
        final image = await picture.toImage(80, 40);
        final png = await image.toByteData(format: ui.ImageByteFormat.png);
        file.writeAsBytesSync(png!.buffer.asUint8List());
        image.dispose();
        picture.dispose();
      });
      await tester.pumpWidget(const MaterialApp(home: SizedBox()));
      await tester.runAsync(
        () => precacheImage(
          FileImage(file),
          tester.element(find.byType(MaterialApp)),
        ),
      );
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: MessageBubbleForTesting(
              message: MessageView(
                id: 'image',
                conversationId: 'conv-1',
                role: MessageRoleView.user,
                status: MessageStatusView.complete,
                parts: [
                  MessagePartView(
                    kind: MessagePartKindView.image,
                    reference: file.path,
                  ),
                ],
                createdAtMs: 0,
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      final image = find.byType(Image);
      final size = tester.getSize(image);
      expect(size.width, greaterThan(320));
      expect(size.aspectRatio, closeTo(2, 0.01));
      await tester.tap(image);
      await tester.pumpAndSettle();
      expect(find.byType(InteractiveViewer), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('User message shows edit and delete actions in context menu', (
    tester,
  ) async {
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

    // Context menu overflow affordance is revealed on interaction
    final bubbleFinder = find.byType(AnimatedContainer);
    await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
    await tester.pumpAndSettle();

    expect(find.byTooltip('Message actions'), findsOneWidget);
    await tester.tap(find.byTooltip('Message actions'));
    await tester.pumpAndSettle();

    expect(find.text('Edit message'), findsOneWidget);
    expect(find.text('Delete from here'), findsOneWidget);
    expect(find.text('Regenerate'), findsNothing);

    await tester.tap(find.text('Edit message'));
    await tester.pumpAndSettle();
    expect(editCalled, isTrue);

    await tester.tap(find.byTooltip('Message actions'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Delete from here'));
    await tester.pumpAndSettle();
    expect(deleteCalled, isTrue);
  });

  testWidgets(
    'Complete assistant message shows regenerate and delete actions in context menu',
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
              isLastAssistantMessage: true,
              onRegenerate: () => regenerateCalled = true,
              onDelete: () => deleteCalled = true,
            ),
          ),
        ),
      );

      final bubbleFinder = find.byType(AnimatedContainer);
      await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
      await tester.pumpAndSettle();

      expect(find.byTooltip('Message actions'), findsOneWidget);
      await tester.tap(find.byTooltip('Message actions'));
      await tester.pumpAndSettle();

      expect(find.text('Regenerate'), findsOneWidget);
      expect(find.text('Delete response'), findsOneWidget);
      expect(find.text('Edit message'), findsNothing);

      await tester.tap(find.text('Regenerate'));
      await tester.pumpAndSettle();
      expect(regenerateCalled, isTrue);

      await tester.tap(find.byTooltip('Message actions'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Delete response'));
      await tester.pumpAndSettle();
      expect(deleteCalled, isTrue);
    },
  );

  testWidgets(
    'Failed, interrupted, and cancelled assistant messages show Retry button directly',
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
        expect(find.widgetWithText(KeButton, 'Retry'), findsOneWidget);
        expect(find.byIcon(Icons.refresh), findsNothing);

        await tester.tap(find.widgetWithText(KeButton, 'Retry'));
        await tester.pump();
        expect(retryCalled, isTrue);
      }
    },
  );

  testWidgets('Persisted tool calls and results remain visible', (
    tester,
  ) async {
    const message = MessageView(
      id: 'msg-tool',
      conversationId: 'conv-1',
      role: MessageRoleView.assistant,
      status: MessageStatusView.complete,
      parts: [
        MessagePartView(
          kind: MessagePartKindView.toolCall,
          name: 'execute_command',
        ),
        MessagePartView(
          kind: MessagePartKindView.toolResult,
          name: 'execute_command',
        ),
      ],
      createdAtMs: 0,
    );

    await tester.pumpWidget(
      const MaterialApp(
        home: Scaffold(body: MessageBubbleForTesting(message: message)),
      ),
    );

    expect(find.text('Tool requested: execute_command'), findsOneWidget);
    expect(find.text('Tool completed: execute_command'), findsOneWidget);
  });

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

    expect(find.byTooltip('Message actions'), findsNothing);
    expect(editCalled, isFalse);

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

    expect(find.byTooltip('Message actions'), findsNothing);
    expect(regenerateCalled, isFalse);
  });

  testWidgets(
    'Edit failure preserves draft in composer and keeps editing banner',
    (tester) async {
      FlutterSecureStorage.setMockInitialValues({});
      final core = FakeKeveraCore(
        conversations: [
          const ConversationView(
            id: 'conv-1',
            title: 'Chat 1',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
          ),
        ],
        messages: [
          const MessageView(
            id: 'msg-u1',
            conversationId: 'conv-1',
            role: MessageRoleView.user,
            status: MessageStatusView.complete,
            parts: [
              MessagePartView(
                kind: MessagePartKindView.text,
                text: 'Initial draft',
              ),
            ],
            createdAtMs: 0,
          ),
        ],
        onEditUserMessage: (convId, msgId, text) async {
          throw const CoreError(
            kind: CoreErrorKind.conversationBusy,
            code: 'conversation_busy',
            debugContext: 'busy',
          );
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ChatPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Tap message actions and tap "Edit message"
      final bubbleFinder = find.byType(AnimatedContainer).first;
      await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Message actions').first);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Edit message'));
      await tester.pumpAndSettle();

      expect(find.text('Editing message'), findsOneWidget);

      // Modify the text in composer
      await tester.enterText(find.byType(TextField), 'Modified draft content');
      await tester.pumpAndSettle();

      // Tap "Save only"
      await tester.tap(find.text('Save only'));
      await tester.pumpAndSettle();

      // Core failed -> error toast must be shown
      expectToast('A generation is already running. Stop it first.');

      // Crucial invariant: edit banner and modified draft text MUST still be preserved!
      expect(find.text('Editing message'), findsOneWidget);
      expect(find.text('Modified draft content'), findsOneWidget);
    },
  );

  testWidgets(
    'Continued assistant reply opens as one text in the full-screen editor',
    (tester) async {
      FlutterSecureStorage.setMockInitialValues({});
      final edits = <List<String>>[];
      final core = FakeKeveraCore(
        conversations: [
          const ConversationView(
            id: 'conv-1',
            title: 'Chat 1',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
          ),
        ],
        messages: [
          const MessageView(
            id: 'msg-a1',
            conversationId: 'conv-1',
            role: MessageRoleView.assistant,
            status: MessageStatusView.complete,
            parts: [
              MessagePartView(kind: MessagePartKindView.text, text: 'Once'),
              MessagePartView(kind: MessagePartKindView.text, text: ' upon'),
            ],
            createdAtMs: 0,
          ),
        ],
        onEditAssistantMessage: (convId, msgId, text) async {
          edits.add([convId, msgId, text]);
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ChatPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final bubbleFinder = find.byType(AnimatedContainer).first;
      await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Edit message'));
      await tester.pumpAndSettle();

      final field = tester.widget<TextField>(find.byType(TextField).last);
      expect(field.controller!.text, 'Once upon');

      await tester.enterText(find.byType(TextField).last, 'Once upon a time');
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      expect(edits, [
        ['conv-1', 'msg-a1', 'Once upon a time'],
      ]);
      expect(find.text('Save'), findsNothing);
    },
  );

  testWidgets(
    'Delete confirmation renders external tool side-effect warning when downstream tools exist',
    (tester) async {
      FlutterSecureStorage.setMockInitialValues({});
      final core = FakeKeveraCore(
        conversations: [
          const ConversationView(
            id: 'conv-1',
            title: 'Chat 1',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
          ),
        ],
        messages: [
          const MessageView(
            id: 'msg-u1',
            conversationId: 'conv-1',
            role: MessageRoleView.user,
            status: MessageStatusView.complete,
            parts: [
              MessagePartView(
                kind: MessagePartKindView.text,
                text: 'Trigger tool',
              ),
            ],
            createdAtMs: 0,
          ),
          const MessageView(
            id: 'msg-a1',
            conversationId: 'conv-1',
            role: MessageRoleView.assistant,
            status: MessageStatusView.complete,
            parts: [
              MessagePartView(
                kind: MessagePartKindView.toolCall,
                name: 'execute_command',
              ),
            ],
            createdAtMs: 1,
          ),
        ],
        mutationImpact: const MutationImpactView(hasToolActivity: true),
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ChatPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Tap message actions and tap "Delete from here"
      final bubbleFinder = find
          .descendant(
            of: find.byKey(const ValueKey('msg-u1')),
            matching: find.byType(AnimatedContainer),
          )
          .first;
      await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Message actions'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Delete from here'));
      await tester.pumpAndSettle();

      // Check dialog content has the tool warning
      expect(find.text('Delete from here?'), findsOneWidget);
      expect(
        find.textContaining(
          'External tool actions that already happened will not be undone.',
        ),
        findsOneWidget,
      );

      // Dismiss dialog
      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
    },
  );

  testWidgets(
    'Delete confirmation renders standard message when no downstream tools exist',
    (tester) async {
      FlutterSecureStorage.setMockInitialValues({});
      final core = FakeKeveraCore(
        conversations: [
          const ConversationView(
            id: 'conv-1',
            title: 'Chat 1',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
          ),
        ],
        messages: [
          const MessageView(
            id: 'msg-u1',
            conversationId: 'conv-1',
            role: MessageRoleView.user,
            status: MessageStatusView.complete,
            parts: [
              MessagePartView(
                kind: MessagePartKindView.text,
                text: 'Plain text',
              ),
            ],
            createdAtMs: 0,
          ),
          const MessageView(
            id: 'msg-a1',
            conversationId: 'conv-1',
            role: MessageRoleView.assistant,
            status: MessageStatusView.complete,
            parts: [
              MessagePartView(
                kind: MessagePartKindView.text,
                text: 'Plain answer',
              ),
            ],
            createdAtMs: 1,
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ChatPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Tap message actions and tap "Delete from here"
      final bubbleFinder = find
          .descendant(
            of: find.byKey(const ValueKey('msg-u1')),
            matching: find.byType(AnimatedContainer),
          )
          .first;
      await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Message actions'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Delete from here'));
      await tester.pumpAndSettle();

      expect(find.text('Delete from here?'), findsOneWidget);
      expect(
        find.text(
          'Delete this message and all subsequent messages in the conversation?',
        ),
        findsOneWidget,
      );
      expect(
        find.textContaining(
          'External tool actions that already happened will not be undone.',
        ),
        findsNothing,
      );
    },
  );

  testWidgets('Mutation impact query failure aborts delete and shows error', (
    tester,
  ) async {
    FlutterSecureStorage.setMockInitialValues({});
    var deleteCalled = false;
    final core = FakeKeveraCore(
      conversations: [
        const ConversationView(
          id: 'conv-1',
          title: 'Chat 1',
          isPinned: false,
          isArchived: false,
          createdAtMs: 0,
          updatedAtMs: 0,
          lastActivityAtMs: 0,
          promptPresetId: 'preset-1',
        ),
      ],
      messages: [
        const MessageView(
          id: 'msg-u1',
          conversationId: 'conv-1',
          role: MessageRoleView.user,
          status: MessageStatusView.complete,
          parts: [
            MessagePartView(
              kind: MessagePartKindView.text,
              text: 'User message',
            ),
          ],
          createdAtMs: 0,
        ),
      ],
      inspectMutationImpactError: const CoreError(
        kind: CoreErrorKind.storage,
        code: 'storage_operation_failed',
        debugContext: 'db error',
      ),
      onDeleteMessageAndSubsequent: (convId, msgId) async {
        deleteCalled = true;
      },
    );

    await tester.pumpWidget(
      MaterialApp(
        home: ChatPage(core: core, credentialStore: ProviderCredentialStore()),
      ),
    );
    await tester.pumpAndSettle();

    // Tap message actions and tap "Delete from here"
    final bubbleFinder = find.byType(AnimatedContainer).first;
    await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Message actions').first);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Delete from here'));
    await tester.pumpAndSettle();

    // Deletion dialog must NOT be shown
    expect(find.text('Delete from here?'), findsNothing);
    // Error toast must be shown
    expectToast('Could not access local app data.');
    expect(deleteCalled, isFalse);
  });

  testWidgets(
    'Mutation impact query failure aborts edit save and shows error',
    (tester) async {
      FlutterSecureStorage.setMockInitialValues({});
      var editCalled = false;
      final core = FakeKeveraCore(
        conversations: [
          const ConversationView(
            id: 'conv-1',
            title: 'Chat 1',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
          ),
        ],
        messages: [
          const MessageView(
            id: 'msg-u1',
            conversationId: 'conv-1',
            role: MessageRoleView.user,
            status: MessageStatusView.complete,
            parts: [
              MessagePartView(
                kind: MessagePartKindView.text,
                text: 'Initial draft',
              ),
            ],
            createdAtMs: 0,
          ),
        ],
        inspectMutationImpactError: const CoreError(
          kind: CoreErrorKind.storage,
          code: 'storage_operation_failed',
          debugContext: 'storage',
        ),
        onEditUserMessage: (convId, msgId, text) async {
          editCalled = true;
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ChatPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Tap message actions and tap "Edit message"
      final bubbleFinder = find.byType(AnimatedContainer).first;
      await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Message actions').first);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Edit message'));
      await tester.pumpAndSettle();

      expect(find.text('Editing message'), findsOneWidget);

      // Tap "Save only"
      await tester.tap(find.text('Save only'));
      await tester.pumpAndSettle();

      // Error shown, still in editing mode, edit was not performed
      expectToast('Could not access local app data.');
      expect(find.text('Editing message'), findsOneWidget);
      expect(editCalled, isFalse);
    },
  );

  testWidgets('Terminal persistence failure reaches application presentation', (
    tester,
  ) async {
    FlutterSecureStorage.setMockInitialValues({});
    final channelCalls = <MethodCall>[];
    const channel = MethodChannel('kevera/platform/generation_presentation');
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (call) async {
          channelCalls.add(call);
          return null;
        });

    GenerationPlatformBridge.instance.resetForTesting();

    final controller = StreamController<GenerationEvent>();
    final core = FakeKeveraCore(
      conversations: [
        const ConversationView(
          id: 'conv-1',
          title: 'Chat 1',
          isPinned: false,
          isArchived: false,
          createdAtMs: 0,
          updatedAtMs: 0,
          lastActivityAtMs: 0,
          promptPresetId: 'preset-1',
        ),
      ],
      messages: [
        const MessageView(
          id: 'asst-1',
          conversationId: 'conv-1',
          role: MessageRoleView.assistant,
          status: MessageStatusView.generating,
          parts: [],
          createdAtMs: 1,
        ),
      ],
      onSendMessage: (convId, text, paths) => controller.stream,
    );

    final monitor = ChatGenerationMonitor(
      core: core,
      credentials: ProviderCredentialStore(),
    );
    await monitor.start();
    addTearDown(monitor.dispose);

    await tester.pumpWidget(
      MaterialApp(
        home: ChatPage(core: core, credentialStore: ProviderCredentialStore()),
      ),
    );
    await tester.pumpAndSettle();

    // Enter text and send
    await tester.enterText(find.byType(TextField), 'Hello');
    await tester.tap(find.byIcon(Icons.arrow_upward));
    await tester.pump();

    // Emit Started
    controller.add(
      const GenerationEvent.started(
        generationId: 'gen-error-1',
        assistantMessageId: 'asst-1',
      ),
    );
    controller.add(
      const GenerationEvent.textDelta(
        generationId: 'gen-error-1',
        assistantMessageId: 'asst-1',
        delta: 'recoverable text',
      ),
    );
    // Emit the error before the next frame flushes the Started event.
    controller.addError(
      const CoreError(
        kind: CoreErrorKind.storage,
        code: 'storage_operation_failed',
        debugContext: 'storage degraded',
      ),
    );
    await tester.pump();
    await tester.pump();

    // Should show error in UI
    expectToast('Could not access local app data.');
    expect(
      tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.text,
      'recoverable text',
    );

    final terminalCalls = channelCalls
        .where(
          (c) =>
              c.method == 'updatePresentation' &&
              (c.arguments as Map)['terminal'] == true,
        )
        .toList();
    expect(terminalCalls, isNotEmpty);
    expect((terminalCalls.last.arguments as Map)['phase'], 'failed');

    await controller.close();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, null);
    GenerationPlatformBridge.instance.resetForTesting();
  });

  testWidgets(
    'Pre-start edit regeneration error restores editing context and attachments',
    (tester) async {
      FlutterSecureStorage.setMockInitialValues({});
      final controller = StreamController<GenerationEvent>();
      final core = FakeKeveraCore(
        conversations: [
          const ConversationView(
            id: 'conv-1',
            title: 'Chat 1',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
            promptPresetId: 'preset-1',
          ),
        ],
        messages: [
          const MessageView(
            id: 'msg-u1',
            conversationId: 'conv-1',
            role: MessageRoleView.user,
            status: MessageStatusView.complete,
            parts: [
              MessagePartView(
                kind: MessagePartKindView.text,
                text: 'Initial draft',
              ),
              MessagePartView(
                kind: MessagePartKindView.image,
                assetId: 'asset-1',
                reference: '/missing/test-image.png',
              ),
            ],
            createdAtMs: 0,
          ),
        ],
        onEditUserMessageAndRegenerate: (
          convId,
          messageId,
          text,
          retainedIds,
          newPaths,
        ) => controller.stream,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: ChatPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final bubbleFinder = find.byType(AnimatedContainer).first;
      await tester.tapAt(tester.getTopLeft(bubbleFinder) + const Offset(8, 8));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Message actions').first);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Edit message'));
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField), 'Modified draft');
      await tester.tap(find.byTooltip('Save & Regenerate'));
      await tester.pump();

      controller.addError(
        const CoreError(
          kind: CoreErrorKind.storage,
          code: 'storage_operation_failed',
          debugContext: 'pre-start failure',
        ),
      );
      await tester.pump();
      await tester.pump();

      expectToast('Could not access local app data.');
      expect(find.text('Editing message'), findsOneWidget);
      expect(find.text('Modified draft'), findsOneWidget);

      await tester.tap(find.text('Save only'));
      await tester.pumpAndSettle();
      expect(core.lastRetainedAssetIds, ['asset-1']);

      await controller.close();
    },
  );
}

class FakeKeveraCore implements KeveraCore {
  FakeKeveraCore({
    this.conversations = const [],
    this.messages = const [],
    this.providerSummaryView = const ProviderSummaryView(
      kind: ProviderKindView.unconfigured,
      model: 'mock-model',
    ),
    this.mutationImpact = const MutationImpactView(hasToolActivity: false),
    this.inspectMutationImpactError,
    this.onEditUserMessage,
    this.onDeleteMessageAndSubsequent,
    this.onSendMessage,
    this.onEditUserMessageAndRegenerate,
    this.onEditAssistantMessage,
  });

  final List<ConversationView> conversations;
  final List<MessageView> messages;
  final ProviderSummaryView providerSummaryView;
  final MutationImpactView mutationImpact;
  final Object? inspectMutationImpactError;
  final Future<void> Function(
    String conversationId,
    String userMessageId,
    String text,
  )?
  onEditUserMessage;
  final Future<void> Function(String conversationId, String messageId)?
  onDeleteMessageAndSubsequent;
  final Stream<GenerationEvent> Function(
    String conversationId,
    String text,
    List<String> imagePaths,
  )?
  onSendMessage;
  final Stream<GenerationEvent> Function(
    String conversationId,
    String userMessageId,
    String text,
    List<String> retainedAssetIds,
    List<String> newImagePaths,
  )?
  onEditUserMessageAndRegenerate;
  final Future<void> Function(
    String conversationId,
    String assistantMessageId,
    String text,
  )?
  onEditAssistantMessage;
  List<String>? lastRetainedAssetIds;

  @override
  Future<List<ConversationView>> listConversations() async => conversations;

  @override
  Future<List<MessageView>> loadMessages({
    required String conversationId,
  }) async => messages;

  @override
  Future<ProviderSummaryView> providerSummary() async => providerSummaryView;

  @override
  Future<List<McpServerView>> listMcpServers() async => const [];

  @override
  Future<MutationImpactView> inspectMutationImpact({
    required String conversationId,
    String? fromMessageId,
  }) async {
    if (inspectMutationImpactError != null) {
      throw inspectMutationImpactError!;
    }
    return mutationImpact;
  }

  final updates = StreamController<GenerationWatchUpdate>.broadcast();
  int revision = 0;
  int subscriptions = 0;
  final recoverySnapshots = <String, GenerationSnapshot>{};
  @override
  Future<String> createGenerationSubscription() async =>
      'watch-${subscriptions++}';
  @override
  Future<void> unwatchGenerations({required String subscriptionId}) async {}
  @override
  Stream<GenerationWatchUpdate> watchGenerations({
    required String subscriptionId,
  }) => Stream.multi((controller) {
    final subscription = updates.stream.listen(
      controller.add,
      onError: controller.addError,
    );
    controller.add(
      GenerationWatchUpdate.snapshot(
        revision: BigInt.from(revision),
        generations: recoverySnapshots.values.toList(),
      ),
    );
    controller.onCancel = subscription.cancel;
  });
  @override
  Future<List<GenerationSnapshot>> takeCompletedGenerations() async => [];

  Future<String> forwardGeneration(
    String conversationId,
    Stream<GenerationEvent> events, {
    String operation = 'send',
  }) {
    final started = Completer<String>();
    String? generationId;
    String messageId = '';
    var status = 'preparing';
    var text = '';
    var reasoning = '';
    CoreError? terminalError;
    var terminalPersisted = false;
    void publish(GenerationEvent event) {
      event.whenOrNull(
        started: (id, message) {
          generationId = id;
          messageId = message;
          status = 'running';
        },
        textDelta: (_, _, delta) => text += delta,
        reasoningDelta: (_, _, delta) => reasoning += delta,
        completed: (_, _) {
          status = 'completed';
          terminalPersisted = true;
        },
        cancelled: (_, _) {
          status = 'cancelled';
          terminalPersisted = true;
        },
        failed: (_, _, error, persisted) {
          status = 'failed';
          terminalError = error;
          terminalPersisted = persisted;
        },
      );
      final currentRevision = BigInt.from(++revision);
      recoverySnapshots[conversationId] = GenerationSnapshot(
        revision: currentRevision,
        generationId: generationId!,
        conversationId: conversationId,
        assistantMessageId: messageId,
        operation: operation,
        status: status,
        phase: 'generating',
        terminalPersisted: terminalPersisted,
        text: terminalPersisted ? '' : text,
        reasoning: terminalPersisted ? '' : reasoning,
        error: terminalError,
      );
      updates.add(
        GenerationWatchUpdate.event(
          revision: currentRevision,
          conversationId: conversationId,
          event: event,
        ),
      );
    }

    events.listen(
      (event) {
        publish(event);
        if (event is GenerationEvent_Started && !started.isCompleted) {
          started.complete(event.generationId);
        }
      },
      onError: (Object error, StackTrace stack) {
        if (!started.isCompleted) {
          started.completeError(error, stack);
          return;
        }
        publish(
          GenerationEvent.failed(
            terminalPersisted: false,
            generationId: generationId!,
            assistantMessageId: messageId,
            error: error as CoreError,
          ),
        );
      },
      onDone: () {
        if (!started.isCompleted) started.complete('mock-generation');
      },
    );
    return started.future;
  }

  @override
  Future<String> sendMessage({
    required String conversationId,
    required String text,
    required List<String> imagePaths,
  }) {
    return forwardGeneration(
      conversationId,
      onSendMessage?.call(conversationId, text, imagePaths) ??
          const Stream.empty(),
    );
  }

  @override
  Future<void> editUserMessage({
    required String conversationId,
    required String userMessageId,
    required String text,
    required List<String> retainedAssetIds,
    required List<String> newImagePaths,
  }) async {
    lastRetainedAssetIds = retainedAssetIds;
    if (onEditUserMessage != null) {
      await onEditUserMessage!(conversationId, userMessageId, text);
    }
  }

  @override
  Future<void> editAssistantMessage({
    required String conversationId,
    required String assistantMessageId,
    required String text,
  }) async {
    await onEditAssistantMessage?.call(
      conversationId,
      assistantMessageId,
      text,
    );
  }

  @override
  Future<String> editUserMessageAndRegenerate({
    required String conversationId,
    required String userMessageId,
    required String text,
    required List<String> retainedAssetIds,
    required List<String> newImagePaths,
  }) {
    return forwardGeneration(
      conversationId,
      onEditUserMessageAndRegenerate?.call(
            conversationId,
            userMessageId,
            text,
            retainedAssetIds,
            newImagePaths,
          ) ??
          const Stream.empty(),
      operation: 'edit',
    );
  }

  @override
  Future<void> deleteMessageAndSubsequent({
    required String conversationId,
    required String messageId,
  }) async {
    if (onDeleteMessageAndSubsequent != null) {
      await onDeleteMessageAndSubsequent!(conversationId, messageId);
    }
  }

  @override
  Future<bool> cancelGeneration({required String generationId}) async => true;

  @override
  Future<bool> cancelConversationGeneration({
    required String conversationId,
  }) async => true;

  @override
  Future<List<SwipeGroupView>> listSwipeGroups({
    required String conversationId,
  }) async => [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}
