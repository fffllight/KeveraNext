import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/tavern/message_html.dart';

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
    final html = tavernMessageHtml(source).single;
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
    expect(html.first, contains('<p>Before</p>'));
    expect(html[1], startsWith('<!doctype html>'));
    expect(html.last, contains('<p>After</p>'));
    expect(html.last, contains('<pre><code class="language-dart">'));
  });
}
