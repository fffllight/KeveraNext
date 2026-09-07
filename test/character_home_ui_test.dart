import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/conversations/conversation_row.dart';
import 'package:kevera_next/rp/album/album_detail_page.dart';
import 'package:kevera_next/rp/character_home_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/buttons/ke_button.dart';
import 'package:kevera_next/ui_kit/navigation/ke_app_bar.dart';

class _FakeHomeCore implements KeveraCore {
  _FakeHomeCore({
    required this.character,
    List<ConversationSummaryView>? summaries,
  }) : summaries = summaries ?? [];

  CharacterView character;
  List<ConversationSummaryView> summaries;
  String? lastCreatedTitle;
  String? lastCreatedCharId;
  bool? lastAutoTitle;
  String? lastAlbumPhotoCharId;

  @override
  Future<List<AlbumPhotoView>> albumPhotos({String? characterId}) async {
    lastAlbumPhotoCharId = characterId;
    return [];
  }

  @override
  Future<CharacterView?> getCharacter({required String id}) async {
    return character.id == id ? character : null;
  }

  @override
  Future<List<ConversationSummaryView>> listConversationSummaries({
    required bool archived,
  }) async {
    return summaries;
  }

  @override
  Future<ConversationView> createConversationWithProfile({
    required String title,
    String? characterId,
    String? personaId,
    String? promptPresetId,
    bool? autoTitle,
  }) async {
    lastCreatedTitle = title;
    lastCreatedCharId = characterId;
    lastAutoTitle = autoTitle;
    return ConversationView(
      id: 'conv-new-1',
      title: title,
      isPinned: false,
      isArchived: false,
      createdAtMs: 1000,
      updatedAtMs: 1000,
      lastActivityAtMs: 1000,
      characterId: characterId,
      promptPresetId: 'default-preset',
    );
  }

  @override
  Future<List<ConversationView>> listConversations() async => [];

  @override
  Future<List<MessageView>> loadMessages({
    required String conversationId,
  }) async => [];

