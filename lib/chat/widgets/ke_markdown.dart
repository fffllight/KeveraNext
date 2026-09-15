import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_markdown_plus/flutter_markdown_plus.dart';
import 'package:markdown/markdown.dart' as md;
import 'package:kevera_next/l10n/l10n.dart';

import '../../settings/display_settings_scope.dart';
import '../../theme/kevera_theme.dart';

/// Markdown renderer styled with KeTokens.
/// Supports inline styles, lists, quotes, tables, and fenced code blocks with a copy button.
class KeMarkdown extends StatefulWidget {
  const KeMarkdown({
    super.key,
    required this.data,
    this.selectable = true,
    this.fontFamily,
    this.fontSize,
    this.lineHeight,
    this.pPadding,
    this.onTapLink,
    this.onTapText,
  });

  final String data;
  final bool selectable;
  final VoidCallback? onTapText;
  final MarkdownTapLinkCallback? onTapLink;

  /// Prose family override for this markdown body; null inherits the
  /// ambient app font (Anthropic Sans). Assistant messages pass
  /// [kKeFontSerif] for Claude-style serif prose.
  final String? fontFamily;
  final double? fontSize;
  final double? lineHeight;
  final EdgeInsets? pPadding;

  @override
  State<KeMarkdown> createState() => _KeMarkdownState();
}

class _KeMarkdownState extends State<KeMarkdown> {
  Object? _styleKey;
  late MarkdownStyleSheet _styleSheet;
  static final _builders = <String, MarkdownElementBuilder>{
    'pre': _KeCodeBlockBuilder(),
  };

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final typography = tokens.typography;

    final key = (
      tokens,
      widget.fontFamily,
      widget.fontSize,
      widget.lineHeight,
      widget.pPadding,
    );
    if (_styleKey != key) {
      _styleKey = key;
      final baseStyle = typography.body.copyWith(
        color: colors.textPrimary,
        fontSize: widget.fontSize,
        height: widget.lineHeight,
        fontFamily: widget.fontFamily,
        fontFamilyFallback: widget.fontFamily == null ? null : kKeFontFallback,
      );

      _styleSheet = MarkdownStyleSheet(
        a: TextStyle(color: colors.accent),
        p: baseStyle,
        pPadding: widget.pPadding ?? EdgeInsets.only(bottom: tokens.spacing.sm),
        h1: typography.title.copyWith(
          color: colors.textPrimary,
          fontWeight: FontWeight.bold,
        ),
        h2: typography.headline.copyWith(
          color: colors.textPrimary,
          fontWeight: FontWeight.bold,
        ),
        h3: typography.subheadline.copyWith(
          color: colors.textPrimary,
          fontWeight: FontWeight.w600,
        ),
        h4: typography.bodyMedium.copyWith(
          color: colors.textPrimary,
          fontWeight: FontWeight.w600,
        ),
        h5: typography.body.copyWith(
          color: colors.textSecondary,
          fontWeight: FontWeight.w600,
        ),
        h6: typography.caption.copyWith(
          color: colors.textSecondary,
          fontWeight: FontWeight.w600,
        ),
        em: baseStyle.copyWith(fontStyle: FontStyle.italic),
        strong: baseStyle.copyWith(fontWeight: FontWeight.bold),
        del: baseStyle.copyWith(decoration: TextDecoration.lineThrough),
        blockquote: baseStyle.copyWith(
          color: colors.textSecondary,
          fontStyle: FontStyle.italic,
        ),
        blockquotePadding: EdgeInsets.symmetric(
          horizontal: tokens.spacing.md,
          vertical: tokens.spacing.xs,
        ),
        blockquoteDecoration: BoxDecoration(
          border: Border(
            left: BorderSide(
              color: colors.accent.withValues(alpha: 0.6),
              width: 3.0,
            ),
          ),
        ),
        code: typography.code.copyWith(
          color: colors.accent,
          backgroundColor: colors.surfaceElevated.withValues(alpha: 0.6),
        ),
        codeblockPadding: EdgeInsets.zero,
        codeblockDecoration: const BoxDecoration(),
        horizontalRuleDecoration: BoxDecoration(
          border: Border(
            top: BorderSide(
              color: colors.separator.withValues(alpha: 0.4),
              width: 0.8,
            ),
          ),
        ),
        tableBody: baseStyle,
        tableHead: typography.bodyMedium.copyWith(
          fontWeight: FontWeight.bold,
          color: colors.textPrimary,
        ),
        tableBorder: TableBorder.all(
          color: colors.separator.withValues(alpha: 0.3),
          width: 0.5,
        ),
        tableCellsPadding: EdgeInsets.all(tokens.spacing.xs),
        listBullet: baseStyle.copyWith(color: colors.accent),
        listIndent: 20.0,
      );
    }

    final body = MarkdownBody(
      data: widget.data,
      selectable: false,
      checkboxBuilder: (checked) => Semantics(
        checked: checked,
        child: Container(
          width: 20,
          height: 20,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: checked ? colors.accent : null,
            border: checked
                ? null
                : Border.all(color: colors.textTertiary, width: 1.5),
          ),
          child: checked
              ? Icon(Icons.check, size: 14, color: colors.onAccent)
              : null,
        ),
      ),
      styleSheet: _styleSheet,
      builders: _builders,
      onTapLink: widget.onTapLink,
    );
    final content = GestureDetector(onTap: widget.onTapText, child: body);
    if (!widget.selectable) return content;
    // Select across Markdown blocks without the dependency's Android handles.
    return SelectionArea(
      selectionControls: cupertinoTextSelectionHandleControls,
      contextMenuBuilder: KeSelectionToolbar.region,
      magnifierConfiguration: KeSelectionToolbar.magnifierConfiguration,
      child: content,
    );
  }
}

