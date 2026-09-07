import 'dart:convert';

import 'package:flutter_rust_bridge/flutter_rust_bridge.dart';
import 'package:kevera_next/logging/application_log_capture.dart';

/// Record errors at the FFI boundary before UI callers catch or simplify them.
class LoggingRustHandler extends BaseHandler {
  static bool _isDiagnosticCall(String name) => const {
    'append_application_log',
    'import_native_logs',
    'install_rust_diagnostics',
  }.contains(name);

  Future<void> _capture(
    String operation,
    Map<String, dynamic> arguments,
    Object error,
    StackTrace stack,
  ) {
    // Never serialize arbitrary FFI arguments: they include keys and prompt text.
    final identities = <String, String>{
      for (final name in const [
        'conversationId',
        'generationId',
        'requestId',
        'modelId',
        'serverId',
        'jobId',
        'assetId',
        'fromMessageId',
      ])
        if (arguments[name] case final String value) name: value,
    };
    return ApplicationLogCapture.record(
      operation,
      '${formatApplicationError(error, stack)}${identities.isEmpty ? '' : '\nIdentifiers: ${jsonEncode(identities)}'}',
    );
  }

  @override
  Future<S> executeNormal<S, E extends Object>(NormalTask<S, E> task) async {
    try {
      return await super.executeNormal(task);
    } on Object catch (error, stack) {
      if (!_isDiagnosticCall(task.constMeta.debugName)) {
        await _capture(task.constMeta.debugName, task.argMap, error, stack);
      }
      rethrow;
    }
  }

  @override
  S executeSync<S, E extends Object, WireSyncType>(
    SyncTask<S, E, WireSyncType> task,
  ) {
    try {
      return super.executeSync(task);
    } on Object catch (error, stack) {
      if (!_isDiagnosticCall(task.constMeta.debugName)) {
        // Capture is synchronous up to the optional native fallback.
        _capture(task.constMeta.debugName, task.argMap, error, stack);
      }
      rethrow;
    }
  }
}
