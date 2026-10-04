import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/conversations/conversation_list_page.dart';
import 'package:kevera_next/conversations/conversation_row.dart';
import 'package:kevera_next/search/local_search_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

import 'conversation_management_ui_test.dart' show FakeManagementKeveraCore;

import 'toast_test_support.dart';

class _LayoutCore extends FakeManagementKeveraCore {
  _LayoutCore()
    : super(
        activeSummaries: List.generate(
          24,
          (index) => ConversationSummaryView(
            id: '$index',
            promptPresetId: 'default',
            promptPresetName: 'Default',
            title: 'A very long conversation title number $index',
            characterName: 'A character with a very long name',
            isPinned: index == 0,
            isArchived: false,
            createdAtMs: 1000,
            lastActivityAtMs: 2000,
            lastMessagePreview:
                'A long message preview that must stay on one line.',
          ),
        ),
      );

  bool createCalled = false;
  bool? lastAutoTitle;

  @override
  Future<ConversationView> createConversation({
    required String title,
    bool? autoTitle,
  }) async {
    createCalled = true;
    lastAutoTitle = autoTitle;
    throw StateError('Test creation failure');
  }
}

void main() {
  setUpToastMock();
  setUp(() => FlutterSecureStorage.setMockInitialValues({}));

  for (final dark in [false, true]) {
    testWidgets(
      'Chats narrow scaled layout and collapsed actions (${dark ? 'dark' : 'light'})',
      (tester) async {
        tester.view.physicalSize = const Size(393, 852);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);
        final core = _LayoutCore();
        await tester.pumpWidget(
          MaterialApp(
            theme: dark ? KeveraTheme.dark() : KeveraTheme.light(),
            builder: (context, child) => MediaQuery(
              data: MediaQuery.of(context).copyWith(
                textScaler: const TextScaler.linear(1.3),
                padding: const EdgeInsets.only(top: 32, bottom: 24),
                viewPadding: const EdgeInsets.only(top: 32, bottom: 24),
              ),
              child: child!,
            ),
            home: ConversationListPage(
              core: core,
              credentialStore: ProviderCredentialStore(),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.text('24 conversations'), findsOneWidget);
        expect(tester.widget<Text>(find.text('Chats')).style!.fontSize, 31);
        expect(tester.takeException(), isNull);

        final scroll = tester
            .state<ScrollableState>(find.byType(Scrollable).first)
            .position;
        scroll.jumpTo(scroll.maxScrollExtent);
        await tester.pumpAndSettle();
        expect(tester.widget<Text>(find.text('Chats')).style!.fontSize, 18);
        expect(find.byTooltip('Search'), findsOneWidget);
        expect(find.byTooltip('New chat'), findsOneWidget);
        expect(
          tester.getSize(find.byTooltip('Search')).height,
          greaterThanOrEqualTo(48),
        );
        expect(
          tester.getRect(find.byType(ConversationRow).last).bottom,
          lessThanOrEqualTo(852 - 56 - 30),
        );
        expect(tester.takeException(), isNull);

        await tester.tap(find.byTooltip('Search'));
        await tester.pumpAndSettle();
        expect(find.byType(LocalSearchPage), findsOneWidget);
        Navigator.of(tester.element(find.byType(LocalSearchPage))).pop();
        await tester.pumpAndSettle();
        expect(tester.widget<Text>(find.text('Chats')).style!.fontSize, 18);
        await tester.tap(find.byTooltip('New chat'));
        await tester.pumpAndSettle();
        expect(core.createCalled, isTrue);
        expect(core.lastAutoTitle, isTrue);
        expectToast('Something went wrong.');
        expect(tester.takeException(), isNull);

        core.activeSummaries = [];
        await tester.tap(find.byTooltip('Search'));
        await tester.pumpAndSettle();
        Navigator.of(tester.element(find.byType(LocalSearchPage))).pop();
        await tester.pumpAndSettle();
        expect(find.text('No conversations yet.'), findsOneWidget);
        expect(find.text('0 conversations'), findsOneWidget);
        expect(tester.takeException(), isNull);
      },
    );
  }
}
