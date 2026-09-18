import 'dart:async';
import 'dart:isolate';

import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/tavern/message_html.dart';
import 'package:kevera_next/tavern/message_html_worker.dart';

/// An entry point that throws before answering the handshake, so the only signal
/// the worker gets is the isolate's error on its control port.
void _crashingServer(SendPort events) => throw StateError('boom');

void main() {
  test('the worker renders the same blocks as the direct conversion', () async {
    const source =
        '<div class="draft"><style>.draft{color:pink}</style>\n\n'
        '<p>Neutral planning.</p></details></div>\n\n**Story**\n\n'
        '```dart\nprint(1);\n```';
    final worker = MessageHtmlWorker();
    addTearDown(worker.dispose);
    final blocks = await worker.render(source);
    expect(blocks, tavernMessageHtml(source));
  });

  test('concurrent requests are all answered by one worker', () async {
    final worker = MessageHtmlWorker();
    addTearDown(worker.dispose);
    final sources = List.generate(
      12,
      (index) => '<div class="box-$index">\n<p>body $index</p>\n</div>',
    );
    final results = await Future.wait(sources.map(worker.render));
    for (var index = 0; index < sources.length; index++) {
      expect(results[index], tavernMessageHtml(sources[index]));
    }
  });

  test('a render after dispose fails instead of hanging', () async {
    final worker = MessageHtmlWorker();
    await worker.render('<div>x</div>');
    await worker.dispose();
    expect(worker.render('<div>x</div>'), throwsStateError);
    await worker.dispose();
  });

  test(
    'disposing during startup fails the waiting render instead of hanging',
    () async {
      final worker = MessageHtmlWorker();
      // Deliberately unordered: the handshake may still be in flight when the
      // page goes away, and that render must not wait on a worker that is gone.
      final render = worker.render('<div>racing</div>');
      final disposed = worker.dispose();
      await expectLater(render, throwsStateError);
      await disposed;
    },
  );

  test('a failed startup fails its render and the next render recovers', () async {
    var attempts = 0;
    final worker = MessageHtmlWorker(
      spawn: (entryPoint, events, control) {
        attempts++;
        // The first spawn fails before any isolate exists; the second reaches a
        // real one. A failure must not leave the worker stuck on that attempt.
        if (attempts == 1) return Future.error(StateError('spawn refused'));
        return Isolate.spawn(
          entryPoint,
          events,
          onExit: control,
          onError: control,
        );
      },
    );
    addTearDown(worker.dispose);
    await expectLater(worker.render('<div>first</div>'), throwsStateError);
    expect(attempts, 1);
    final blocks = await worker.render('<div class="recovered">ok</div>');
    expect(attempts, 2);
    expect(blocks, tavernMessageHtml('<div class="recovered">ok</div>'));
  });

  test('a worker that crashes before the handshake fails its render', () async {
    final worker = MessageHtmlWorker(
      spawn: (entryPoint, events, control) => Isolate.spawn(
        _crashingServer,
        events,
        onExit: control,
        onError: control,
      ),
    );
    addTearDown(worker.dispose);
    await expectLater(worker.render('<div>lost</div>'), throwsStateError);
  });

  test('disposing while the spawn is still in flight completes', () async {
    final release = Completer<void>();
    final spawned = Completer<void>();
    final worker = MessageHtmlWorker(
      spawn: (entryPoint, events, control) async {
        spawned.complete();
        // Hold the spawn open so dispose() races the handshake that follows it.
        await release.future;
        return Isolate.spawn(
          entryPoint,
          events,
          onExit: control,
          onError: control,
        );
      },
    );
    final render = worker.render('<div>in flight</div>');
    // Attached before dispose rejects it, so the rejection is never unobserved.
    final fails = expectLater(render, throwsStateError);
    await spawned.future;
    final disposed = worker.dispose();
    // dispose() must not report success before the spawn's ports are released.
    var disposeDone = false;
    unawaited(disposed.then((_) => disposeDone = true));
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(disposeDone, isFalse);
    release.complete();
    await fails;
    await disposed;
    expect(disposeDone, isTrue);
  });
}
