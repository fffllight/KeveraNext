import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/conversation_profile_dialog.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/generation.dart';
import 'package:kevera_next/src/rust/api/prompt_presets.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

void main() {
  group('ConversationProfileForm UI', () {
    testWidgets('renders selectors with entities and handles callbacks', (
      tester,
    ) async {
      String? updatedCharId = 'initial';
      String? updatedPersonaId = 'initial';
      String? updatedPresetId = 'initial';
      var previewCalled = false;
      var libraryCalled = false;

      final characters = [
        CharacterView(
          id: 'char-1',
          name: 'Sherlock',
          definition: 'Consulting detective',
          alternateGreetings: const [],
          createdAtMs: 0,
          updatedAtMs: 0,
        ),
      ];
      final personas = [
        PersonaView(
          id: 'persona-1',
          name: 'Watson',
          content: 'Faithful biographer',
          createdAtMs: 0,
          updatedAtMs: 0,
        ),
      ];
      final presets = [
        PromptPresetSummaryView(
          id: 'preset-default',
          name: 'Default',
          isDefault: true,
          updatedAtMs: 0,
        ),
        PromptPresetSummaryView(
          id: 'preset-creative',
          name: 'Creative Story',
          isDefault: false,
          updatedAtMs: 0,
        ),
      ];

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: StatefulBuilder(
              builder: (context, setState) {
                return ConversationProfileForm(
                  characters: characters,
                  personas: personas,
                  presets: presets,
                  selectedCharacterId: updatedCharId == 'initial'
                      ? null
                      : updatedCharId,
                  selectedPersonaId: updatedPersonaId == 'initial'
                      ? 'persona-1'
                      : updatedPersonaId,
                  selectedPresetId: updatedPresetId == 'initial'
                      ? 'preset-default'
                      : updatedPresetId!,
                  hasUnsavedChanges: false,
                  onCharacterChanged: (val) {
                    setState(() => updatedCharId = val);
                  },
                  onPersonaChanged: (val) {
                    setState(() => updatedPersonaId = val);
                  },
                  onPresetChanged: (val) {
                    if (val != null) {
                      setState(() => updatedPresetId = val);
                    }
                  },
                  onPreview: () => previewCalled = true,
                  onOpenRpLibrary: () => libraryCalled = true,
                );
              },
            ),
          ),
        ),
      );

      // Verify labels are displayed
      expect(find.text('Character (AI Persona)'), findsOneWidget);
      expect(find.text('Persona (User Persona)'), findsOneWidget);
      expect(find.text('Prompt Preset'), findsOneWidget);

      // Verify current values
      expect(find.text('None (Default Assistant)'), findsOneWidget);
      expect(find.text('Watson'), findsOneWidget);
      expect(find.text('Default (Default)'), findsOneWidget);

      // Tap buttons
      expect(find.text('Preview'), findsOneWidget);
      await tester.tap(find.text('Preview'));
      await tester.pump();
      expect(previewCalled, isTrue);

      expect(find.text('RP Library'), findsOneWidget);
      await tester.tap(find.text('RP Library'));
      await tester.pump();
      expect(libraryCalled, isTrue);
    });

    testWidgets(
      'disables preview and shows helper text when hasUnsavedChanges is true',
      (tester) async {
        var previewCalled = false;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: ConversationProfileForm(
                characters: const [],
                personas: const [],
                presets: const [
                  PromptPresetSummaryView(
                    id: 'preset-default',
                    name: 'Default',
                    isDefault: true,
                    updatedAtMs: 0,
                  ),
                ],
                selectedCharacterId: null,
                selectedPersonaId: null,
                selectedPresetId: 'preset-default',
                hasUnsavedChanges: true,
                onCharacterChanged: (_) {},
                onPersonaChanged: (_) {},
                onPresetChanged: (_) {},
                onPreview: () => previewCalled = true,
                onOpenRpLibrary: () {},
              ),
            ),
          ),
        );

        expect(find.text('Save profile before previewing.'), findsOneWidget);
        final previewButton = tester.widget<KeButton>(
          find.widgetWithText(KeButton, 'Preview'),
        );
        expect(previewButton.onPressed, isNull);
        await tester.tap(find.text('Preview'));
        await tester.pump();
        expect(previewCalled, isFalse);
      },
    );
  });

  group('PromptPreviewEntriesView UI', () {
    testWidgets('renders empty prompt text when entries are empty', (
      tester,
    ) async {
      await tester.pumpWidget(
        const MaterialApp(
          home: Scaffold(body: PromptPreviewEntriesView(entries: [])),
        ),
      );
      expect(find.text('The canonical prompt is empty.'), findsOneWidget);
    });

    testWidgets('renders assembled prompt entries with roles and sources', (
      tester,
    ) async {
      final entries = [
        PromptInspectionEntryView(
          role: PromptMessageRoleView.system,
          source: 'system',
          content: 'You are helpful assistant.',
          estimatedTokens: BigInt.from(7),
        ),
        PromptInspectionEntryView(
          role: PromptMessageRoleView.system,
          source: 'character',
          sourceName: 'Sherlock',
          content: 'Character: Sherlock Holmes.',
          estimatedTokens: BigInt.from(7),
        ),
        PromptInspectionEntryView(
          role: PromptMessageRoleView.system,
          source: 'persona',
          sourceName: 'Watson',
          content: 'User: Dr. John Watson.',
          estimatedTokens: BigInt.from(6),
        ),
        PromptInspectionEntryView(
          role: PromptMessageRoleView.user,
          source: 'current_user',
          content: 'What is the case?',
          estimatedTokens: BigInt.from(5),
        ),
      ];

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(body: PromptPreviewEntriesView(entries: entries)),
        ),
      );

      expect(find.text('You are helpful assistant.'), findsOneWidget);
      expect(find.text('Character: Sherlock Holmes.'), findsOneWidget);
      expect(find.text('User: Dr. John Watson.'), findsOneWidget);
      expect(find.text('What is the case?'), findsOneWidget);

      expect(find.text('Character · Sherlock'), findsOneWidget);
      expect(find.text('Persona · Watson'), findsOneWidget);
      expect(find.text('Current user'), findsOneWidget);
    });
  });
}
