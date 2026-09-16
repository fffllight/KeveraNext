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
