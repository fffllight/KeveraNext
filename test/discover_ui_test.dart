import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/discover/discover_page.dart';
import 'package:kevera_next/rp/album/album_shelf_page.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/shell/kevera_shell_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

class _FakeShellCore implements KeveraCore {
  @override
  Future<List<ConversationSummaryView>> listConversationSummaries({
    required bool archived,
  }) async => [];

  @override
  Future<List<CharacterView>> listCharacters() async => [];

  @override
  Future<List<PersonaView>> listPersonas() async => [];

  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async => [];

  @override
  Future<ProviderSummaryView> providerSummary() async =>
      const ProviderSummaryView(
        kind: ProviderKindView.mock,
        model: 'mock-model',
      );

  @override
  Future<List<McpServerView>> listMcpServers() async => const [];

  @override
  Future<List<AlbumBucketView>> albumBuckets({
    required bool includeUploads,
  }) async => [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  group('DiscoverPage UI', () {
    testWidgets('renders Discover header and Moments/Gallery rows', (
      tester,
    ) async {
      await tester.pumpWidget(
        MaterialApp(theme: KeveraTheme.light(), home: const DiscoverPage()),
      );
      await tester.pumpAndSettle();

      expect(find.text('Discover'), findsOneWidget);
      expect(find.text('Moments'), findsOneWidget);
      expect(find.text('Gallery'), findsOneWidget);
      expect(find.byIcon(Icons.chevron_right), findsNWidgets(2));
    });

    testWidgets('tapping Moments without core shows coming soon snackbar', (
      tester,
    ) async {
      await tester.pumpWidget(
        MaterialApp(theme: KeveraTheme.light(), home: const DiscoverPage()),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.text('Moments'));
      await tester.pump();

      expect(
        find.text('Moments will be available in a future update.'),
        findsOneWidget,
      );
    });

    testWidgets('tapping Gallery without core shows coming soon snackbar', (
      tester,
    ) async {
      await tester.pumpWidget(
        MaterialApp(theme: KeveraTheme.light(), home: const DiscoverPage()),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.text('Gallery'));
      await tester.pump();

      expect(
        find.text('Gallery will be available in a future update.'),
        findsOneWidget,
      );
    });

    testWidgets('tapping Gallery with core navigates to AlbumShelfPage', (
      tester,
    ) async {
      final core = _FakeShellCore();
      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: DiscoverPage(core: core),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.text('Gallery'));
      await tester.pumpAndSettle();

      expect(find.byType(AlbumShelfPage), findsOneWidget);
      expect(find.text('相册'), findsOneWidget);
    });

    testWidgets('KeveraShellPage navigates to Discover tab', (tester) async {
      final core = _FakeShellCore();
      final store = ProviderCredentialStore();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: KeveraShellPage(core: core, credentialStore: store),
        ),
      );
      await tester.pumpAndSettle();

      // Initially on Chats tab
      expect(find.text('Chats'), findsWidgets);

      // Tap Discover tab
      await tester.tap(find.text('Discover'));
      await tester.pumpAndSettle();

      expect(find.byType(DiscoverPage), findsOneWidget);
      expect(find.text('Moments'), findsOneWidget);
      expect(find.text('Gallery'), findsOneWidget);
    });

    testWidgets(
      'KeveraShellPage has primary tabs Chats, Characters, Discover, Settings',
      (tester) async {
        final core = _FakeShellCore();
        final store = ProviderCredentialStore();

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: KeveraShellPage(core: core, credentialStore: store),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.text('Chats'), findsWidgets);
        expect(find.text('Characters'), findsOneWidget);
        expect(find.text('Discover'), findsOneWidget);
        expect(find.text('Settings'), findsOneWidget);

        // Tap Characters tab
        await tester.tap(find.text('Characters'));
        await tester.pumpAndSettle();

        expect(find.byType(RpLibraryPage), findsOneWidget);
      },
    );
  });
}
