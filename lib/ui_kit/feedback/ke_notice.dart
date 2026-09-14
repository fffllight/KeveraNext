import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../logging/application_log_capture.dart';

const _toastChannel = MethodChannel('kevera/platform/toast');

/// Submits a text toast; Android owns presentation, timing and queuing.
Future<void> showKeNotice(
  BuildContext context,
  String message, {
  Duration duration = const Duration(seconds: 4),
}) async {
  try {
    await _toastChannel.invokeMethod<void>('show', {
      'message': message,
      'duration': duration <= const Duration(seconds: 2) ? 'short' : 'long',
    });
  } on Object catch (error, stack) {
    // Platform errors may echo arguments, including private notice text.
    final diagnostic = StateError('System toast failed (${error.runtimeType})');
    ApplicationLogCapture.captureHandled('platform/toast', diagnostic, stack);
    debugPrint(diagnostic.toString());
  }
}
