import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/logging/application_log_capture.dart';

/// Ephemeral motion signals only; Android owns the refresh-rate policy.
class DisplayActivity extends WidgetsBindingObserver {
  DisplayActivity({MethodChannel? channel})
    : _channel = channel ?? const MethodChannel('kevera/platform/display');

  static final instance = DisplayActivity();
  final MethodChannel _channel;
  final Set<Object> _sources = {};
  final Map<Object, Timer> _timeouts = {};
  bool _foreground = true;
  bool _sent = false;
  String? _mode;
  String? _themeMode;

  void start() => WidgetsBinding.instance.addObserver(this);

  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _clear();
  }

  Future<void> _send(String method, Object value) async {
    try {
      await _channel.invokeMethod<void>(method, value);
    } on MissingPluginException {
      // Tests do not install the Android channel.
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled('platform/display', error, stack);
    }
  }

  void setMode(String value) {
    if (_mode == value) return;
    _mode = value;
    unawaited(_send('setMode', value));
  }

  /// Lets Android resolve its own night resources from the in-app theme.
  void setThemeMode(String value) {
    if (_themeMode == value) return;
    _themeMode = value;
    unawaited(_send('setThemeMode', value));
  }

  void setActive(Object source, bool active) {
    _timeouts.remove(source)?.cancel();
    if (active && _foreground) {
      _sources.add(source);
    } else {
      _sources.remove(source);
    }
    final next = _foreground && _sources.isNotEmpty;
    if (_sent == next) return;
    _sent = next;
    unawaited(_send('setActivity', next));
  }

  void pulse(Object source, Duration duration) {
    setActive(source, true);
    if (_foreground) {
      _timeouts[source] = Timer(duration, () => setActive(source, false));
    }
  }

  void _clear() {
    for (final timer in _timeouts.values) {
      timer.cancel();
    }
    _timeouts.clear();
    _sources.clear();
    if (_sent) {
      _sent = false;
      unawaited(_send('setActivity', false));
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _foreground = state == AppLifecycleState.resumed;
    if (!_foreground) _clear();
  }
}

class DisplayActivityScope extends StatefulWidget {
  const DisplayActivityScope({required this.child, super.key});
  final Widget child;

  @override
  State<DisplayActivityScope> createState() => _DisplayActivityScopeState();
}

class _DisplayActivityScopeState extends State<DisplayActivityScope>
    with WidgetsBindingObserver {
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.resumed) _clearMotion();
  }

  final _drag = Object();
  final Map<Object, Timer> _scrolls = {};

  void _clearMotion() {
    for (final timer in _scrolls.values) {
      timer.cancel();
    }
    for (final source in [..._scrolls.keys, _drag]) {
      DisplayActivity.instance.setActive(source, false);
    }
    _scrolls.clear();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _clearMotion();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) =>
      NotificationListener<ScrollNotification>(
        onNotification: (notification) {
          final source = notification.context;
          if (source == null) return false;
          if (notification is ScrollUpdateNotification &&
              (notification.scrollDelta ?? 0) != 0) {
            _scrolls.remove(source)?.cancel();
            DisplayActivity.instance.setActive(source, true);
            // Check actual scrolling rather than timing gaps between frames.
            // This also releases a source removed without an end notification.
            void check() {
              final scrolling =
                  source.mounted &&
                  (Scrollable.maybeOf(source)
                          ?.position
                          .isScrollingNotifier
                          .value ??
                      false);
              if (scrolling) {
                _scrolls[source] = Timer(
                  const Duration(milliseconds: 100),
                  check,
                );
              } else {
                _scrolls.remove(source);
                DisplayActivity.instance.setActive(source, false);
              }
            }

            _scrolls[source] = Timer(const Duration(milliseconds: 100), check);
          } else if (notification is ScrollEndNotification) {
            _scrolls.remove(source)?.cancel();
            DisplayActivity.instance.setActive(source, false);
          }
          return false;
        },
        child: Listener(
          onPointerMove: (_) => DisplayActivity.instance.pulse(
            _drag,
            const Duration(milliseconds: 100),
          ),
          onPointerUp: (_) => DisplayActivity.instance.setActive(_drag, false),
          onPointerCancel: (_) =>
              DisplayActivity.instance.setActive(_drag, false),
          child: widget.child,
        ),
      );
}

/// Tracks route animation lifetimes, including interactive back cancellation.
class DisplayRouteObserver extends NavigatorObserver {
  final Map<TransitionRoute<dynamic>, VoidCallback> _cleanup = {};

  void _track(Route<dynamic>? route) {
    if (route is! TransitionRoute<dynamic> || _cleanup.containsKey(route)) {
      return;
    }
    final animation = route.animation;
    if (animation == null) return;
    void changed(AnimationStatus status) {
      DisplayActivity.instance.setActive(
        route,
        status == AnimationStatus.forward || status == AnimationStatus.reverse,
      );
      if (status == AnimationStatus.dismissed) _remove(route);
    }

    animation.addStatusListener(changed);
    _cleanup[route] = () => animation.removeStatusListener(changed);
    changed(animation.status);
  }

  void _remove(Route<dynamic>? route) {
    _cleanup.remove(route)?.call();
    if (route != null) DisplayActivity.instance.setActive(route, false);
  }

  @override
  void didPush(Route<dynamic> route, Route<dynamic>? previousRoute) =>
      _track(route);
  @override
  void didPop(Route<dynamic> route, Route<dynamic>? previousRoute) =>
      _track(route);
  @override
  void didRemove(Route<dynamic> route, Route<dynamic>? previousRoute) =>
      _remove(route);
  @override
  void didReplace({Route<dynamic>? newRoute, Route<dynamic>? oldRoute}) {
    _remove(oldRoute);
    _track(newRoute);
  }

  void dispose() {
    for (final route in _cleanup.keys.toList()) {
      _remove(route);
    }
  }
}

/// Existing implicit transitions expose their changing target and duration here.
class DisplayTransition extends StatefulWidget {
  const DisplayTransition({
    required this.value,
    required this.duration,
    required this.child,
    super.key,
  });
  final Object? value;
  final Duration duration;
  final Widget child;

  @override
  State<DisplayTransition> createState() => _DisplayTransitionState();
}

class _DisplayTransitionState extends State<DisplayTransition> {
  @override
  void didUpdateWidget(DisplayTransition oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.value != widget.value) {
      DisplayActivity.instance.pulse(this, widget.duration);
    }
  }

  @override
  void dispose() {
    DisplayActivity.instance.setActive(this, false);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

extension DisplayTransitionWidget on Widget {
  Widget withDisplayTransition({
    required Object? value,
    required Duration duration,
  }) => DisplayTransition(value: value, duration: duration, child: this);
}
