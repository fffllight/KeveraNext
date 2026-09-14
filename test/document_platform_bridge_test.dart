import 'dart:io';

import 'package:flutter/services.dart';

import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('document picker forwards the caller byte limit', () async {
    const channel = MethodChannel('test/document_limit');
    MethodCall? received;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (call) async {
          received = call;
          return null;
        });
    await DocumentPlatformBridge(channel: channel)
        .openDocument(maxBytes: 1024, mimeTypes: ['image/png']);
    expect(received!.arguments, {
      'maxBytes': 1024,
      'mimeTypes': ['image/png'],
    });
  });

  test('recovers the provider display name from an imported cache path', () {
    expect(
      DocumentPlatformBridge.importedDocumentName(
        '/cache/imports/import_123e4567-e89b-12d3-a456-426614174000__preset.json',
      ),
      'preset.json',
    );
    expect(
      DocumentPlatformBridge.importedDocumentName('/tmp/plain-name.json'),
      'plain-name.json',
    );
  });

  group('DocumentPlatformBridge.deleteImportedDocument', () {
    late Directory tempRoot;

    setUp(() async {
      tempRoot = await Directory.systemTemp.createTemp(
        'kevera_document_bridge_test_',
      );
    });

    tearDown(() async {
      if (await tempRoot.exists()) {
        await tempRoot.delete(recursive: true);
      }
    });

    test('removes an existing SAF import copy', () async {
      final bridge = DocumentPlatformBridge();
      final importFile = File(
        '${tempRoot.path}/imports/import_abc123.kevera-backup',
      );
      await importFile.parent.create(recursive: true);
      await importFile.writeAsBytes([1, 2, 3]);

      await bridge.deleteImportedDocument(importFile.path);

      expect(await importFile.exists(), isFalse);
    });

    test('tolerates a path that no longer exists', () async {
      final bridge = DocumentPlatformBridge();
      final missing = '${tempRoot.path}/imports/import_gone.kevera-backup';

      await bridge.deleteImportedDocument(missing);

      expect(await File(missing).exists(), isFalse);
    });

    test('refuses to delete files outside the imports directory', () async {
      final bridge = DocumentPlatformBridge();
      final outsideFile = File('${tempRoot.path}/user_notes.txt');
      await outsideFile.writeAsBytes([1, 2, 3]);

      await bridge.deleteImportedDocument(outsideFile.path);

      // The defensive guard must leave unrelated files untouched.
      expect(await outsideFile.exists(), isTrue);
    });

    test(
      'refuses to delete nested paths that do not match the import prefix',
      () async {
        final bridge = DocumentPlatformBridge();
        final decoyDir = Directory('${tempRoot.path}/my_imports');
        await decoyDir.create(recursive: true);
        final decoy = File('${decoyDir.path}/import_sneaky.kevera-backup');
        await decoy.writeAsBytes([1, 2, 3]);

        await bridge.deleteImportedDocument(decoy.path);

        expect(await decoy.exists(), isTrue);
      },
    );
  });
}
