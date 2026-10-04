import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_composer.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/chat/chat_timeline.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

import 'chat_consolidation_ui_test.dart' show FakeConsolidationCore;

void main() {
  setUp(() => FlutterSecureStorage.setMockInitialValues({}));

  testWidgets('composer retains focus when scroll-to-bottom control appears', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(393, 852);
    addTearDown(tester.view.reset);
    final core = FakeConsolidationCore(
      conversations: const [
        ConversationView(
          id: 'c',
          title: 'Chat',
          promptPresetId: 'p',
          isPinned: false,
          isArchived: false,
          createdAtMs: 0,
          updatedAtMs: 0,
          lastActivityAtMs: 0,
        ),
      ],
      messages: List.generate(
        30,
        (i) => MessageView(
          id: 'm$i',
          conversationId: 'c',
          role: MessageRoleView.assistant,
          status: MessageStatusView.complete,
          createdAtMs: i,
          parts: [
            MessagePartView(
              kind: MessagePartKindView.text,
              text: i == 15
                  ? List.filled(100, 'Long checklist item').join('\n')
                  : 'Message $i',
            ),
          ],
        ),
      ),
    );
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: ChatPage(core: core, credentialStore: ProviderCredentialStore()),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Message 29'), findsOneWidget);
    final field = find.descendant(
      of: find.byType(ChatComposer),
      matching: find.byType(EditableText),
    );
    await tester.tap(
      find.descendant(
        of: find.byType(ChatComposer),
        matching: find.byType(TextField),
      ),
    );
    await tester.pump();
    final original = tester.state<EditableTextState>(field);
    expect(original.widget.focusNode.hasFocus, isTrue);
    final scroll = tester
        .widget<ChatTimeline>(find.byType(ChatTimeline))
        .scrollController;
    scroll.jumpTo(400);
    await tester.pumpAndSettle();
    expect(find.byTooltip('Scroll to bottom'), findsOneWidget);
    expect(tester.state<EditableTextState>(field), same(original));
    expect(original.widget.focusNode.hasFocus, isTrue);
    tester.view.viewInsets = const FakeViewPadding(bottom: 300);
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Scroll to bottom'));
    await tester.pumpAndSettle();
    expect(find.text('Message 29'), findsOneWidget);
    expect(tester.state<EditableTextState>(field), same(original));
    expect(original.widget.focusNode.hasFocus, isTrue);
    expect(tester.testTextInput.isVisible, isTrue);
  });

  testWidgets(
    'floating chrome clears messages through keyboard and edit growth',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(393, 852);
      tester.view.viewPadding = const FakeViewPadding(top: 32, bottom: 24);
      addTearDown(tester.view.reset);
      final messages = List.generate(
        30,
        (i) => MessageView(
          id: 'm$i',
          conversationId: 'c',
          role: MessageRoleView.user,
          status: MessageStatusView.complete,
          parts: [
            MessagePartView(kind: MessagePartKindView.text, text: 'Message $i'),
          ],
          createdAtMs: i,
        ),
      );
      final core = FakeConsolidationCore(
        conversations: [
          const ConversationView(
            id: 'c',
            promptPresetId: 'preset-1',
            title: 'A long conversation title for a narrow phone',
            isPinned: false,
            isArchived: false,
            createdAtMs: 0,
            updatedAtMs: 0,
            lastActivityAtMs: 0,
          ),
        ],
        messages: messages,
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          darkTheme: KeveraTheme.dark(),
          builder: (context, child) => MediaQuery(
            data: MediaQuery.of(context)
                .copyWith(textScaler: TextScaler.linear(1.3)),
            child: child!,
          ),
          home: ChatPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();
      ChatTimeline timeline() =>
          tester.widget<ChatTimeline>(find.byType(ChatTimeline));
      void expectLastVisible() {
        expect(
          tester.getBottomLeft(find.text('Message 29')).dy,
          lessThan(tester.getTopLeft(find.byType(ChatComposer)).dy),
        );
        expect(
          timeline().scrollController.position.extentBefore,
          closeTo(0, 1),
        );
        expect(tester.takeException(), isNull);
      }

      expect(tester.getTopLeft(find.byType(ChatTimeline)).dy, 0);
      expectLastVisible();
      final plus = find.byTooltip('More actions');
      expect(
        tester.getTopLeft(find.byType(TextField)).dx,
        greaterThan(tester.getBottomRight(plus).dx),
      );
      await tester.tap(plus);
      await tester.pumpAndSettle();
      expect(
        tester.getBottomLeft(find.text('Draft my next message')).dy,
        lessThan(tester.getTopLeft(plus).dy),
      );
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(find.text('Attach images'), findsNothing);
      expect(find.byType(ChatPage), findsOneWidget);
      await tester.tap(plus);
      await tester.pumpAndSettle();
      await tester.tapAt(const Offset(380, 300));
      await tester.pumpAndSettle();
      expect(find.text('Attach images'), findsNothing);

      await tester.tap(find.byType(TextField));
      tester.view.viewInsets = const FakeViewPadding(bottom: 300);
      await tester.enterText(
        find.byType(TextField),
        'one\ntwo\nthree\nfour\nfive',
      );
      await tester.pumpAndSettle();
      expect(
        tester.getBottomLeft(find.byType(ChatComposer)).dy,
        closeTo(544, 1),
      );
      expectLastVisible();
      await tester.tap(plus);
      await tester.pumpAndSettle();
      expect(
        tester.getBottomLeft(find.text('Draft my next message')).dy,
        lessThan(tester.getTopLeft(plus).dy),
      );
      await tester.tapAt(const Offset(380, 180));
      await tester.pumpAndSettle();

      final scroll = timeline().scrollController;
      scroll.jumpTo(400);
      await tester.pumpAndSettle();
      final readingOffset = scroll.offset;
      await tester.enterText(find.byType(TextField), 'short');
      await tester.pumpAndSettle();
      expect(scroll.offset, closeTo(readingOffset, 1));
      await tester.tap(find.byTooltip('Scroll to bottom'));
      await tester.pumpAndSettle();
      expectLastVisible();

      timeline().onEdit(
        MessageView(
          id: 'm29',
          conversationId: 'c',
          role: MessageRoleView.user,
          status: MessageStatusView.complete,
          createdAtMs: 29,
          parts: const [
            MessagePartView(kind: MessagePartKindView.text, text: 'Edit me'),
            MessagePartView(
              kind: MessagePartKindView.image,
              assetId: 'image',
              reference: '/missing-test-image.png',
            ),
          ],
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Save & Regenerate'), findsOneWidget);
      expectLastVisible();
      tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
      addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);
      await tester.pumpAndSettle();
      expectLastVisible();
      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
      tester.view.viewInsets = FakeViewPadding.zero;
      await tester.pumpAndSettle();
      expectLastVisible();
      scroll.jumpTo(scroll.position.maxScrollExtent);
      await tester.pumpAndSettle();
      expect(
        tester.getTopLeft(find.text('Message 0')).dy,
        greaterThan(tester.getBottomLeft(find.text('Select a provider')).dy),
      );
      expect(tester.takeException(), isNull);
    },
  );
  testWidgets('history anchor and first message stay below floating header', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(393, 852);
    tester.view.viewPadding = const FakeViewPadding(top: 32, bottom: 24);
    addTearDown(tester.view.reset);
    final core = FakeConsolidationCore(
      conversations: const [
        ConversationView(
          id: 'c',
          title: 'History',
          promptPresetId: 'preset-1',
          isPinned: false,
          isArchived: false,
          createdAtMs: 0,
          updatedAtMs: 0,
          lastActivityAtMs: 0,
        ),
      ],
      messages: List.generate(
        40,
        (i) => MessageView(
          id: 'm$i',
          conversationId: 'c',
          role: MessageRoleView.user,
          status: MessageStatusView.complete,
          createdAtMs: i,
          parts: [
            MessagePartView(
              kind: MessagePartKindView.text,
              text: i == 30
                  ? List.filled(100, 'Long checklist item').join('\n')
                  : 'History $i',
            ),
          ],
        ),
      ),
    );
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: ChatPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
          initialMessageId: 'm20',
        ),
      ),
    );
    await tester.pumpAndSettle();
    final scroll = tester
        .widget<ChatTimeline>(find.byType(ChatTimeline))
        .scrollController;
    final headerBottom = tester
        .getBottomLeft(find.text('Select a provider'))
        .dy;
    expect(scroll.offset, closeTo(0, 1));
    expect(
      tester.getTopLeft(find.text('History 20')).dy,
      greaterThan(headerBottom),
    );
    scroll.jumpTo(scroll.position.minScrollExtent);
    await tester.pumpAndSettle();
    expect(
      tester.getTopLeft(find.text('History 0')).dy,
      greaterThan(headerBottom),
    );
    await tester.tap(find.byTooltip('Scroll to bottom'));
    await tester.pumpAndSettle();
    expect(
      tester.getBottomLeft(find.text('History 39')).dy,
      lessThan(tester.getTopLeft(find.byType(ChatComposer)).dy),
    );
    await tester.pump(const Duration(seconds: 3));
    expect(tester.takeException(), isNull);
  });
}
