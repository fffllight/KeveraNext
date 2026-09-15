import 'dart:async';

import 'package:flutter/scheduler.dart';

class FrameEventCoalescer<T> {
  FrameEventCoalescer({
    required this.onFlush,
    this.isUrgent,
    this.onOverflow,
    Duration Function()? now,
  }) : _now = now ?? _monotonicClock();

  static Duration Function() _monotonicClock() {
    final clock = Stopwatch()..start();
    return () => clock.elapsed;
  }

  final Duration Function() _now;
  Duration? _lastFlush;
  final void Function(List<T> events) onFlush;
  final bool Function(T event)? isUrgent;
  // Consumers with snapshot recovery can detach if frames stop arriving.
  final void Function()? onOverflow;
  static const maxPendingEvents = 256;
  static const interval = Duration(microseconds: 33334);
  final List<T> _pending = <T>[];
  Timer? _cooldown;
  int? _frame;
  bool _disposed = false;

  void add(T event) {
    if (_disposed) return;
    if (onOverflow != null && _pending.length >= maxPendingEvents) {
      clear();
      onOverflow!();
      return;
    }
    _pending.add(event);
    if (isUrgent?.call(event) ?? false) {
      _cooldown?.cancel();
      _cooldown = null;
    }
    if (_frame != null || _cooldown != null) return;
    final remaining = _lastFlush == null
        ? Duration.zero
        : interval - (_now() - _lastFlush!);
    if ((isUrgent?.call(event) ?? false) || remaining <= Duration.zero) {
      _schedule();
    } else {
      _cooldown = Timer(remaining, () {
        _cooldown = null;
        _schedule();
      });
    }
  }

  void _schedule() {
    if (_frame != null || _disposed || _pending.isEmpty) return;
    _frame = SchedulerBinding.instance.scheduleFrameCallback((_) {
      _frame = null;
      if (_disposed || _pending.isEmpty) return;
      final events = List<T>.unmodifiable(_pending);
      _pending.clear();
      _lastFlush = events.any((event) => !(isUrgent?.call(event) ?? false))
          ? _now()
          : null;
      onFlush(events);
    });
  }

  void clear() {
    _cooldown?.cancel();
    if (_frame case final frame?) {
      SchedulerBinding.instance.cancelFrameCallbackWithId(frame);
    }
    _cooldown = null;
    _frame = null;
    _lastFlush = null;
    _pending.clear();
  }

  void dispose() {
    _disposed = true;
    clear();
  }
}
