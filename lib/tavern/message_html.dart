import 'package:markdown/markdown.dart' as md;

/// Display-only conversion after the shared Tavern regex engine has run.
/// Full documents keep their own iframe; surrounding Markdown and HTML
/// fragments stay in order and never replace the stored message.
List<Map<String, Object>> tavernMessageHtml(String text) {
  final result = <Map<String, Object>>[];
  final fences = RegExp(
    r'^(`{3,}|~{3,})[^\n]*\n([\s\S]*?)^\1[ \t]*$',
    multiLine: true,
  );
  final document = RegExp(
    r'<(?:!doctype\s+html|html\b|head\b|body\b)',
    caseSensitive: false,
  );
  void fragment(String value) {
    if (value.trim().isEmpty) return;
    result.add({
      'isDocument': false,
      'html': md.markdownToHtml(
        value,
        blockSyntaxes: [_HtmlContainerSyntax()],
        extensionSet: md.ExtensionSet.gitHubWeb,
        encodeHtml: false,
      ),
    });
  }

  var start = 0;
  for (final match in fences.allMatches(text)) {
    final body = match[2]!;
    if (!document.hasMatch(body)) continue;
    fragment(text.substring(start, match.start));
    result.add({'html': body, 'isDocument': true});
    start = match.end;
  }
  fragment(text.substring(start));
  return result;
}

/// CommonMark ends a div block at the first blank line. Preset templates
/// contain blank lines inside nested markup; keep that container intact so
/// its indented SVG/HTML does not become a Markdown code block.
class _HtmlContainerSyntax extends md.BlockSyntax {
  static final _patterns = <String, RegExp>{};

  @override
  final pattern = RegExp(
    r'^ {0,3}<(div|details|section|article|aside|header|footer|main|table|figure)\b',
    caseSensitive: false,
  );

  /// Comments and `script`/`style` bodies are consumed whole so tag-like text
  /// inside them cannot open or close the container. End terminators are
  /// captured, because a match that ends without one only consumed the text
  /// seen so far and must be resumed on the next line.
  static RegExp _tokens(String tag) => _patterns.putIfAbsent(
    tag.toLowerCase(),
    () => RegExp(
      '<!--[\\s\\S]*?(?<commentEnd>-->|\$)|'
      '<(?:script|style)\\b[^>]*>[\\s\\S]*?(?<rawEnd></(?:script|style)\\s*>|\$)|'
      '<(?<closing>/?)$tag\\b(?:"[^"]*"|\'[^\']*\'|[^\'">])*>',
      caseSensitive: false,
    ),
  );

  @override
  md.Node parse(md.BlockParser parser) {
    final tag = pattern.firstMatch(parser.current.content)![1]!;
    final scanner = _ContainerScanner(_tokens(tag));
    final lines = <String>[];
    while (!parser.isDone) {
      final line = parser.current.content;
      lines.add(line);
      parser.advance();
      scanner.addLine(line);
      if (scanner.closed) break;
    }
    return md.Text(lines.join('\n'));
  }
}

enum _OpenToken { comment, raw }

/// Tracks container depth one line at a time. Rescanning the accumulated
/// source per line is quadratic for a container that spans a long body, so the
/// scan continues where the previous line stopped and only text that can still
/// join a token is carried over.
class _ContainerScanner {
  _ContainerScanner(this._tokens);

  static final _rawEnd = RegExp(
    r'</(?:script|style)\s*>',
    caseSensitive: false,
  );

  /// `<!--` only needs the dashes that can start `-->`; the rest of an
  /// unterminated comment can never affect the depth.
  static const _dash = 0x2d;

  final RegExp _tokens;
  int _depth = 0;
  String _tail = '';
  _OpenToken? _openToken;

  bool get closed => _depth <= 0;

  void addLine(String line) {
    final text = _tail.isEmpty ? line : '$_tail\n$line';
    _tail = '';
    var position = 0;
    while (true) {
      if (_openToken == _OpenToken.comment) {
        final end = text.indexOf('-->', position);
        if (end < 0) {
          _tail = _trailingDashes(text);
          return;
        }
        _openToken = null;
        position = end + 3;
        continue;
      }
      if (_openToken == _OpenToken.raw) {
        final end = _rawEndAt(text, position);
        if (end == null) {
          _tail = _fromLastTag(text, position);
          return;
        }
        _openToken = null;
        position = end;
        continue;
      }
      final token = _tokenAt(text, position);
      if (token == null) {
        _tail = _fromLastTag(text, position);
        return;
      }
      position = token.end;
      final closing = token.namedGroup('closing');
      if (closing != null) {
        _depth += closing.isEmpty ? 1 : -1;
        continue;
      }
      // A token that ends without its terminator only consumed the text seen so
      // far. Resume inside it on the next line and keep just the text that can
      // still join that terminator.
      final commentEnd = token.namedGroup('commentEnd');
      if (commentEnd != null) {
        if (commentEnd.isEmpty) {
          _openToken = _OpenToken.comment;
          _tail = _trailingDashes(text);
          return;
        }
        continue;
      }
      if (token.namedGroup('rawEnd')!.isEmpty) {
        _openToken = _OpenToken.raw;
        _tail = _terminatorTail(text, token.start);
        return;
      }
    }
  }

  /// The leftmost token at or after [position], exactly as a left-to-right
  /// scan of the whole text would find it.
  RegExpMatch? _tokenAt(String text, int position) {
    for (final token in _tokens.allMatches(text, position)) {
      return token;
    }
    return null;
  }

  int? _rawEndAt(String text, int position) {
    for (final end in _rawEnd.allMatches(text, position)) {
      return end.end;
    }
    return null;
  }

  /// A token always starts with `<`, so text before the last one cannot join
  /// a token and can be dropped.
  static String _fromLastTag(String text, int position) {
    final start = text.lastIndexOf('<');
    return start < position ? '' : text.substring(start);
  }

  /// A raw block terminator starts with `<`; text before the last one cannot
  /// complete it. The opening tag itself is not a candidate.
  static String _terminatorTail(String text, int openerStart) {
    final start = text.lastIndexOf('<');
    return start <= openerStart ? '' : text.substring(start);
  }

  static String _trailingDashes(String text) {
    var start = text.length;
    while (start > 0 &&
        text.length - start < 2 &&
        text.codeUnitAt(start - 1) == _dash) {
      start--;
    }
    return text.substring(start);
  }
}
