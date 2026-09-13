import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/interop.dart';
import 'package:kevera_next/src/rust/error.dart';

class FakeInteropBridge extends DocumentPlatformBridge {
  FakeInteropBridge({
    this.openDocumentResult,
    this.saveDocumentResult = true,
    this.saveError,
  }) : super();

  String? openDocumentResult;
  bool saveDocumentResult;
  Object? saveError;
  final List<String> deletedPaths = [];
  late Completer<void> importCleanup;
  String? lastSavedSourcePath;
  String? lastSavedSuggestedName;
  String? lastSavedMimeType;

  @override
  Future<String?> openDocument({List<String>? mimeTypes, int? maxBytes}) async {
    expect(maxBytes, 10 * 1024 * 1024);
    importCleanup = Completer<void>();
    return openDocumentResult;
  }

  @override
  Future<bool> saveDocument({
    required String sourcePath,
    required String suggestedName,
    required String mimeType,
  }) async {
    lastSavedSourcePath = sourcePath;
    lastSavedSuggestedName = suggestedName;
    lastSavedMimeType = mimeType;
    if (saveError != null) {
      throw saveError!;
    }
    return saveDocumentResult;
  }

  @override
  Future<void> deleteImportedDocument(String path) async {
    deletedPaths.add(path);
    if (!importCleanup.isCompleted) importCleanup.complete();
  }
}

class FakeInteropCore implements KeveraCore {
  FakeInteropCore({List<CharacterView>? characters, this.failImport = false})
    : characters = characters ?? [];

  List<CharacterView> characters;
  final bool failImport;

  bool importCalled = false;
  Completer<void> previewReady = Completer<void>();
  Uint8List? lastImportBytes;
  bool exportCalled = false;
  String? lastExportId;
  String? lastExportFormat;
  String? lastExportDestPath;
  CharacterCardEditInput? savedCardFields;

  @override
  Future<List<CharacterView>> listCharacters() async => characters;

  @override
  Future<List<PersonaView>> listPersonas() async => [];

  @override
  Future<List<PromptPresetSummaryView>> listPromptPresets() async => [];

  @override
  Future<ImportPreviewView> previewCharacterCardImport({
    required List<int> bytes,
  }) async {
    previewReady.complete();
    return const ImportPreviewView(
      name: 'Imported Hero',
      contentCount: 2,
      orderedCount: 0,
      enabledCount: 0,
      warnings: [],
      canImport: true,
      samplingParameters: [],
    );
  }

  @override
  Future<CharacterCardEditInput> getCharacterCardFields({
    required String id,
  }) async => const CharacterCardEditInput(
    name: 'Sera',
    description: 'Royal guard',
    personality: 'Resolute',
    scenario: 'At the palace',
    exampleDialogue: '{{user}}: Halt',
    systemPrompt: 'Stay in character',
    postHistoryInstructions: 'Answer briefly',
    firstMessage: 'Welcome',
    alternateGreetings: ['Good evening'],
  );

  @override
  Future<void> updateCharacterCardFields({
    required String id,
    required CharacterCardEditInput input,
  }) async {
    savedCardFields = input;
  }

  @override
  Future<CharacterView> importCharacterCard({required List<int> bytes}) async {
    importCalled = true;
    lastImportBytes = Uint8List.fromList(bytes);

    if (failImport) {
      throw const CoreError(
        kind: CoreErrorKind.invalidInput,
        code: 'invalid_input',
        debugContext: 'test',
      );
    }

    final imported = CharacterView(
      id: 'char-imported',
      name: 'Imported Hero',
      definition: 'A hero from card',
      alternateGreetings: const [],
      createdAtMs: 0,
      updatedAtMs: 0,
    );
    characters.add(imported);
    return imported;
  }

