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

  Future<String?> openDocument({List<String>? mimeTypes}) async {
    final result = await _channel.invokeMethod<String>('openDocument', {
      'mimeTypes': ?mimeTypes,
    });
    return result;
  }
}
