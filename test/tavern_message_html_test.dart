import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/tavern/message_html.dart';
import 'package:markdown/markdown.dart' as md;

/// The scan this file replaced: every line rescans the whole accumulated
/// source. Used only to prove the incremental scanner keeps its semantics.
class _ReferenceContainerSyntax extends md.BlockSyntax {
  @override
  final pattern = RegExp(
    r'^ {0,3}<(div|details|section|article|aside|header|footer|main|table|figure)\b',
    caseSensitive: false,
  );

  @override
  md.Node parse(md.BlockParser parser) {
    final tag = pattern.firstMatch(parser.current.content)![1]!;
    final tokens = RegExp(
      '<!--[\\s\\S]*?(?:-->|\$)|'
      '<(?:script|style)\\b[^>]*>[\\s\\S]*?(?:</(?:script|style)\\s*>|\$)|'
      '<(/?)$tag\\b(?:"[^"]*"|\'[^\']*\'|[^\'">])*>',
      caseSensitive: false,
    );
    final lines = <String>[];
    while (!parser.isDone) {
      lines.add(parser.current.content);
      parser.advance();
      final source = lines.join('\n');
      var depth = 0;
      for (final token in tokens.allMatches(source)) {
        if (token[1] != null) depth += token[1]!.isEmpty ? 1 : -1;
      }
      if (depth <= 0) return md.Text(source);
    }
    return md.Text(lines.join('\n'));
  }
}

String renderReference(String text) => md.markdownToHtml(
  text,
  blockSyntaxes: [_ReferenceContainerSyntax()],
  extensionSet: md.ExtensionSet.gitHubWeb,
  encodeHtml: false,
);

String renderCurrent(String text) {
  final block = tavernMessageHtml(text).single;
  return block['html'] as String;
}

