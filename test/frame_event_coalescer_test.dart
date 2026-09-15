import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/frame_event_coalescer.dart';

void main() {
  testWidgets(
    'overflow clears unrendered events and clear permits snapshot recovery',
    (tester) async {
      final batches = <List<int>>[];
      var overflows = 0;
      final coalescer = FrameEventCoalescer<int>(
        onFlush: batches.add,
        onOverflow: () => overflows++,
      );
      for (var i = 0; i <= FrameEventCoalescer.maxPendingEvents; i++) {
        coalescer.add(i);
      }
      await tester.pump();
      expect(overflows, 1);
      expect(batches, isEmpty);
      coalescer.add(42);
      await tester.pump();
      expect(batches, [
        [42],
      ]);
      coalescer.dispose();
    },
  );

  testWidgets(
    'batches at 30 Hz, urgent events flush in order, idle stays idle',
    (tester) async {
      final batches = <List<int>>[];
      final coalescer = FrameEventCoalescer<int>(
        onFlush: batches.add,
        now: () => Duration(
          microseconds: tester.binding.clock.now().microsecondsSinceEpoch,
        ),
        isUrgent: (event) => event == -1,
      );
      coalescer
        ..add(1)
        ..add(2)
        ..add(3);
      await tester.pump();
      expect(batches, [
        [1, 2, 3],
      ]);
      coalescer.add(4);
      await tester.pump(const Duration(milliseconds: 16));
      expect(batches.length, 1);
      await tester.pump(const Duration(milliseconds: 18));
      expect(batches.last, [4]);
      coalescer
        ..add(5)
        ..add(-1);
      await tester.pump();
      expect(batches.last, [5, -1]);
      await tester.pump(const Duration(seconds: 1));
      expect(tester.binding.hasScheduledFrame, isFalse);
      coalescer.add(6);
      await tester.pump();
      expect(batches.last, [6]);
      coalescer.dispose();
    },
  );

  testWidgets('dispose cancels pending timer and frame callbacks', (
    tester,
  ) async {
    final batches = <List<int>>[];
    final coalescer = FrameEventCoalescer<int>(onFlush: batches.add);
    coalescer.add(1);
    await tester.pump();
    coalescer.add(2);
    coalescer.dispose();
    await tester.pump(const Duration(seconds: 1));
    expect(batches, [
      [1],
    ]);
    final pending = FrameEventCoalescer<int>(onFlush: batches.add);
    pending.add(3);
    pending.dispose();
    await tester.pump();
    expect(batches, [
      [1],
    ]);
  });
}
