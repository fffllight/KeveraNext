import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/rp_entity_editor_page.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

void main() {
  group('RpEntityEditorPage', () {
    testWidgets('renders name and content fields with initial values', (
      tester,
    ) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: RpEntityEditorPage(
            title: 'Edit Character',
            initialName: 'Aria',
            initialContent: 'A bard who plays the lute.',
            nameLabel: 'Character Name',
            contentLabel: 'Character Definition',
            onSave: (_, _) async {},
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Edit Character'), findsOneWidget);
      expect(find.text('Aria'), findsOneWidget);
      expect(find.text('A bard who plays the lute.'), findsOneWidget);
      expect(find.text('Save'), findsOneWidget);
    });

    testWidgets('successful onSave awaits callback and pops page', (
      tester,
    ) async {
      String? savedName;
      String? savedContent;

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(
            body: Builder(
              builder: (context) => ElevatedButton(
                onPressed: () {
                  RpEntityEditorPage.show(
                    context: context,
                    title: 'New Character',
                    nameLabel: 'Character Name',
                    contentLabel: 'Character Definition',
                    onSave: (name, content) async {
                      savedName = name;
                      savedContent = content;
                    },
                  );
                },
                child: const Text('Open'),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Open editor
      await tester.tap(find.text('Open'));
      await tester.pumpAndSettle();

      expect(find.byType(RpEntityEditorPage), findsOneWidget);

      // Enter name and content
      await tester.enterText(
        find.descendant(
          of: find.widgetWithText(KeTextField, 'Character Name'),
          matching: find.byType(TextField),
        ),
        'Luna',
      );
      await tester.enterText(
        find.descendant(
          of: find.widgetWithText(KeTextField, 'Character Definition'),
          matching: find.byType(TextField),
        ),
        'Moon priestess.',
      );

      // Tap Save
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      expect(savedName, equals('Luna'));
      expect(savedContent, equals('Moon priestess.'));
      // Editor should be popped
      expect(find.byType(RpEntityEditorPage), findsNothing);
    });

    testWidgets(
      'failed onSave preserves draft and displays error without popping',
      (tester) async {
        final completer = Completer<void>();

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: RpEntityEditorPage(
              title: 'Edit Character',
              initialName: 'Aria',
              initialContent: 'A bard.',
              nameLabel: 'Character Name',
              contentLabel: 'Character Definition',
              onSave: (_, _) => completer.future,
            ),
          ),
        );
        await tester.pumpAndSettle();

        // Edit text
        await tester.enterText(
          find.descendant(
            of: find.widgetWithText(KeTextField, 'Character Name'),
            matching: find.byType(TextField),
          ),
          'Aria the Great',
        );

        // Tap Save
        await tester.tap(find.text('Save'));
        await tester.pump();

        // Saving indicator active
        expect(find.byType(KeActivityIndicator), findsOneWidget);

        // Complete with error
        completer.completeError('Database write failed');
        await tester.pumpAndSettle();

        // Page should still be present with draft preserved and error message visible
        expect(find.byType(RpEntityEditorPage), findsOneWidget);
        expect(find.text('Aria the Great'), findsOneWidget);
        expect(find.text('Could not save changes.'), findsOneWidget);
      },
    );

    testWidgets('empty name displays validation error', (tester) async {
      var saveCalled = false;

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: RpEntityEditorPage(
            title: 'New Character',
            nameLabel: 'Character Name',
            contentLabel: 'Character Definition',
            onSave: (_, _) async {
              saveCalled = true;
            },
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      expect(saveCalled, isFalse);
      expect(find.text('Character Name cannot be empty.'), findsOneWidget);
      expect(find.byType(RpEntityEditorPage), findsOneWidget);
    });

    testWidgets(
      'modified draft shows discard confirmation dialog on back attempt',
      (tester) async {
        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: Scaffold(
              body: Builder(
                builder: (context) => ElevatedButton(
                  onPressed: () {
                    RpEntityEditorPage.show(
                      context: context,
                      title: 'Edit Character',
                      initialName: 'Aria',
                      initialContent: 'A bard.',
                      nameLabel: 'Character Name',
                      contentLabel: 'Character Definition',
                      onSave: (_, _) async {},
                    );
                  },
                  child: const Text('Open'),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.text('Open'));
        await tester.pumpAndSettle();

        // Modify name
        await tester.enterText(
          find.descendant(
            of: find.widgetWithText(KeTextField, 'Character Name'),
            matching: find.byType(TextField),
          ),
          'Aria Modified',
        );
        await tester.pumpAndSettle();

        // Tap back
        await tester.pageBack();
        await tester.pumpAndSettle();

        // Confirm discard dialog appears
        expect(find.text('Discard changes?'), findsOneWidget);

        // Tap Keep editing
        await tester.tap(find.text('Keep editing'));
        await tester.pumpAndSettle();

        expect(find.byType(RpEntityEditorPage), findsOneWidget);

        // Tap back again
        await tester.pageBack();
        await tester.pumpAndSettle();

        // Tap Discard
        await tester.tap(find.text('Discard'));
        await tester.pumpAndSettle();

        expect(find.byType(RpEntityEditorPage), findsNothing);
      },
    );
  });
}
