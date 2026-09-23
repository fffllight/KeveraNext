import 'package:markdown/markdown.dart' as md;

/// Display-only conversion after the shared Tavern regex engine has run.
/// Full documents keep their own iframe; surrounding Markdown and HTML
/// fragments stay in order and never replace the stored message.
List<Map<String, Object>> tavernMessageHtml(String text) {
  final result = <Map<String, Object>>[];
  final fences = RegExp(
    r'^ {0,3}((`|~)\2{2,})(?!\2)[^\n]*\n([\s\S]*?)^ {0,3}\1\2*[ \t]*$',
    multiLine: true,
  );
  final document = RegExp(
    r'^\s*(?:<!--[\s\S]*?-->\s*)*<(?:!doctype\s+html|html\b|head\b|body\b)',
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
    final body = match[3]!;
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
    final scanner = _ContainerScanner(tag);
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

/// One candidate token: a container tag or raw opening tag whose closing `>` has
/// not been read yet. While it is unterminated it changes nothing, and later
/// text is read as if it were not there, which is what a left-to-right match of
/// the whole source does. Frames nest because a candidate can start inside an
/// earlier one's attribute text.
class _Candidate {
  _Candidate({
    required this.depthAtPush,
    required this.closing,
    required this.raw,
  });

  /// The depth this candidate saw when it started. Its match covers everything
  /// read since, so completing it restores that depth and discards whatever was
  /// nested inside.
  final int depthAtPush;
  final bool closing;
  final bool raw;

  /// The attribute quote this candidate is inside, or 0. Raw opening tags have
  /// no quoted attributes, so they never set it.
  int quote = 0;
}

/// Tracks container depth one line at a time, without retaining the text it has
/// already read: a container spanning a long body costs one pass over it.
///
/// The per-line rescan this replaced matched the whole accumulated source with
/// one alternation of three tokens and summed the depth. This scanner walks the
/// characters once and keeps only the state each alternative needs:
///
/// * a comment matches to the end of the input, so after `<!--` only `-->`
///   matters;
/// * a raw block ignores tags until `</script>` or `</style>` — either one, as
///   upstream accepts — with the opening tag's `>`, the terminator's optional
///   whitespace, and a bounded candidate tail kept as flags;
/// * a container tag ends at the first `>` outside a quoted attribute, so only
///   the open quote character is remembered.
///
/// A name split across a line break can never be read as a token, because the
/// source joins lines with a newline, so no partial name is carried over.
class _ContainerScanner {
  _ContainerScanner(this._tag) {
    _tagNames = <String>[_tag.toLowerCase()];
  }

  /// Retained so a stack of unterminated candidates stays bounded. Real preset
  /// markup does not nest them; past this depth new candidate starts are read
  /// as text instead of being tracked.
  static const _maxCandidates = 16;

  static const _lessThan = 0x3c;
  static const _greaterThan = 0x3e;
  static const _slash = 0x2f;
  static const _bang = 0x21;
  static const _dash = 0x2d;
  static const _doubleQuote = 0x22;
  static const _singleQuote = 0x27;
  static const _underscore = 0x5f;
  static const _zero = 0x30;
  static const _nine = 0x39;
  static const _upperA = 0x41;
  static const _upperZ = 0x5a;
  static const _lowerA = 0x61;
  static const _lowerZ = 0x7a;

  static const _rawOpeners = <String>['script', 'style'];
  static const _rawTerminators = <String>['</script', '</style'];

  final String _tag;
  late final List<String> _tagNames;

  int _depth = 0;
  bool get closed => _depth <= 0;

  /// Inside `<!-- ... -->`; `_commentDashes` counts the run of `-` that could
  /// still finish `-->`. The run cannot continue on the next line, so it is
  /// dropped when one ends.
  bool _inComment = false;
  int _commentDashes = 0;

  /// Inside a `script`/`style` body. `_rawTail` is the bounded tail that could
  /// still become `</script` or `</style`; a name cannot span a line break, so
  /// it is dropped at the end of a line. `_rawAwaitingEnd` means one was read
  /// and only whitespace and `>` may follow, which the terminator's `\s*`
  /// allows across any number of line breaks.
  bool _inRaw = false;
  String _rawTail = '';
  bool _rawAwaitingEnd = false;

  final List<_Candidate> _candidates = [];

  void addLine(String line) {
    _commentDashes = 0;
    _rawTail = '';
    var index = 0;
    while (index < line.length) {
      if (_advanceCandidates(line, index)) {
        index++;
        continue;
      }
      if (_inComment) {
        index = _readComment(line, index);
        continue;
      }
      if (_inRaw) {
        index = _readRaw(line, index);
        continue;
      }
      final next = _unitAt(line, index) == _lessThan
          ? _startToken(line, index)
          : null;
      index = next ?? index + 1;
    }
  }

  /// Reads the character at [index] for every pending candidate, outermost
  /// first. Returns true when one completed, because a completed candidate
  /// consumed that character and its whole span.
  bool _advanceCandidates(String line, int index) {
    final unit = _unitAt(line, index);
    for (var position = 0; position < _candidates.length; position++) {
      final candidate = _candidates[position];
      if (candidate.quote != 0) {
        if (unit == candidate.quote) candidate.quote = 0;
        continue;
      }
      if (unit == _greaterThan) {
        _complete(position);
        return true;
      }
      if (!candidate.raw && (unit == _doubleQuote || unit == _singleQuote)) {
        candidate.quote = unit;
      }
    }
    return false;
  }

  /// Applies a candidate whose `>` arrived. Its match covers everything from its
  /// own `<`, so the candidates opened inside it are dropped and the depth
  /// returns to what it saw plus its own contribution.
  void _complete(int position) {
    final candidate = _candidates.removeAt(position);
    if (position < _candidates.length) {
      _candidates.removeRange(position, _candidates.length);
    }
    // A comment or raw block that started inside this candidate never existed.
    _inComment = false;
    _commentDashes = 0;
    _inRaw = false;
    _rawTail = '';
    _rawAwaitingEnd = false;
    if (candidate.raw) {
      _inRaw = true;
      return;
    }
    _depth = candidate.depthAtPush + (candidate.closing ? -1 : 1);
  }

  int _readComment(String line, int index) {
    final unit = _unitAt(line, index);
    if (unit == _dash) {
      if (_commentDashes < 2) _commentDashes++;
      return index + 1;
    }
    if (unit == _greaterThan && _commentDashes == 2) {
      _inComment = false;
      _commentDashes = 0;
      return index + 1;
    }
    _commentDashes = 0;
    return index + 1;
  }

  int _readRaw(String line, int index) {
    final unit = _unitAt(line, index);
    if (_rawAwaitingEnd) {
      if (unit == _greaterThan) {
        _inRaw = false;
        _rawAwaitingEnd = false;
        return index + 1;
      }
      if (_isSpace(unit)) return index + 1;
      // This `</name` cannot complete, so it was body text. Read this character
      // again: it may start the next terminator.
      _rawAwaitingEnd = false;
      _rawTail = '';
      return index;
    }
    if (_rawTail.isEmpty && unit != _lessThan) return index + 1;
    final next = '$_rawTail${String.fromCharCode(unit).toLowerCase()}';
    if (_rawTerminators.contains(next)) {
      _rawTail = '';
      _rawAwaitingEnd = true;
      return index + 1;
    }
    _rawTail = _isRawPrefix(next) ? next : (unit == _lessThan ? '<' : '');
    return index + 1;
  }

  /// Starts a comment, a raw block or the container tag at the `<` at [index],
  /// and returns where to continue. Returns null when no token can start here,
  /// so the `<` is ordinary text and is skipped.
  int? _startToken(String line, int index) {
    final second = _unitAt(line, index + 1);
    if (second == _bang) {
      // The opener cannot span a line break, so a partial `<!` is text.
      if (_unitAt(line, index + 2) != _dash ||
          _unitAt(line, index + 3) != _dash) {
        return null;
      }
      _inComment = true;
      _commentDashes = 0;
      return index + 4;
    }
    if (second == _slash) {
      if (_matchName(line, index + 2, _tagNames) == null) return null;
      return _open(closing: true, raw: false, index: index);
    }
    if (_matchName(line, index + 1, _rawOpeners) != null) {
      return _open(closing: false, raw: true, index: index);
    }
    if (_matchName(line, index + 1, _tagNames) == null) return null;
    return _open(closing: false, raw: false, index: index);
  }

  int _open({required bool closing, required bool raw, required int index}) {
    if (_candidates.length < _maxCandidates) {
      _candidates.add(
        _Candidate(depthAtPush: _depth, closing: closing, raw: raw),
      );
    }
    return index + 1;
  }

  /// The name starting at [start] when it fully matches one of [names] and ends
  /// on a word boundary. End of line satisfies the boundary, because the source
  /// joins lines with a newline; a name that would have to continue on the next
  /// line never matches, and one followed by another word character belongs to a
  /// different word.
  static String? _matchName(String line, int start, List<String> names) {
    var matched = '';
    for (var offset = 0; ; offset++) {
      final unit = _unitAt(line, start + offset);
      if (matched.isNotEmpty) {
        return unit < 0 || !_isWord(unit) ? matched : null;
      }
      if (unit < 0) return null;
      final char = String.fromCharCode(unit).toLowerCase();
      var viable = false;
      for (final name in names) {
        if (offset >= name.length ||
            name.codeUnitAt(offset) != char.codeUnitAt(0)) {
          continue;
        }
        viable = true;
        if (name.length == offset + 1) matched = name;
      }
      if (!viable) return null;
    }
  }

  static bool _isRawPrefix(String value) => _rawTerminators.any(
    (terminator) =>
        terminator.length > value.length && terminator.startsWith(value),
  );

  static bool _isWord(int unit) =>
      (unit >= _zero && unit <= _nine) ||
      (unit >= _upperA && unit <= _upperZ) ||
      (unit >= _lowerA && unit <= _lowerZ) ||
      unit == _underscore;

  /// The whitespace set the terminator regex accepts between the name and `>`.
  static bool _isSpace(int unit) {
    if (unit == 0x20 || (unit >= 0x09 && unit <= 0x0d)) return true;
    if (unit >= 0x2000 && unit <= 0x200a) return true;
    return unit == 0xa0 ||
        unit == 0x1680 ||
        unit == 0x2028 ||
        unit == 0x2029 ||
        unit == 0x202f ||
        unit == 0x205f ||
        unit == 0x3000 ||
        unit == 0xfeff;
  }

  static int _unitAt(String line, int index) =>
      index < line.length ? line.codeUnitAt(index) : -1;
}
