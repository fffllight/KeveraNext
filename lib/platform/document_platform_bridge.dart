import 'dart:io';

import 'package:kevera_next/logging/application_log_capture.dart';

import 'package:flutter/services.dart';

class DocumentPlatformBridge {
  DocumentPlatformBridge({MethodChannel? channel})
    : _channel = channel ?? const MethodChannel('kevera/platform/document');

  static final DocumentPlatformBridge instance = DocumentPlatformBridge();

  final MethodChannel _channel;

  Future<T?> _invoke<T>(String method, Object? arguments) async {
    try {
      return await _channel.invokeMethod<T>(method, arguments);
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled('Document $method', error, stack);
      rethrow;
    }
  }

  Future<bool> saveDocument({
    required String sourcePath,
    required String suggestedName,
    required String mimeType,
  }) async {
    final result = await _invoke<bool>('saveDocument', {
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
    final result = await _invoke<bool>('saveImageToGallery', {
      'sourcePath': sourcePath,
      'filename': filename,
      'mimeType': mimeType,
    });
    return result ?? false;
  }

  Future<String?> openDocument({List<String>? mimeTypes, int? maxBytes}) async {
    final result = await _invoke<String>('openDocument', {
      'mimeTypes': ?mimeTypes,
      'maxBytes': ?maxBytes,
    });
    return result;
  }

  /// Recovers the provider display name from the uniquely named SAF cache copy.
  static String importedDocumentName(String path) => path
      .split(Platform.pathSeparator)
      .last
      .replaceFirst(RegExp(r'^import_[0-9a-f-]{36}__'), '');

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
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled(
        'Imported document cleanup',
        error,
        stack,
      );
      // Best effort: Android reclaims cache files under storage pressure.
    }
  }
}