  @override
  Future<List<SwipeGroupView>> listSwipeGroups({
    required String conversationId,
  }) async => [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  group('CharacterHomePage UI', () {
    testWidgets('renders single Start Chat when no conversations exist', (
      tester,
    ) async {
      final char = CharacterView(
        id: 'char-101',
        name: 'Elena the Sorceress',
        definition: 'A master of elemental magic.',
        createdAtMs: 100,
        updatedAtMs: 200,
        alternateGreetings: const [],
      );
      final core = _FakeHomeCore(character: char);

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: CharacterHomePage(
            character: char,
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Elena the Sorceress'), findsAtLeast(1));
      expect(find.text('A master of elemental magic.'), findsOneWidget);
      expect(find.text('Start Chat'), findsOneWidget);
      expect(find.text('New chat'), findsNothing);
      expect(find.text('Gallery'), findsOneWidget);
      expect(find.text('Moments'), findsOneWidget);
      expect(find.text('Edit Character'), findsOneWidget);
      expect(find.text('Recent Chats'), findsNothing);
      expect(find.byType(KeButton), findsNWidgets(2));
      expect(find.widgetWithText(TextButton, 'Gallery'), findsOneWidget);
      expect(find.widgetWithText(TextButton, 'Moments'), findsOneWidget);
    });

    testWidgets(
      'renders Continue Chat, New Chat, and max 3 recent chats when conversations exist',
      (tester) async {
        final char = CharacterView(
          id: 'char-101',
          name: 'Elena the Sorceress',
          definition: 'A master of elemental magic.',
          createdAtMs: 100,
          updatedAtMs: 200,
          alternateGreetings: const [],
        );
        final summaries = <ConversationSummaryView>[
          for (int i = 1; i <= 5; i++)
            ConversationSummaryView(
              id: 'conv-$i',
              title: 'Chat #$i',
              characterId: 'char-101',
              promptPresetId: 'default-preset',
              promptPresetName: 'Default',
              isPinned: false,
              isArchived: false,
              createdAtMs: 1000 * i,
              lastActivityAtMs: 1000 * i,
              lastMessagePreview: 'Message $i',
            ),
        ];
        final core = _FakeHomeCore(character: char, summaries: summaries);

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: CharacterHomePage(
              character: char,
              core: core,
              credentialStore: ProviderCredentialStore(),
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.text('Continue Chat'), findsOneWidget);
        expect(find.text('New chat'), findsOneWidget);
        expect(find.text('Start Chat'), findsNothing);
        expect(find.text('RECENT CHATS'), findsOneWidget);

        // Max 3 conversations shown (Chat #5, #4, #3)
        expect(find.text('Chat #5'), findsOneWidget);
        expect(find.text('Chat #4'), findsOneWidget);
        expect(find.text('Chat #3'), findsOneWidget);
        expect(find.text('Chat #2'), findsNothing);
        expect(find.text('Chat #1'), findsNothing);

        expect(find.text('Edit Character'), findsOneWidget);
      },
    );

    testWidgets(
      'Continue Chat creates conversation bound to character if none exists',
      (tester) async {
        final char = CharacterView(
          id: 'char-102',
          name: 'Marcus',
          definition: 'A loyal knight.',
          createdAtMs: 100,
          updatedAtMs: 200,
          alternateGreetings: const [],
        );
        final core = _FakeHomeCore(character: char);

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: CharacterHomePage(
              character: char,
              core: core,
              credentialStore: ProviderCredentialStore(),
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.text('Start Chat'));
        await tester.pumpAndSettle();

        expect(core.lastCreatedCharId, equals('char-102'));
        expect(core.lastCreatedTitle, equals('Marcus'));
        expect(core.lastAutoTitle, isTrue);
      },
    );

    testWidgets('Character Home has exactly one Edit Character affordance', (
      tester,
    ) async {
      final char = CharacterView(
        id: 'char-101',
        name: 'Elena the Sorceress',
        definition: 'A master of elemental magic.',
        createdAtMs: 100,
        updatedAtMs: 200,
        alternateGreetings: const [],
      );
      final core = _FakeHomeCore(character: char);

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: CharacterHomePage(
            character: char,
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Exactly one Edit Character text and one edit icon exist (the bottom secondary action)
      expect(find.text('Edit Character'), findsOneWidget);
      expect(find.byIcon(Icons.edit_outlined), findsOneWidget);

      // KeAppBar contains character title, but no edit icon action
      final appBar = find.byType(KeAppBar);
      expect(
        find.descendant(of: appBar, matching: find.byIcon(Icons.edit_outlined)),
        findsNothing,
      );
    });

    testWidgets(
      'Gallery button navigates directly to current character album detail',
      (tester) async {
        final char = CharacterView(
          id: 'char-101',
          name: 'Elena the Sorceress',
          definition: 'A master of elemental magic.',
          createdAtMs: 100,
          updatedAtMs: 200,
          alternateGreetings: const [],
        );
        final core = _FakeHomeCore(character: char);

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: CharacterHomePage(
              character: char,
              core: core,
              credentialStore: ProviderCredentialStore(),
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.text('Gallery'));
        await tester.pumpAndSettle();

        expect(find.byType(AlbumDetailPage), findsOneWidget);
        expect(find.text('Elena the Sorceress'), findsWidgets);
        expect(core.lastAlbumPhotoCharId, equals('char-101'));
      },
    );
  });

  group('ConversationRow long press UI', () {
    testWidgets(
      'ConversationRow long-press opens bottom sheet with Pin, Rename, Archive, Delete',
      (tester) async {
        var pinned = false;

        const summary = ConversationSummaryView(
          id: 'c-test-1',
          title: 'Campfire Talk',
          isPinned: false,
          isArchived: false,
          createdAtMs: 1000,
          lastActivityAtMs: 2000,
          characterName: 'Elena',
          promptPresetId: 'p-1',
          promptPresetName: 'Default',
          lastMessagePreview: 'Good evening traveler.',
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: Scaffold(
              body: ConversationRow(
                summary: summary,
                isArchivedPage: false,
                onTap: () {},
                onPinToggle: () => pinned = true,
                onRename: () {},
                onArchiveToggle: () {},
                onDelete: () {},
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        // Long press the row
        await tester.longPress(find.text('Campfire Talk'));
        await tester.pumpAndSettle();

        // Verify bottom sheet options appear
        expect(find.text('Pin'), findsOneWidget);
        expect(find.text('Rename'), findsOneWidget);
        expect(find.text('Archive'), findsOneWidget);
        expect(find.text('Delete'), findsOneWidget);

        // Tap Pin in the bottom sheet
        await tester.tap(find.text('Pin'));
        await tester.pumpAndSettle();

        expect(pinned, isTrue);
      },
    );

    testWidgets(
      'ConversationRow renders CharacterAvatar, dual title, and untinted pinned background',
      (tester) async {
        final summary = ConversationSummaryView(
          id: 'conv-pinned',
          title: 'Campfire Talk',
          isPinned: true,
          isArchived: false,
          createdAtMs: 100,
          lastActivityAtMs: 200,
          characterId: 'char-1',
          characterName: 'Aria',
          characterCardImageAssetId: 'asset-card-1',
          personaId: null,
          personaName: null,
          promptPresetId: 'preset-1',
          promptPresetName: 'Default',
          lastMessagePreview: 'A long story preview text.',
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: Scaffold(
              body: ConversationRow(
                summary: summary,
                isArchivedPage: false,
                onTap: () {},
                onPinToggle: () {},
                onRename: () {},
                onArchiveToggle: () {},
                onDelete: () {},
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        // Check CharacterAvatar
        expect(find.byType(CharacterAvatar), findsOneWidget);
        final avatar = tester.widget<CharacterAvatar>(
          find.byType(CharacterAvatar),
        );
        expect(avatar.assetId, 'asset-card-1');
        expect(avatar.name, 'Aria');

        // Check dual segment title
        expect(find.text('Aria'), findsOneWidget);
        expect(find.text('Campfire Talk'), findsOneWidget);

        // Check pinned icon
        expect(find.byIcon(Icons.push_pin), findsOneWidget);

        // Check material color is transparent (no background tint)
        final material = tester.widget<Material>(
          find
              .descendant(
                of: find.byType(ConversationRow),
                matching: find.byType(Material),
              )
              .first,
        );
        expect(material.color, Colors.transparent);
      },
    );
  });
}
