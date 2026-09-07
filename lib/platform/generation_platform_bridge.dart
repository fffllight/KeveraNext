import 'package:kevera_next/logging/application_log_capture.dart';

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/chat/generation_presentation.dart';

typedef GenerationCancelHandler = void Function(String generationId);

enum GenerationPresentationLane { chat, moments }

class GenerationPlatformBridge {
  GenerationPlatformBridge({MethodChannel? channel})
    : _channel =
          channel ??
          const MethodChannel('kevera/platform/generation_presentation') {
    _channel.setMethodCallHandler(_handleMethodCall);
  }

  static final GenerationPlatformBridge instance = GenerationPlatformBridge();

  final MethodChannel _channel;
  final Map<Object, GenerationCancelHandler> _cancelHandlers = {};
  final Map<GenerationPresentationLane, GenerationPresentation> _presentations =
      {};
  GenerationPresentation? _lastSuccessfullySentPresentation;
  int _stateRevision = 0;
  bool _needsFlush = false;
  bool _isFlushing = false;

  GenerationPresentation? get lastSuccessfullySentPresentation =>
      _lastSuccessfullySentPresentation;
  GenerationPresentation? get lastSentPresentation =>
      _lastSuccessfullySentPresentation;

  bool _notificationPermissionRequested = false;

  void setCancelHandler({
    required Object owner,
    GenerationCancelHandler? handler,
  }) {
    if (handler == null) {
      _cancelHandlers.remove(owner);
    } else {
      _cancelHandlers[owner] = handler;
    }
  }

  Future<void> updatePresentation(
    GenerationPresentation presentation, {
    GenerationPresentationLane lane = GenerationPresentationLane.chat,
  }) async {
    final unchanged = _presentations[lane] == presentation;
    if (unchanged &&
        (_selectedLane != lane ||
            _lastSuccessfullySentPresentation == presentation)) {
      return;
    }
    if (!unchanged) {
      _presentations[lane] = presentation;
      _stateRevision++;
    }
    _needsFlush = true;
    await _flushQueue();
  }

  Future<void> _flushQueue() async {
    if (_isFlushing) return;
    _isFlushing = true;
    try {
      while (_needsFlush) {
        _needsFlush = false;
        final lane = _selectedLane;
        if (lane == null) {
          final active = _lastSuccessfullySentPresentation;
          if (active != null && await _sendClear(active.generationId)) {
            _lastSuccessfullySentPresentation = null;
          }
          continue;
        }

        final presentation = _presentations[lane]!;
        if (presentation == _lastSuccessfullySentPresentation) {
          continue;
        }

        if (presentation.terminal &&
            lane == GenerationPresentationLane.chat &&
            _presentations.containsKey(GenerationPresentationLane.moments)) {
          if (_presentations[lane] == presentation) {
            _presentations.remove(lane);
          }
          _needsFlush = true;
          continue;
        }

        if (!await _sendUpdate(presentation)) {
          continue;
        }
        _lastSuccessfullySentPresentation = presentation;

        if (presentation.terminal) {
          if (_presentations[lane] == presentation) {
            _presentations.remove(lane);
          }
          _lastSuccessfullySentPresentation = null;
          if (_selectedLane != null) {
            _needsFlush = true;
          }
        }
      }
    } finally {
      _isFlushing = false;
      if (_needsFlush) {
        unawaited(_flushQueue());
      }
    }
  }

  GenerationPresentationLane? get _selectedLane {
    if (_presentations.containsKey(GenerationPresentationLane.chat)) {
      return GenerationPresentationLane.chat;
    }
    if (_presentations.containsKey(GenerationPresentationLane.moments)) {
      return GenerationPresentationLane.moments;
    }
    return null;
  }

  Future<bool> _sendUpdate(GenerationPresentation presentation) async {
    final startRevision = _stateRevision;
    try {
      await _channel.invokeMethod<void>(
        'updatePresentation',
        presentation.toMap(),
      );
      return true;
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled(
        'platform/generation_platform_bridge',
        error,
        stack,
      );
      debugPrint(
        'GenerationPlatformBridge: updatePresentation failed: $error, retrying once',
      );
      if (startRevision != _stateRevision) {
        return false;
      }
      try {
        await _channel.invokeMethod<void>(
          'updatePresentation',
          presentation.toMap(),
        );
        return true;
      } on Object catch (retryError, stack) {
        ApplicationLogCapture.captureHandled(
          'platform/generation_platform_bridge',
          retryError,
          stack,
        );
        debugPrint(
          'GenerationPlatformBridge: updatePresentation retry failed: $retryError',
        );
        return false;
      }
    }
  }

  Future<bool> _sendClear(String generationId) async {
    try {
      await _channel.invokeMethod<void>('clearPresentation', {
        'generationId': generationId,
      });
      return true;
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled(
        'platform/generation_platform_bridge',
        error,
        stack,
      );
      debugPrint('GenerationPlatformBridge: clearPresentation failed: $error');
      return false;
    }
  }

  Future<void> clearPresentation(
    String generationId, {
    GenerationPresentationLane lane = GenerationPresentationLane.chat,
  }) async {
    final presentation = _presentations[lane];
    if (presentation == null || presentation.generationId != generationId) {
      if (_selectedLane == null &&
          _lastSuccessfullySentPresentation?.generationId == generationId) {
        _needsFlush = true;
        await _flushQueue();
      }
      return;
    }
    _presentations.remove(lane);
    _stateRevision++;
    _needsFlush = true;
    await _flushQueue();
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
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled(
        'platform/generation_platform_bridge',
        error,
        stack,
      );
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
          for (final handler in List<GenerationCancelHandler>.of(
            _cancelHandlers.values,
          )) {
            handler(generationId);
          }
        }
        return null;
      default:
        return null;
    }
  }

  @visibleForTesting
  void resetForTesting() {
    _cancelHandlers.clear();
    _presentations.clear();
    _lastSuccessfullySentPresentation = null;
    _stateRevision++;
    _needsFlush = false;
    _isFlushing = false;
    _notificationPermissionRequested = false;
  }
}
