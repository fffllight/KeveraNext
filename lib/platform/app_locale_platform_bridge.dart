import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/logging/application_log_capture.dart';

class AppLocalePlatformBridge {
  AppLocalePlatformBridge({MethodChannel? channel})
    : _channel = channel ?? const MethodChannel('kevera/platform/app_locale');

  static final AppLocalePlatformBridge instance = AppLocalePlatformBridge();

  final MethodChannel _channel;

  Future<void> setLocale(String locale) async {
    try {
      await _channel.invokeMethod<void>('setLocale', {'locale': locale});
    } on MissingPluginException {
      // Widget tests and non-Android hosts do not install the platform channel.
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled('platform/app_locale', error, stack);
      debugPrint('AppLocalePlatformBridge: locale sync failed: $error');
    }
  }
}
