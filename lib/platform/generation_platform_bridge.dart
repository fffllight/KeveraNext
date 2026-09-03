import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/chat/generation_presentation.dart';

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
  GenerationPresentation? _inFlightPresentation;
  GenerationPresentation? _pendingLatestPresentation;
  int _currentEpoch = 0;
  bool _isFlushing = false;

  GenerationPresentation? get lastSuccessfullySentPresentation =>
      _lastSuccessfullySentPresentation;
  GenerationPresentation? get lastSentPresentation =>
      _lastSuccessfullySentPresentation;

  bool _notificationPermissionRequested = false;

  void setCancelHandler(GenerationCancelHandler? handler) {
    _cancelHandler = handler;
  }

  Future<void> updatePresentation(GenerationPresentation presentation) async {
    if (_lastSuccessfullySentPresentation == presentation &&
        _inFlightPresentation == null &&
        _pendingLatestPresentation == null) {
      return;
    }
    _pendingLatestPresentation = presentation;
    if (_isFlushing) {
      return;
    }
    await _flushQueue();
  }

  Future<void> _flushQueue() async {
    if (_isFlushing) return;
    _isFlushing = true;
    try {
      while (_pendingLatestPresentation != null) {
        final presentation = _pendingLatestPresentation!;
        _pendingLatestPresentation = null;
        if (presentation == _lastSuccessfullySentPresentation) {
          continue;
        }
        _inFlightPresentation = presentation;
        final startEpoch = _currentEpoch;
        var success = false;
        try {
          await _channel.invokeMethod<void>(
            'updatePresentation',
            presentation.toMap(),
          );
          success = true;
        } on Object catch (error) {
          debugPrint(
            'GenerationPlatformBridge: updatePresentation failed: $error, retrying once',
          );
          if (startEpoch == _currentEpoch) {
            try {
              await _channel.invokeMethod<void>(
                'updatePresentation',
                presentation.toMap(),
              );
              success = true;
            } on Object catch (retryError) {
              debugPrint(
                'GenerationPlatformBridge: updatePresentation retry failed: $retryError',
              );
            }
          }
        }
        _inFlightPresentation = null;
        if (startEpoch == _currentEpoch && success) {
          _lastSuccessfullySentPresentation = presentation;
        }
      }
    } finally {
      _isFlushing = false;
    }
  }

  Future<void> clearPresentation(String generationId) async {
    _currentEpoch++;
    _inFlightPresentation = null;
    _pendingLatestPresentation = null;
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
    _inFlightPresentation = null;
    _pendingLatestPresentation = null;
    _currentEpoch++;
    _isFlushing = false;
    _notificationPermissionRequested = false;
  }
}
