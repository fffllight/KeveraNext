import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/logging.dart';
import 'package:kevera_next/src/rust/error.dart';

String formatApplicationError(Object error, StackTrace stack) {
  final description = error is CoreError
      ? '${error.kind.name}: ${error.userMessage}\n${error.debugContext}'
      : '$error';
  return '$description\n$stack';
}

String formatFlutterError(FlutterErrorDetails details) {
  // Diagnostic tree rendering is debug-only. Read the actual fields in every build.
  final buffer = StringBuffer(details.exceptionAsString());
  if (details.library != null) buffer.writeln('\nLibrary: ${details.library}');
  if (details.context != null) {
    buffer.writeln('Context: ${details.context!.toDescription()}');
  }
  if (details.stack != null) buffer.writeln('\n${details.stack}');
  final diagnostics = details.toString();
  if (diagnostics.isNotEmpty) buffer.writeln('\n$diagnostics');
  return buffer.toString();
}

class ApplicationLogCapture with WidgetsBindingObserver {
  ApplicationLogCapture._();

  static final instance = ApplicationLogCapture._();
  static const _channel = MethodChannel('kevera/platform/diagnostics');
  static final warning = ValueNotifier<String?>(null);
  KeveraCore? _core;
  String? _nativeDirectory;
  bool _installed = false;
  Future<void>? _draining;
  LoggingSettingsView? _nativeSettings;

  static void install() => instance._install();

  void _install() {
    if (_installed) return;
    _installed = true;
    WidgetsBinding.instance.addObserver(this);
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'pending') await drainNative();
    });
    final originalFlutterHandler = FlutterError.onError;
    FlutterError.onError = (details) {
      unawaited(record('FlutterError', formatFlutterError(details)));
      originalFlutterHandler?.call(details);
    };
    final originalPlatformHandler = ui.PlatformDispatcher.instance.onError;
    ui.PlatformDispatcher.instance.onError = (error, stack) {
      unawaited(capture('Uncaught', error, stack));
      originalPlatformHandler?.call(error, stack);
      // Keep the isolate alive while the native fallback commits a bootstrap error.
      return true;
    };
  }

  static void _warn(String message) {
    // Error hooks can run while Flutter is building a frame.
    scheduleMicrotask(() => warning.value = message);
  }

  static void captureHandled(String source, Object error, StackTrace stack) {
    if (!instance._installed || error is CoreError) return;
    unawaited(capture(source, error, stack));
  }

  static Future<void> capture(String source, Object error, StackTrace stack) =>
      record(source, formatApplicationError(error, stack));

  static Future<void> record(String source, String message) =>
      instance._record(source, message);

  Future<void> _record(String source, String message) async {
    try {
      final core = _core;
      if (core != null) {
        try {
          // Sync FFI + fsync: the handler returns only after the error is persisted.
          appendApplicationLog(
            core: core,
            level: 'error',
            source: source,
            message: message,
          );
          return;
        } on Object {
          _warn(
            'Some diagnostics could not be saved to the application log. A native recovery copy was attempted.',
          );
        }
      }
      await _channel.invokeMethod<void>('record', {
        'source': source,
        'message': message,
      });
    } on Object {
      _warn(
        'Diagnostics could not be saved. Check available storage and export existing logs.',
      );
      debugPrint('Kevera diagnostics could not be persisted.');
    }
  }

  static Future<void> attach(KeveraCore core) async {
    instance._core = core;
    try {
      installRustDiagnostics(core: core);
    } on Object catch (error, stack) {
      await capture('Rust diagnostics initialization', error, stack);
    }
    try {
      instance._nativeDirectory = await _channel.invokeMethod<String>(
        'directory',
      );
      await syncNativeSettings(await getLoggingSettings(core: core));
      await instance.drainNative();
    } on Object catch (error, stack) {
      await capture('Diagnostics initialization', error, stack);
    }
  }

  static Future<void> syncNativeSettings(LoggingSettingsView settings) async {
    if (instance._nativeSettings == settings) return;
    try {
      await _channel.invokeMethod<void>('configure', {
        'enabled': settings.applicationEnabled,
        'retentionDays': settings.retentionDays,
        'maxTotalSizeMb': settings.maxTotalSizeMb,
      });
      instance._nativeSettings = settings;
    } on Object {
      _warn('Native diagnostic settings could not be updated.');
    }
  }

  Future<void> refreshNativeSettings() async {
    final core = _core;
    if (core == null) return;
    try {
      await syncNativeSettings(await getLoggingSettings(core: core));
    } on Object {
      _warn('Native diagnostic settings could not be refreshed.');
    }
  }

  static Future<void> clearNative() async {
    if (instance._nativeDirectory == null) return;
    await instance.drainNative();
    await _channel.invokeMethod<void>('clear');
  }

  static Future<PreparedExportView> prepareStartupExport() async {
    final core = instance._core;
    if (core != null) {
      return prepareLogExport(
        core: core,
        category: LogCategoryView.application,
      );
    }
    final path = await _channel.invokeMethod<String>('prepareExport');
    if (path == null) throw StateError('No diagnostic export was prepared.');
    return PreparedExportView(
      localPath: path,
      suggestedFilename: 'kevera_startup_logs.jsonl',
      mimeType: 'application/x-ndjson',
    );
  }

  static Future<void> cleanupStartupExport(String path) async {
    final core = instance._core;
    if (core != null) return core.cleanupPreparedFile(localPath: path);
    await _channel.invokeMethod<void>('cleanupExport', {'path': path});
  }

  Future<void> drainNative() {
    return _draining ??= _drainNative().whenComplete(() => _draining = null);
  }

  Future<void> _drainNative() async {
    final core = _core;
    final directory = _nativeDirectory;
    if (core == null || directory == null) return;
    try {
      await refreshNativeSettings();
      await importNativeLogs(core: core, directory: directory);
      final nativeWarning = await _channel.invokeMethod<String>('status');
      if (nativeWarning != null) _warn(nativeWarning);
    } on Object {
      _warn(
        'Native diagnostics are waiting for recovery. Refresh logs after checking available storage.',
      );
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) unawaited(drainNative());
  }
}
