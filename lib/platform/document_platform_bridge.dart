import 'dart:io';

import 'package:flutter/services.dart';

class DocumentPlatformBridge {
  DocumentPlatformBridge({MethodChannel? channel})
    : _channel = channel ?? const MethodChannel('kevera/platform/document');

  static final DocumentPlatformBridge instance = DocumentPlatformBridge();

  final MethodChannel _channel;

  Future<bool> saveDocument({
    required String sourcePath,
    required String suggestedName,
    required String mimeType,
  }) async {
    final result = await _channel.invokeMethod<bool>('saveDocument', {
      'sourcePath': sourcePath,
      'suggestedName': suggestedName,
      'mimeType': mimeType,
    });
    return result ?? false;
  }

  Future<bool> saveImageToGallery({
    required String sourcePath,
    required String filename,
    required String mimeType,
  }) async {
    final result = await _channel.invokeMethod<bool>('saveImageToGallery', {
      'sourcePath': sourcePath,
      'filename': filename,
      'mimeType': mimeType,
    });
    return result ?? false;
  }

  Future<String?> openDocument({List<String>? mimeTypes}) async {
    final result = await _channel.invokeMethod<String>('openDocument', {
      'mimeTypes': ?mimeTypes,
    });
    return result;
  }

  /// Deletes the temporary copy created by [openDocument] on the Kotlin side
  /// (`<cacheDir>/imports/import_*`).
  ///
  /// The copy lives outside the Kevera data directory, so the Rust
  /// `cleanupPreparedFile` helper (which only removes files under
  /// `<dataDir>/tmp`) can never reclaim it. Deleting it here prevents
  /// leaking potentially multi-megabyte archives on every restore.
  Future<void> deleteImportedDocument(String path) async {
    try {
      final file = File(path);
      if (!await file.exists()) return;
      // Defensive guard: only ever remove files produced by the SAF import.
      if (!path.contains('/imports/import_')) return;
      await file.delete();
    } on Object {
      // Best effort: Android reclaims cache files under storage pressure.
    }
  }
}
