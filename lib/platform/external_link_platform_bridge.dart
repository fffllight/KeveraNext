import 'package:flutter/services.dart';

class ExternalLinkPlatformBridge {
  static const _channel = MethodChannel('kevera/platform/external_link');

  static Future<bool> openHttpsUrl(String url) async {
    try {
      await _channel.invokeMethod<void>('openHttpsUrl', {'url': url});
      return true;
    } on PlatformException {
      return false;
    } on MissingPluginException {
      return false;
    }
  }
}
