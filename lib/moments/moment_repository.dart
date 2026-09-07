import 'package:kevera_next/logging/application_log_capture.dart';

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/moments/domain.dart';

/// Owns the Moments revision subscription shared by the mounted pages.
class MomentRepository {
  MomentRepository({required this.core});

  final KeveraCore core;
  StreamSubscription<MomentWatchEvent>? _watchSubscription;
  final _revisionController = StreamController<int>.broadcast();

  Stream<int> get revisionStream => _revisionController.stream;

  void startWatching() {
    if (_watchSubscription != null) return;
    try {
      final stream = core.watchMoments();
      _watchSubscription = stream.listen(
        (event) {
          if (!_revisionController.isClosed) {
            _revisionController.add(event.revision.toInt());
          }
        },
        onError: (Object e, StackTrace stack) {
          ApplicationLogCapture.capture(
            'moments/moment_repository stream',
            e,
            stack,
          );
          debugPrint('Moments watch stream error: $e');
        },
      );
    } catch (e) {
      debugPrint('Failed to start watching moments: $e');
    }
  }

  void stopWatching() {
    _watchSubscription?.cancel();
    _watchSubscription = null;
  }

  void dispose() {
    stopWatching();
    _revisionController.close();
  }
}
