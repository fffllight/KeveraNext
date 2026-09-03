import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/frame_event_coalescer.dart';

void main() {
  testWidgets('coalesces all pending events into the next frame', (
    tester,
  ) async {
    final batches = <List<int>>[];
    final coalescer = FrameEventCoalescer<int>(onFlush: batches.add);

    coalescer
      ..add(1)
      ..add(2)
      ..add(3);

    expect(batches, isEmpty);
    await tester.pump();
    expect(batches, [
      [1, 2, 3],
    ]);

    coalescer.add(4);
    await tester.pump();
    expect(batches.last, [4]);
    coalescer.dispose();
  });
}
