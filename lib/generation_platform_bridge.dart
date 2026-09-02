import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/generation_presentation.dart';

typedef GenerationCancelHandler = void Function(String generationId);

class GenerationPlatformBridge {
  GenerationPlatformBridge({MethodChannel? channel})
    : _channel =
          channel ??
          const MethodChannel('kevera/platform/generation_presentation') {
    _channel.setMethodCallHandler(_handleMethodCall);
  }

  static final GenerationPlatformBridge instance = GenerationPlatformBridge();

  final MethodChannel _channel;
  GenerationCancelHandler? _cancelHandler;
  GenerationPresentation? _lastSuccessfullySentPresentation;

  GenerationPresentation? get lastSuccessfullySentPresentation =>
      _lastSuccessfullySentPresentation;
  GenerationPresentation? get lastSentPresentation =>
      _lastSuccessfullySentPresentation;

  bool _notificationPermissionRequested = false;

  void setCancelHandler(GenerationCancelHandler? handler) {
    _cancelHandler = handler;
  }

  Future<void> updatePresentation(GenerationPresentation presentation) async {
    if (_lastSuccessfullySentPresentation == presentation) {
      return;
    }
    try {
      await _channel.invokeMethod<void>(
        'updatePresentation',
        presentation.toMap(),
      );
      _lastSuccessfullySentPresentation = presentation;
    } on Object catch (error) {
      debugPrint('GenerationPlatformBridge: updatePresentation failed: $error');
    }
  }

  Future<void> clearPresentation(String generationId) async {
    if (_lastSuccessfullySentPresentation?.generationId == generationId) {
      _lastSuccessfullySentPresentation = null;
    }
    try {
      await _channel.invokeMethod<void>('clearPresentation', {
        'generationId': generationId,
      });
    } on Object catch (error) {
      debugPrint('GenerationPlatformBridge: clearPresentation failed: $error');
    }
  }

  Future<bool> requestNotificationPermission() async {
    if (_notificationPermissionRequested) {
      return false;
    }
    _notificationPermissionRequested = true;
    try {
      final granted = await _channel.invokeMethod<bool>(
        'requestNotificationPermission',
      );
      return granted ?? false;
    } on Object catch (error) {
      debugPrint(
        'GenerationPlatformBridge: requestNotificationPermission failed: $error',
      );
      return false;
    }
  }

  Future<dynamic> _handleMethodCall(MethodCall call) async {
    switch (call.method) {
      case 'cancelGeneration':
        final args = call.arguments;
        String? generationId;
        if (args is Map) {
          generationId = args['generationId'] as String?;
        } else if (args is String) {
          generationId = args;
        }
        if (generationId != null && generationId.isNotEmpty) {
          _cancelHandler?.call(generationId);
        }
        return null;
      default:
        return null;
    }
  }

  @visibleForTesting
  void resetForTesting() {
    _lastSuccessfullySentPresentation = null;
    _notificationPermissionRequested = false;
  }
}
