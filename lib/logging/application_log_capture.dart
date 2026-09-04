import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/logging.dart';

class ApplicationLogCapture {
  ApplicationLogCapture._();

  static bool _installed = false;

  static void install(KeveraCore core) {
    if (_installed) return;
    _installed = true;

    final originalFlutterHandler = FlutterError.onError;
    FlutterError.onError = (details) {
      _append(core, 'error', 'FlutterError', details.toString());
      if (originalFlutterHandler != null) {
        originalFlutterHandler(details);
      } else {
        FlutterError.dumpErrorToConsole(details);
      }
    };

    final originalPlatformHandler = ui.PlatformDispatcher.instance.onError;
    ui.PlatformDispatcher.instance.onError = (error, stackTrace) {
      _append(core, 'error', 'Uncaught', '$error\n$stackTrace');
      return originalPlatformHandler?.call(error, stackTrace) ?? false;
    };
  }

  static void _append(
    KeveraCore core,
    String level,
    String source,
    String message,
  ) {
    unawaited(
      appendApplicationLog(
        core: core,
        level: level,
        source: source,
        message: message,
      ).catchError((Object _) {}),
    );
  }
}