class _KeCodeBlockBuilder extends MarkdownElementBuilder {
  @override
  bool isBlockElement() => true;

  @override
  Widget? visitElementAfterWithContext(
    BuildContext context,
    md.Element element,
    TextStyle? preferredStyle,
    TextStyle? parentStyle,
  ) {
    String language = '';
    if (element.children != null && element.children!.isNotEmpty) {
      final first = element.children!.first;
      if (first is md.Element) {
        final cls = first.attributes['class'] ?? '';
        if (cls.startsWith('language-')) {
          language = cls.substring('language-'.length);
        }
      }
    }

    final code = element.textContent.trimRight();

    return KeCodeBlock(code: code, language: language);
  }
}

/// Standalone styled code block with copy action.
class KeCodeBlock extends StatefulWidget {
  const KeCodeBlock({super.key, required this.code, this.language = ''});

  final String code;
  final String language;

  @override
  State<KeCodeBlock> createState() => _KeCodeBlockState();
}

class _KeCodeBlockState extends State<KeCodeBlock> {
  bool _copied = false;
  bool _expanded = false;
  Timer? _resetTimer;

  @override
  void dispose() {
    _resetTimer?.cancel();
    super.dispose();
  }

  void _copy() {
    Clipboard.setData(ClipboardData(text: widget.code));
    HapticFeedback.selectionClick();
    _resetTimer?.cancel();
    setState(() => _copied = true);
    _resetTimer = Timer(const Duration(seconds: 2), () {
      if (mounted) {
        setState(() => _copied = false);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final display = DisplaySettingsScope.of(context);

    final displayLang = widget.language.isEmpty
        ? context.l10n.codeLanguage
        : widget.language;

    final lines = widget.code.split('\n');
    final threshold = display.autoCollapseCodeBlock
        ? display.autoCollapseCodeBlockLines.toInt()
        : null;
    final shouldCollapse = threshold != null && lines.length > threshold;
    final shown = shouldCollapse && !_expanded
        ? lines.take(threshold).join('\n')
        : widget.code;

    final codeStyle = tokens.typography.code.copyWith(
      height: 1.45,
      color: colors.textPrimary,
    );

    return Container(
      margin: EdgeInsets.symmetric(vertical: tokens.spacing.sm),
      decoration: BoxDecoration(
        color: colors.surfaceElevated.withValues(alpha: 0.85),
        borderRadius: BorderRadius.circular(tokens.radii.control),
        border: Border.all(
          color: colors.separator.withValues(alpha: 0.3),
          width: 0.5,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          // Header Bar
          Container(
            padding: EdgeInsets.symmetric(
              horizontal: tokens.spacing.md,
              vertical: 4,
            ),
            decoration: BoxDecoration(
              color: colors.surface.withValues(alpha: 0.5),
              border: Border(
                bottom: BorderSide(
                  color: colors.separator.withValues(alpha: 0.2),
                  width: 0.5,
                ),
              ),
            ),
            child: Row(
              children: [
                Text(
                  displayLang.toLowerCase(),
                  style: tokens.typography.caption.copyWith(
                    color: colors.textSecondary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const Spacer(),
                KePressable(
                  borderRadius: BorderRadius.circular(tokens.radii.xs),
                  onPressed: _copy,
                  child: ConstrainedBox(
                    constraints: BoxConstraints(
                      minHeight: context.keTokens.sizes.tapTarget,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6,
                        vertical: 2,
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(
                            _copied ? Icons.check : Icons.copy_outlined,
                            size: 13,
                            color: _copied
                                ? colors.accent
                                : colors.textSecondary,
                          ),
                          const SizedBox(width: 4),
                          Text(
                            _copied ? context.l10n.copied : context.l10n.copy,
                            style: tokens.typography.caption.copyWith(
                              color: _copied
                                  ? colors.accent
                                  : colors.textSecondary,
                              fontSize: 11,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
          // Code Content
          if (display.codeBlockWrap)
            Padding(
              padding: EdgeInsets.all(tokens.spacing.md),
              child: SelectableText(
                selectionControls: cupertinoTextSelectionHandleControls,
                contextMenuBuilder: KeSelectionToolbar.editable,
                magnifierConfiguration:
                    KeSelectionToolbar.magnifierConfiguration,
                shown,
                style: codeStyle,
              ),
            )
          else
            SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              padding: EdgeInsets.all(tokens.spacing.md),
              child: SelectableText(
                selectionControls: cupertinoTextSelectionHandleControls,
                contextMenuBuilder: KeSelectionToolbar.editable,
                magnifierConfiguration:
                    KeSelectionToolbar.magnifierConfiguration,
                shown,
                style: codeStyle,
              ),
            ),
          if (shouldCollapse)
            KePressable(
              onPressed: () => setState(() => _expanded = !_expanded),
              child: ConstrainedBox(
                constraints: BoxConstraints(
                  minHeight: context.keTokens.sizes.tapTarget,
                ),
                child: Padding(
                  padding: EdgeInsets.fromLTRB(
                    tokens.spacing.md,
                    0,
                    tokens.spacing.md,
                    tokens.spacing.sm,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        _expanded
                            ? Icons.keyboard_arrow_up
                            : Icons.keyboard_arrow_down,
                        size: 14,
                        color: colors.textSecondary,
                      ),
                      const SizedBox(width: 4),
                      Text(
                        _expanded
                            ? context.l10n.collapse
                            : context.l10n.expandMoreLines(
                                lines.length - threshold,
                              ),
                        style: tokens.typography.caption.copyWith(
                          color: colors.textSecondary,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}
