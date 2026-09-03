import 'package:flutter/scheduler.dart';

class FrameEventCoalescer<T> {
  FrameEventCoalescer({required this.onFlush});

  final void Function(List<T> events) onFlush;
  final List<T> _pending = <T>[];
  bool _frameScheduled = false;
  bool _disposed = false;

  void add(T event) {
    if (_disposed) {
      return;
    }
    _pending.add(event);
    if (_frameScheduled) {
      return;
    }
    _frameScheduled = true;
    SchedulerBinding.instance.scheduleFrameCallback((_) {
      _frameScheduled = false;
      if (_disposed || _pending.isEmpty) {
        _pending.clear();
        return;
      }
      final events = List<T>.unmodifiable(_pending);
      _pending.clear();
      onFlush(events);
    });
  }

  void dispose() {
    _disposed = true;
    _pending.clear();
  }
}
