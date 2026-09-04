import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/shell/ke_tab_bar.dart';
import 'package:kevera_next/shell/kevera_shell_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

class FakeShellCore implements KeveraCore {
  @override
  Future<List<ConversationSummaryView>> listConversationSummaries({
    required bool archived,
  }) async => const [];

  @override
  Future<List<CharacterView>> listCharacters() async => const [];

  @override
  Future<List<PersonaView>> listPersonas() async => const [];

  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async => const [];

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => const [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  testWidgets(
    'KeveraShellPage back navigation returns to Chats tab before popping app',
    (tester) async {
      final core = FakeShellCore();
      final credentials = ProviderProfileCredentialStore();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: KeveraShellPage(core: core, credentialStore: credentials),
        ),
      );
      await tester.pumpAndSettle();

      // Verify initial tab is Chats (tab 0)
      final popScopeFinder = find.byWidgetPredicate((w) => w is PopScope);
      expect(popScopeFinder, findsOneWidget);
      var popScope = tester.widget<PopScope>(popScopeFinder);
      expect(popScope.canPop, isTrue);

      // Switch to Characters (tab 1)
      await tester.tap(find.byKey(const ValueKey('ke-tab-item-1')));
      await tester.pumpAndSettle();

      popScope = tester.widget<PopScope>(popScopeFinder);
      expect(popScope.canPop, isFalse);

      // Simulate Android back gesture
      final dynamic widgetsAppState = tester.state(find.byType(WidgetsApp));
      await widgetsAppState.didPopRoute();
      await tester.pumpAndSettle();

      // Verify switched back to Chats (tab 0)
      popScope = tester.widget<PopScope>(popScopeFinder);
      expect(popScope.canPop, isTrue);
    },
  );

  testWidgets(
    'KeveraShellPage downward user scroll minimizes KeTabBar and upward scroll expands',
    (tester) async {
      final core = FakeShellCore();
      final credentials = ProviderProfileCredentialStore();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: KeveraShellPage(core: core, credentialStore: credentials),
        ),
      );
      await tester.pumpAndSettle();

      // Initial state: not minimized
      var tabBar = tester.widget<KeTabBar>(find.byType(KeTabBar));
      expect(tabBar.isMinimized, isFalse);

      // Dispatch downward scroll notification with drag details (user dragging up to read down)
      final element = tester.element(find.byType(IndexedStack));
      ScrollUpdateNotification(
        metrics: FixedScrollMetrics(
          minScrollExtent: 0.0,
          maxScrollExtent: 1000.0,
          pixels: 100.0,
          viewportDimension: 600.0,
          axisDirection: AxisDirection.down,
          devicePixelRatio: 1.0,
        ),
        context: element,
        scrollDelta: 50.0,
        dragDetails: DragUpdateDetails(
          globalPosition: Offset.zero,
          delta: const Offset(0, -50),
        ),
      ).dispatch(element);
      await tester.pumpAndSettle();

      tabBar = tester.widget<KeTabBar>(find.byType(KeTabBar));
      expect(tabBar.isMinimized, isTrue);

      // Dispatch upward scroll notification (user dragging down to move back up)
      ScrollUpdateNotification(
        metrics: FixedScrollMetrics(
          minScrollExtent: 0.0,
          maxScrollExtent: 1000.0,
          pixels: 50.0,
          viewportDimension: 600.0,
          axisDirection: AxisDirection.down,
          devicePixelRatio: 1.0,
        ),
        context: element,
        scrollDelta: -30.0,
        dragDetails: DragUpdateDetails(
          globalPosition: Offset.zero,
          delta: const Offset(0, 30),
        ),
      ).dispatch(element);
      await tester.pumpAndSettle();

      tabBar = tester.widget<KeTabBar>(find.byType(KeTabBar));
      expect(tabBar.isMinimized, isFalse);
    },
  );
}
