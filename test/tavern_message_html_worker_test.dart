import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/tavern/message_html.dart';
import 'package:kevera_next/tavern/message_html_worker.dart';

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
}