  @override
  Future<void> exportCharacterCard({
    required String id,
    required String format,
    required String destPath,
  }) async {
    exportCalled = true;
    lastExportId = id;
    lastExportFormat = format;
    lastExportDestPath = destPath;
    final file = File(destPath);
    file.createSync(recursive: true);
    file.writeAsStringSync('exported content');
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  group('Character Card Interop UI', () {
    late Directory tempDir;

    setUp(() {
      tempDir = Directory.systemTemp.createTempSync('card_interop_test_');
    });

    tearDown(() {
      try {
        tempDir.deleteSync(recursive: true);
      } catch (_) {}
    });

    testWidgets('Import character card from overflow action', (tester) async {
      final sampleCardFile = File('${tempDir.path}/card.json');
      sampleCardFile.writeAsStringSync('{"name":"Imported Hero"}');

      final core = FakeInteropCore();
      final bridge = FakeInteropBridge(openDocumentResult: sampleCardFile.path);

      await tester.pumpWidget(
        MaterialApp(
          home: RpLibraryPage(core: core, documentBridge: bridge),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.text('No characters in library.\nTap + to create one.'),
        findsOneWidget,
      );

      await tester.runAsync(() async {
        core.previewReady = Completer<void>();
        // Start the menu action outside the fake async zone for real file I/O.
        tester
            .widget<KeMenuButton<String>>(
              find.byKey(const ValueKey('rp_library_overflow_menu')),
            )
            .onSelected!('import_card');
        await core.previewReady.future.timeout(const Duration(seconds: 5));
      });
      await tester.pumpAndSettle();

      expect(core.importCalled, isFalse);
      await tester.tap(find.text('Confirm import'));
      await tester.runAsync(
        () => bridge.importCleanup.future.timeout(const Duration(seconds: 5)),
      );
      await tester.pumpAndSettle();

      // Verify core import called
      expect(core.importCalled, isTrue);
      expect(bridge.deletedPaths, contains(sampleCardFile.path));

      // Verify imported character rendered in list
      expect(find.text('Imported Hero'), findsOneWidget);
      expect(find.text('Character “Imported Hero” imported.'), findsOneWidget);
    });

    testWidgets('Edit character opens the structured card editor and saves', (
      tester,
    ) async {
      final character = CharacterView(
        id: 'char-1',
        name: 'Sera',
        definition: 'Royal guard',
        alternateGreetings: const ['Good evening'],
        createdAtMs: 0,
        updatedAtMs: 0,
      );
      final core = FakeInteropCore(characters: [character]);

      await tester.pumpWidget(MaterialApp(home: RpLibraryPage(core: core)));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('character_popup_char-1')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Edit'));
      await tester.pumpAndSettle();

      expect(find.text('Character description'), findsOneWidget);
      final nameField = find.byWidgetPredicate(
        (widget) => widget is KeTextField && widget.label == 'Character Name',
      );
      tester.widget<KeTextField>(nameField).controller!.text = 'Sera II';
      await tester.pump();
      await tester.scrollUntilVisible(
        find.text('Alternate greetings'),
        500,
        scrollable: find.byType(Scrollable).last,
      );
      expect(find.text('Alternate greetings'), findsOneWidget);
      expect(find.text('Good evening'), findsOneWidget);
      await tester.tap(find.widgetWithText(KeButton, 'Save'));
      await tester.pumpAndSettle();

      expect(core.savedCardFields?.name, 'Sera II');
      expect(core.savedCardFields?.personality, 'Resolute');
      expect(core.savedCardFields?.alternateGreetings, ['Good evening']);
    });

    testWidgets('Export character card opens format dialog and exports', (
      tester,
    ) async {
      final char = CharacterView(
        id: 'char-1',
        name: 'Sera',
        definition: 'Royal guard',
        alternateGreetings: const [],
        createdAtMs: 0,
        updatedAtMs: 0,
      );
      final core = FakeInteropCore(characters: [char]);
      final bridge = FakeInteropBridge();

      await tester.pumpWidget(
        MaterialApp(
          home: RpLibraryPage(core: core, documentBridge: bridge),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Sera'), findsOneWidget);

      // Open character trailing popup menu
      await tester.tap(find.byKey(const ValueKey('character_popup_char-1')));
      await tester.pumpAndSettle();

      // Tap 'Export card'
      expect(find.text('Export card'), findsOneWidget);
      await tester.tap(find.text('Export card'));
      await tester.pumpAndSettle();

      // Verify format selection dialog
      expect(find.text('Export character card'), findsOneWidget);
      expect(find.text('JSON (.json)'), findsOneWidget);
      expect(find.text('PNG with embedded card (.png)'), findsOneWidget);

      // Select PNG format
      await tester.tap(find.text('PNG with embedded card (.png)'));
      await tester.pumpAndSettle();

      expect(core.exportCalled, isTrue);
      expect(core.lastExportId, 'char-1');
      expect(core.lastExportFormat, 'png');
      expect(bridge.lastSavedSuggestedName, 'Sera.png');
      expect(bridge.lastSavedMimeType, 'image/png');
      expect(File(core.lastExportDestPath!).existsSync(), isFalse);
      expect(find.text('Card exported for “Sera”.'), findsOneWidget);
    });

    testWidgets('Export failure still removes the temporary card file', (
      tester,
    ) async {
      final char = CharacterView(
        id: 'char-1',
        name: 'Sera',
        definition: 'Royal guard',
        alternateGreetings: const [],
        createdAtMs: 0,
        updatedAtMs: 0,
      );
      final core = FakeInteropCore(characters: [char]);
      final bridge = FakeInteropBridge(
        saveError: StateError('document provider failed'),
      );

      await tester.pumpWidget(
        MaterialApp(
          home: RpLibraryPage(core: core, documentBridge: bridge),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('character_popup_char-1')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Export card'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('JSON (.json)'));
      await tester.pumpAndSettle();

      expect(core.lastExportDestPath, isNotNull);
      expect(File(core.lastExportDestPath!).existsSync(), isFalse);
      expect(
        find.textContaining('Could not export character card'),
        findsOneWidget,
      );
    });

    testWidgets('Import failure displays error SnackBar and cleans up', (
      tester,
    ) async {
      final sampleCardFile = File('${tempDir.path}/corrupt.json');
      sampleCardFile.writeAsStringSync('not json');

      final core = FakeInteropCore(failImport: true);
      final bridge = FakeInteropBridge(openDocumentResult: sampleCardFile.path);

      await tester.pumpWidget(
        MaterialApp(
          home: RpLibraryPage(core: core, documentBridge: bridge),
        ),
      );
      await tester.pumpAndSettle();

      await tester.runAsync(() async {
        core.previewReady = Completer<void>();
        // Start the menu action outside the fake async zone for real file I/O.
        tester
            .widget<KeMenuButton<String>>(
              find.byKey(const ValueKey('rp_library_overflow_menu')),
            )
            .onSelected!('import_card');
        await core.previewReady.future.timeout(const Duration(seconds: 5));
      });
      await tester.pumpAndSettle();

      expect(core.importCalled, isFalse);
      await tester.tap(find.text('Confirm import'));
      await tester.runAsync(
        () => bridge.importCleanup.future.timeout(const Duration(seconds: 5)),
      );
      await tester.pumpAndSettle();

      expect(bridge.deletedPaths, contains(sampleCardFile.path));
      expect(find.text('The provided information is invalid.'), findsOneWidget);
    });

    testWidgets('Import PNG without stored card image warns user', (
      tester,
    ) async {
      // A PNG-magic file whose embedded image cannot be stored as an asset:
      // the import succeeds but the fake core reports no card image asset.
      final sampleCardFile = File('${tempDir.path}/card.png');
      sampleCardFile.writeAsBytesSync([
        0x89,
        0x50,
        0x4E,
        0x47,
        0x0D,
        0x0A,
        0x1A,
        0x0A,
        1,
        2,
        3,
        4,
      ]);

      final core = FakeInteropCore();
      final bridge = FakeInteropBridge(openDocumentResult: sampleCardFile.path);

      await tester.pumpWidget(
        MaterialApp(
          home: RpLibraryPage(core: core, documentBridge: bridge),
        ),
      );
      await tester.pumpAndSettle();

      await tester.runAsync(() async {
        core.previewReady = Completer<void>();
        // Start the menu action outside the fake async zone for real file I/O.
        tester
            .widget<KeMenuButton<String>>(
              find.byKey(const ValueKey('rp_library_overflow_menu')),
            )
            .onSelected!('import_card');
        await core.previewReady.future.timeout(const Duration(seconds: 5));
      });
      await tester.pumpAndSettle();

      expect(core.importCalled, isFalse);
      await tester.tap(find.text('Confirm import'));
      await tester.runAsync(
        () => bridge.importCleanup.future.timeout(const Duration(seconds: 5)),
      );
      await tester.pumpAndSettle();

      expect(core.importCalled, isTrue);
      // The fake core returns a CharacterView without a card image asset, so
      // the snackbar must mention the missing card image.
      expect(
        find.text(
          'Character “Imported Hero” imported (card image could not be stored).',
        ),
        findsOneWidget,
      );
      expect(bridge.deletedPaths, contains(sampleCardFile.path));
    });
  });
}
