import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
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
      await tester.tap(find.text('Characters'));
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
}