void main() {
  test('display fragments preserve preset CSS and collapsed draft details', () {
    const source = '''
<div class="draft"><style>.draft { color: pink; }</style>
  <details><summary>Draft</summary>

    <div><svg><path d="M0 0"/></svg></div>

    <p>Neutral planning.</p></details></div>

**Story**

<div class="scene"><style>.scene { display: grid; }</style>Reading room</div>
''';
    final block = tavernMessageHtml(source).single;
    expect(block['isDocument'], isFalse);
    final html = block['html'] as String;
    expect(html, contains('<style>.draft { color: pink; }</style>'));
    expect(html, contains('<details><summary>Draft</summary>'));
    expect(html, isNot(contains('<pre>')));
    expect(html, contains('<div><svg><path d="M0 0"/></svg></div>'));
    expect(html, isNot(contains('<details open')));
    expect(html, contains('<strong>Story</strong>'));
    expect(html, contains('<style>.scene { display: grid; }</style>'));
  });

  test('text-labelled HTML documents render between surrounding Markdown', () {
    final html = tavernMessageHtml('''Before

```text
<!doctype html><html><head><style>body{color:blue}</style></head>
<body><p>Status</p></body></html>
```

After

```dart
print('plain code');
```
''');
    expect(html, hasLength(3));
    expect(html.first['html'], contains('<p>Before</p>'));
    expect(html[1]['isDocument'], isTrue);
    expect(html[1]['html'], startsWith('<!doctype html>'));
    expect(html.last['html'], contains('<p>After</p>'));
    expect(html.last['html'], contains('<pre><code class="language-dart">'));
  });

  test('HTML strings in fenced code do not become message documents', () {
    final blocks = tavernMessageHtml('''
```javascript
const template = "<body>text</body>";
```
''');
    expect(blocks, hasLength(1));
    expect(blocks.single['isDocument'], isFalse);
    expect(
      blocks.single['html'],
      contains('<pre><code class="language-javascript">'),
    );
    final document = tavernMessageHtml('''
```html
<!-- example -->
<!doctype html><html><head></head><body>text</body></html>
```
''');
    expect(document.single['isDocument'], isTrue);
  });

  test('longer closing fences still render HTML documents', () {
    for (final marker in ['`', '~']) {
      final blocks = tavernMessageHtml('''
${List.filled(3, marker).join()}html
<!doctype html><html><body>card</body></html>
${List.filled(4, marker).join()}
''');
      expect(blocks, hasLength(1));
      expect(blocks.single['isDocument'], isTrue, reason: marker);
    }
    final shortClose = tavernMessageHtml('''
````html
<!doctype html><html><body>card</body></html>
```
''');
    expect(shortClose.single['isDocument'], isFalse);
    final mixedClose = tavernMessageHtml('''
```html
<!doctype html><html><body>card</body></html>
```~
''');
    expect(mixedClose.single['isDocument'], isFalse);
  });

  test('indented Markdown fences still render HTML documents', () {
    for (var spaces = 1; spaces <= 3; spaces++) {
      final indent = List.filled(spaces, ' ').join();
      final blocks = tavernMessageHtml('''
$indent```html
<!doctype html><html><body>card</body></html>
$indent```
''');
      expect(blocks, hasLength(1));
      expect(blocks.single['isDocument'], isTrue, reason: '$spaces spaces');
    }
    final codeBlock = tavernMessageHtml('''
    ```html
<!doctype html><html><body>card</body></html>
    ```
''');
    expect(codeBlock.single['isDocument'], isFalse);
  });

  // Frames the incremental scan against the per-line rescan it replaced. Each
  // shape exercises a boundary the retention rule can get wrong.
  const shapes = <String, String>{
    'closed container': '<div class="a">\n\n<p>text</p>\n\n</div>\n\ntail',
    'nested containers':
        '<div class="a">\n<div class="b">\n<p>x</p>\n</div>\n</div>',
    'blank lines kept': '<details>\n\n\n<p>draft</p>\n\n\n</details>\n\nafter',
    'unclosed container': '<div class="a">\n<p>one</p>\n<p>two</p>',
    'sibling containers': '<div>\none</div><div>\ntwo</div>',
    'comment across lines': '<div>\n<!-- comment\nstill comment -->\n</div>',
    'unterminated comment': '<div>\n<!-- comment\n<p>hidden</p>\n</div>',
    'closing tag in comment': '<div>\n<!-- </div> -->\n<p>x</p>\n</div>',
    'comment reopening': '<div>\n<!-- a -->\n</div>\n<!-- later',
    'style across lines': '<div>\n<style>\n.a { color: red }\n</style>\n</div>',
    'unterminated style': '<div>\n<style>\n.a { color: red }\n</div>',
    'script with fake tag': '<div>\n<script>var x = "</div>";</script>\n</div>',
    'script closed by style': '<div>\n<script>\n</style>\n</div>',
    'quoted attribute newline': '<div\n  class="a>b"\n>\n<p>x</p>\n</div>',
    'attribute with quotes': '<div class=\'a\'>\n<p>x</p>\n</div>',
    'tag split across lines': '<div\nclass="a">\n</div>',
    'stray closing tag': '<div>\n</span>\n</div>',
    'stray tag fragment': '<div>\nvalue < 3 and </div>\n</div>',
    'partial tag then text': '<div>\n<div\nplain text\n</div>',
    'uppercase tags': '<DIV CLASS="A">\n<P>x</P>\n</DIV>',
    'indented container': '  <div>\n  <p>x</p>\n  </div>',
    'deeper indentation': '   <figure>\n<img src="a">\n      </figure>',
    'container inside code fence':
        '<div>\n\n```\n<div>not a block</div>\n```\n\n</div>',
    'html block after container': '<div>\n</div>\n\n<span>plain</span>',
    'table container':
        '<table>\n<tr><td>a</td></tr>\n\n<tr><td>b</td></tr>\n</table>',
    'sections with headings': '<section>\n# Heading\n\ntext\n</section>',
    'details no summary': '<details>\n\n<p>body</p>',
    'empty container': '<div></div>',
    'inline div only': '<div>inline</div>\n\nparagraph',
    'nested same line': '<div><div>x</div></div>',
    'trailing dashes': '<div>\n<!--\nword--\n</div>',
    'terminator on later line': '<div>\n<style>\n.a{}\n</style>\n</div>',
    // The shapes whose retained tail used to grow without bound. Each one made
    // the previous scanner rescan a longer prefix on every line.
    'unterminated script with less-than':
        '<div>\n<script>\nvar x = 1 < 2;\nplain line\n</script>\n</div>',
    'unterminated style with less-than':
        '<div>\n<style>\n.a { width: 1 < 2 }\nplain line\n</style>\n</div>',
    'stray less-than then prose': '<div>\nvalue < 3\nplain line\n</div>',
    'attribute quote across lines':
        '<div>\n<div class="\nplain line\n">\n</div>',
    'unterminated tag before prose': '<div>\n<div\nplain line',
  };

  test('the incremental container scan matches the per-line rescan', () {
    for (final entry in shapes.entries) {
      expect(
        renderCurrent(entry.value),
        renderReference(entry.value),
        reason: 'shape: ${entry.key}',
      );
    }
  });

  test('a container spanning a long body stays near-linear', () {
    // 4000 body lines: the per-line rescan is quadratic here and needs minutes.
    // The container body is emitted as raw HTML, so this measures the scan.
    final body = List.generate(
      4000,
      (index) => '<p>Line $index with <strong>inline</strong> markup.</p>',
    ).join('\n');
    final watch = Stopwatch()..start();
    final html = tavernMessageHtml('<div class="wrapper">\n$body\n</div>')
        .single;
    watch.stop();
    expect(html['isDocument'], isFalse);
    expect(html['html'], contains('<p>Line 3999 with <strong>inline</strong>'));
    expect(html['html'], endsWith('</div>\n'));
    expect(
      watch.elapsed,
      lessThan(const Duration(seconds: 20)),
      reason: 'semantics held, so this only guards against a quadratic rescan',
    );
  });

  // A plain long container only proves the common path is linear. These are the
  // shapes that made the previous scanner quadratically rescan everything it
  // had already read, because one unterminated token kept every earlier line
  // live in the retained tail.
  String prose(int lines) => List.generate(
    lines,
    (index) => 'plain prose line $index without tags',
  ).join('\n');
  final degenerate = <String, String Function(int)>{
    'script less-than then prose': (lines) =>
        '<div class="wrapper">\n<script>\nvar x = 1 < 2;\n'
        '${prose(lines)}\n</script>\n</div>',
    'style less-than then prose': (lines) =>
        '<div class="wrapper">\n<style>\n.a { width: 1 < 2 }\n'
        '${prose(lines)}\n</style>\n</div>',
    'stray less-than then prose': (lines) =>
        '<div class="wrapper">\nvalue < 3\n${prose(lines)}\n</div>',
    'attribute quote across lines': (lines) =>
        '<div class="wrapper">\n<div class="\n${prose(lines)}\n">\n</div>',
    'unterminated tag before prose': (lines) =>
        '<div class="wrapper">\n<div\n${prose(lines)}\n</div>',
  };

  test('degenerate container shapes stay near-linear as the body grows', () {
    const small = 1000;
    const large = 4000;
    Duration time(String Function(int) build, int lines) {
      final source = build(lines);
      tavernMessageHtml(source); // warm the same fixtures being measured
      final watch = Stopwatch()..start();
      tavernMessageHtml(source);
      watch.stop();
      return watch.elapsed;
    }

    for (final entry in degenerate.entries) {
      final fast = time(entry.value, small);
      final slow = time(entry.value, large);
      // Four times the lines is four times the work when the scan is linear.
      // The floor absorbs timer noise on the sub-millisecond shapes; the
      // quadratic form these shapes used to hit grows by roughly 16x.
      expect(
        slow.inMicroseconds,
        lessThan(fast.inMicroseconds * 8 + 20000),
        reason:
            'shape: ${entry.key} grew from ${fast.inMicroseconds}us '
            'to ${slow.inMicroseconds}us',
      );
    }
  });
}
