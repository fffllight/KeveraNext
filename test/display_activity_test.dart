import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/platform/display_activity.dart';

void main() {
  testWidgets(
    'overlapping sources emit only aggregate transitions and reset on pause',
    (tester) async {
      const channel = MethodChannel('test/display');
      final calls = <MethodCall>[];
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, (
        call,
      ) async {
        calls.add(call);
        return null;
      });
      final activity = DisplayActivity(channel: channel);
      activity.start();
      final scroll = Object(), route = Object();
      activity.setActive(scroll, true);
      activity.setActive(scroll, true);
      activity.setActive(route, true);
      activity.setActive(scroll, false);
      expect(calls.map((c) => c.arguments), [true]);
      activity.setActive(route, false);
      expect(calls.map((c) => c.arguments), [true, false]);
      activity.pulse(scroll, const Duration(milliseconds: 200));
      activity.didChangeAppLifecycleState(AppLifecycleState.paused);
      activity.didChangeAppLifecycleState(AppLifecycleState.resumed);
      await tester.pump(const Duration(seconds: 1));
      expect(calls.map((c) => c.arguments), [true, false, true, false]);
      activity.dispose();
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        channel,
        null,
      );
    },
  );

  testWidgets('theme mode reaches Android once per change', (tester) async {
    const channel = MethodChannel('test/display-theme');
    final calls = <MethodCall>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, (
      call,
    ) async {
      calls.add(call);
      return null;
    });
    final activity = DisplayActivity(channel: channel);
    activity.setThemeMode('dark');
    activity.setThemeMode('dark');
    activity.setThemeMode('system');
    expect(calls.map((c) => (c.method, c.arguments)), [
      ('setThemeMode', 'dark'),
      ('setThemeMode', 'system'),
    ]);
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      channel,
      null,
    );
  });

  testWidgets('route transitions release after interrupted push and pop', (
    tester,
  ) async {
    const channel = MethodChannel('kevera/platform/display');
    final states = <bool>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, (
      call,
    ) async {
      if (call.method == 'setActivity') states.add(call.arguments as bool);
      return null;
    });
    final observer = DisplayRouteObserver();
    addTearDown(observer.dispose);
    addTearDown(DisplayActivity.instance.dispose);
    final navigator = GlobalKey<NavigatorState>();
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: navigator,
        navigatorObservers: [observer],
        home: const SizedBox(),
      ),
    );
    await tester.pumpAndSettle();
    states.clear();
    navigator.currentState!.push(
      MaterialPageRoute<void>(builder: (_) => const SizedBox()),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    // Material routes may reset their animation while installing it.
    expect(states.last, true);
    navigator.currentState!.pop();
    await tester.pumpAndSettle();
    expect(states.last, false);
    expect(states.where((value) => value).isNotEmpty, isTrue);
    observer.dispose();
    await tester.pumpWidget(const SizedBox());
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      channel,
      null,
    );
  });

  testWidgets(
    'scroll including ballistic motion ends and removed transitions clear activity',
    (tester) async {
      const channel = MethodChannel('kevera/platform/display');
      final states = <bool>[];
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, (
        call,
      ) async {
        if (call.method == 'setActivity') states.add(call.arguments as bool);
        return null;
      });
      final scroll = ScrollController();
      await tester.pumpWidget(
        MaterialApp(
          home: DisplayActivityScope(
            child: ListView.builder(
              controller: scroll,
              itemCount: 100,
              itemBuilder: (_, i) => SizedBox(height: 80, child: Text('$i')),
            ),
          ),
        ),
      );
      await tester.fling(find.byType(ListView), const Offset(0, -400), 1000);
      await tester.pumpAndSettle();
      expect(states.first, true);
      expect(states.last, false);
      states.clear();
      final motion = scroll.animateTo(
        1000,
        duration: const Duration(milliseconds: 180),
        curve: Curves.linear,
      );
      await tester.pumpAndSettle();
      await motion;
      expect(states, [true, false]);
      await tester.pumpWidget(const SizedBox());
      scroll.dispose();
      states.clear();
      Widget transition(int value) => MaterialApp(
        home: DisplayTransition(
          value: value,
          duration: const Duration(seconds: 1),
          child: const SizedBox(),
        ),
      );
      await tester.pumpWidget(transition(0));
      await tester.pumpWidget(transition(1));
      expect(states, [true]);
      await tester.pumpWidget(const SizedBox());
      expect(states, [true, false]);
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        channel,
        null,
      );
    },
  );
}
