import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/search/local_search_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class FakeSearchKeveraCore implements KeveraCore {
  FakeSearchKeveraCore({this.onSearch});

  Future<List<SearchResultView>> Function(String query, int? limit)? onSearch;
  String? lastSearchQuery;
  int searchCallCount = 0;

  @override
  Future<List<SearchResultView>> search({
    required String query,
    int? limit,
  }) async {
    lastSearchQuery = query;
    searchCallCount++;
    if (onSearch != null) {
      return onSearch!(query, limit);
    }
    return [];
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  Widget buildTestApp(KeveraCore core) {
    return MaterialApp(
      home: LocalSearchPage(
        core: core,
        credentialStore: ProviderCredentialStore(
          storage: const FlutterSecureStorage(),
        ),
      ),
    );
  }

  testWidgets('LocalSearchPage renders initial empty state instruction', (
    tester,
  ) async {
    final core = FakeSearchKeveraCore();
    await tester.pumpWidget(buildTestApp(core));

    expect(find.text('Search conversations and messages'), findsOneWidget);
    expect(find.byType(TextField), findsOneWidget);
    expect(find.byType(KeAppBar), findsOneWidget);
    expect(find.byType(KeEmptyState), findsOneWidget);
    expect(core.searchCallCount, 0);
  });

  testWidgets('LocalSearchPage debounces typing and renders results', (
    tester,
  ) async {
    final core = FakeSearchKeveraCore(
      onSearch: (query, limit) async {
        return [
          const SearchResultView(
            conversationId: 'c-1',
            messageId: 'm-1',
            conversationTitle: 'Dragon Tavern',
            characterName: 'Alice',
            source: SearchResultSourceView.userMessage,
            snippet: 'Looking for a hot drink',
            timestampMs: 1700000000000,
            isArchived: false,
          ),
          const SearchResultView(
            conversationId: 'c-2',
            messageId: null,
            conversationTitle: 'Archived Story',
            characterName: null,
            source: SearchResultSourceView.conversationTitle,
            snippet: 'Archived Story',
            timestampMs: 1700000000000,
            isArchived: true,
          ),
        ];
      },
    );

    await tester.pumpWidget(buildTestApp(core));

    await tester.enterText(find.byType(TextField), 'drink');
    // Before debounce (300ms), search has not been called
    await tester.pump(const Duration(milliseconds: 100));
    expect(core.searchCallCount, 0);

    // After debounce expires
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pump(); // frame update

    expect(core.searchCallCount, 1);
    expect(core.lastSearchQuery, 'drink');

    expect(find.text('Dragon Tavern'), findsOneWidget);
    expect(find.text('Looking for a hot drink'), findsOneWidget);
    expect(find.text('You'), findsOneWidget);

    expect(find.text('Archived Story'), findsOneWidget);
    expect(find.text('Archived'), findsOneWidget);
    expect(find.text('Title'), findsOneWidget);
    expect(find.byType(KeListGroup), findsOneWidget);
    expect(find.byType(KeListRow), findsNWidgets(2));
  });

  testWidgets('LocalSearchPage shows no matches when result list is empty', (
    tester,
  ) async {
    final core = FakeSearchKeveraCore(onSearch: (query, limit) async => []);

    await tester.pumpWidget(buildTestApp(core));

    await tester.enterText(find.byType(TextField), 'nonexistent');
    await tester.pump(const Duration(milliseconds: 350));
    await tester.pump();

    expect(find.text('No matches found'), findsOneWidget);
  });

  testWidgets(
    'LocalSearchPage stale result protection discards older slow queries',
    (tester) async {
      final completerSlow = Completer<List<SearchResultView>>();
      final completerFast = Completer<List<SearchResultView>>();

      int callIndex = 0;
      final core = FakeSearchKeveraCore(
        onSearch: (query, limit) async {
          callIndex++;
          if (callIndex == 1) {
            return completerSlow.future;
          } else {
            return completerFast.future;
          }
        },
      );

      await tester.pumpWidget(buildTestApp(core));

      // 1. Enter query 'a'
      await tester.enterText(find.byType(TextField), 'a');
      await tester.pump(const Duration(milliseconds: 350));
      expect(core.searchCallCount, 1);

      // 2. Quickly enter query 'apple'
      await tester.enterText(find.byType(TextField), 'apple');
      await tester.pump(const Duration(milliseconds: 350));
      expect(core.searchCallCount, 2);

      // 3. Fast (second) query completes first
      completerFast.complete([
        const SearchResultView(
          conversationId: 'c-new',
          messageId: 'm-new',
          conversationTitle: 'New Fruit Chat',
          characterName: null,
          source: SearchResultSourceView.userMessage,
          snippet: 'Fresh apples',
          timestampMs: 1700000000000,
          isArchived: false,
        ),
      ]);
      await tester.pump();

      expect(find.text('New Fruit Chat'), findsOneWidget);

      // 4. Slow (first) query finishes late with old data
      completerSlow.complete([
        const SearchResultView(
          conversationId: 'c-old',
          messageId: 'm-old',
          conversationTitle: 'Old Stale Chat',
          characterName: null,
          source: SearchResultSourceView.userMessage,
          snippet: 'Ancient text',
          timestampMs: 1600000000000,
          isArchived: false,
        ),
      ]);
      await tester.pump();

      // Old stale result must NOT overwrite the new result!
      expect(find.text('New Fruit Chat'), findsOneWidget);
      expect(find.text('Old Stale Chat'), findsNothing);
    },
  );

  testWidgets('Clearing search discards an in-flight result', (tester) async {
    final pending = Completer<List<SearchResultView>>();
    final core = FakeSearchKeveraCore(
      onSearch: (query, limit) => pending.future,
    );

    await tester.pumpWidget(buildTestApp(core));
    await tester.enterText(find.byType(TextField), 'stale');
    await tester.pump(const Duration(milliseconds: 350));
    expect(core.searchCallCount, 1);

    await tester.tap(find.byTooltip('Clear search'));
    await tester.pump();
    expect(find.text('Search conversations and messages'), findsOneWidget);

    pending.complete([
      const SearchResultView(
        conversationId: 'c-stale',
        messageId: 'm-stale',
        conversationTitle: 'Stale Result',
        source: SearchResultSourceView.userMessage,
        snippet: 'Should stay hidden',
        timestampMs: 0,
        isArchived: false,
      ),
    ]);
    await tester.pump();

    expect(find.text('Stale Result'), findsNothing);
    expect(find.text('Search conversations and messages'), findsOneWidget);
  });

  testWidgets('Tapping a search result navigates to ChatPage', (tester) async {
    final core = FakeSearchKeveraCore(
      onSearch: (query, limit) async => [
        const SearchResultView(
          conversationId: 'c-tap-1',
          messageId: 'm-tap-1',
          conversationTitle: 'Tappable Chat',
          characterName: null,
          source: SearchResultSourceView.userMessage,
          snippet: 'Tap me to open chat',
          timestampMs: 1700000000000,
          isArchived: false,
        ),
      ],
    );

    await tester.pumpWidget(buildTestApp(core));
    await tester.enterText(find.byType(TextField), 'open');
    await tester.pump(const Duration(milliseconds: 350));
    await tester.pump();

    expect(find.text('Tappable Chat'), findsOneWidget);

    await tester.tap(find.text('Tappable Chat'));
    await tester.pumpAndSettle();

    expect(find.byType(ChatPage), findsOneWidget);
  });
}
