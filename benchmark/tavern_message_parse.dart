// Standalone diagnostic entrypoint. Never imported by the shipping app.
// Reports through stdout so the numbers can be captured from a shell run.
// ignore_for_file: avoid_print
//
// Measures the display-only Markdown/HTML conversion of a message body, which
// runs once per message render inside the Tavern host. Run it before and after
// touching message_html.dart and compare against the numbers recorded in
// docs/tavern_helper.md; the body of a container block is where the old
// per-line rescan became quadratic.
//
// A plain long container is not enough to catch that: it stayed linear even
// before, because its tokens all matched on the same line. The degenerate
// fixtures below are the shapes whose retained tail used to grow without bound,
// so each line rescanned everything read so far.
//
//   dart run benchmark/tavern_message_parse.dart
import 'package:kevera_next/tavern/message_html.dart';

String _prose(int lines) => List.generate(
  lines,
  (index) => 'plain prose line $index without any tags at all',
).join('\n');

final _paragraphs = List.generate(
  4000,
  (index) => '<p>Line $index with <strong>inline</strong> markup.</p>',
).join('\n');

final fixtures = <String, String>{
  'preset draft':
      '<div class="draft"><style>.draft{color:pink}</style>\n'
      '<details><summary>Draft</summary>\n\n${_paragraphs.split('\n').take(20).join('\n')}\n'
      '</details></div>\n\n**Story**\n\n'
      '<div class="scene"><style>.scene{display:grid}</style>Reading room</div>',
  'wrapped container (300)':
      '<div class="wrapper">\n${_paragraphs.split('\n').take(300).join('\n')}\n</div>',
  'wrapped container (1500)':
      '<div class="wrapper">\n${_paragraphs.split('\n').take(1500).join('\n')}\n</div>',
  'wrapped container (4000)': '<div class="wrapper">\n$_paragraphs\n</div>',
  'prose (400)': _paragraphs.split('\n').take(400).join('\n'),
  'unclosed comment':
      '<div class="note">\n<!-- draft\n${_paragraphs.split('\n').take(600).join('\n')}\n</div>',
  // Degenerate shapes: one unterminated token followed by a long body.
  'script less-than (2000)':
      '<div class="wrapper">\n<script>\nvar x = 1 < 2;\n${_prose(2000)}\n</script>\n</div>',
  'style less-than (2000)':
      '<div class="wrapper">\n<style>\n.a { width: 1 < 2 }\n${_prose(2000)}\n</style>\n</div>',
  'stray less-than (2000)':
      '<div class="wrapper">\nvalue < 3\n${_prose(2000)}\n</div>',
  'attribute quote (2000)':
      '<div class="wrapper">\n<div class="\n${_prose(2000)}\n">\n</div>',
  'unterminated tag (2000)':
      '<div class="wrapper">\n<div\n${_prose(2000)}\n</div>',
};

void main() {
  for (final entry in fixtures.entries) {
    final source = entry.value;
    // Warm up, then average three runs on the same warm isolate.
    tavernMessageHtml(source);
    final watch = Stopwatch()..start();
    var blocks = 0;
    for (var run = 0; run < 3; run++) {
      blocks += tavernMessageHtml(source).length;
    }
    watch.stop();
    final micros = watch.elapsedMicroseconds / 3;
    final lines = source.split('\n').length;
    print(
      '${entry.key.padRight(22)} chars=${source.length.toString().padLeft(7)} '
      'lines=${lines.toString().padLeft(5)} '
      'parse=${(micros / 1000).toStringAsFixed(2).padLeft(8)}ms '
      'blocks=$blocks',
    );
  }
}
