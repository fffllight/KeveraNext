import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/settings_page.dart';
import 'package:kevera_next/shell/kevera_shell_page.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/mcp.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class _FakeRpCore implements KeveraCore {
  _FakeRpCore({
    List<CharacterView>? characters,
    List<PersonaView>? personas,
    List<PromptPresetSummaryView>? presets,
  }) : characters = characters ?? [],
       personas = personas ?? [],
       presets = presets ?? [];

  List<CharacterView> characters;
  List<PersonaView> personas;
  List<PromptPresetSummaryView> presets;

  @override
  Future<List<ConversationSummaryView>> listConversationSummaries({
    required bool archived,
  }) async => [];

  @override
  Future<List<CharacterView>> listCharacters() async => characters;

  @override
  Future<List<PersonaView>> listPersonas() async => personas;

  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async => presets;

  @override
  Future<List<McpServerView>> listMcpServers() async => const [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
  });

  group('Characters Tab & Settings RP Navigation', () {
    testWidgets(
      'Root Characters tab is Character-only without segmented control',
      (tester) async {
        final core = _FakeRpCore(
          characters: [
            CharacterView(
              id: 'char-1',
              name: 'Alice',
              definition: 'Adventurer',
              createdAtMs: 1000,
              updatedAtMs: 1000,
              alternateGreetings: const [],
            ),
          ],
          personas: [
            PersonaView(
              id: 'pers-1',
              name: 'Bob User',
              content: 'Persona content',
              createdAtMs: 1000,
              updatedAtMs: 1000,
            ),
          ],
          presets: [
            const PromptPresetSummaryView(
              id: 'pres-1',
              name: 'Standard Preset',
              isDefault: true,
              updatedAtMs: 1000,
            ),
          ],
        );
        final store = ProviderCredentialStore();

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: KeveraShellPage(core: core, credentialStore: store),
          ),
        );
        await tester.pumpAndSettle();

        // Navigate to Characters tab
        await tester.tap(find.byKey(const ValueKey('ke-tab-item-1')));
        await tester.pumpAndSettle();

        // 1. Verify Character page is visible with character content
        expect(find.byType(RpLibraryPage), findsOneWidget);
        expect(find.text('Alice'), findsOneWidget);

        // 2. Verify segmented control is NOT rendered
        expect(find.byType(KeSegmentedControl<int>), findsNothing);

        // 3. Personas and Presets are not exposed in Characters tab
        expect(find.text('Bob User'), findsNothing);
        expect(find.text('Standard Preset'), findsNothing);

        // 4. Character card import and add character are present
        expect(
          find.byKey(const ValueKey('rp_library_overflow_menu')),
          findsOneWidget,
        );
        expect(find.byTooltip('Add Character'), findsOneWidget);
      },
    );

    testWidgets(
      'Settings -> User Personas opens dedicated Persona management',
      (tester) async {
        final core = _FakeRpCore(
          personas: [
            PersonaView(
              id: 'pers-1',
              name: 'Commander Shepard',
              content: 'Alliance officer',
              createdAtMs: 1000,
              updatedAtMs: 1000,
            ),
          ],
        );
        final store = ProviderCredentialStore();
        final display = DisplaySettingsController(core);

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: SettingsPage(
              core: core,
              credentialStore: store,
              displaySettings: display,
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.text('User Personas'));
        await tester.pumpAndSettle();

        // Dedicated Personas view
        expect(find.byType(RpLibraryPage), findsOneWidget);
        expect(find.text('Personas'), findsWidgets);
        expect(find.text('Commander Shepard'), findsOneWidget);
        expect(find.byTooltip('Add Persona'), findsOneWidget);
        expect(find.byType(KeSegmentedControl<int>), findsNothing);
        expect(
          find.byKey(const ValueKey('rp_library_overflow_menu')),
          findsNothing,
        );
      },
    );

    testWidgets(
      'Settings -> Prompt Presets opens dedicated Prompt Preset management',
      (tester) async {
        final core = _FakeRpCore(
          presets: [
            const PromptPresetSummaryView(
              id: 'pres-1',
              name: 'CoT Roleplay Preset',
              isDefault: false,
              updatedAtMs: 1000,
            ),
          ],
        );
        final store = ProviderCredentialStore();
        final display = DisplaySettingsController(core);

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: SettingsPage(
              core: core,
              credentialStore: store,
              displaySettings: display,
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.ensureVisible(find.text('Prompt Presets'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Prompt Presets'));
        await tester.pumpAndSettle();

        // Dedicated Prompt Presets view
        expect(find.byType(RpLibraryPage), findsOneWidget);
        expect(find.text('Prompt Presets'), findsWidgets);
        expect(find.text('CoT Roleplay Preset'), findsOneWidget);
        expect(find.byTooltip('Add Preset'), findsOneWidget);
        expect(find.byType(KeSegmentedControl<int>), findsNothing);
        expect(
          find.byKey(const ValueKey('rp_library_overflow_menu')),
          findsOneWidget,
        );
        await tester.tap(
          find.byKey(const ValueKey('rp_library_overflow_menu')),
        );
        await tester.pumpAndSettle();
        expect(find.text('Import SillyTavern preset'), findsOneWidget);
      },
    );
  });
}
