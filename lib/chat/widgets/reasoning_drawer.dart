import 'package:flutter/material.dart';

import '../../settings/display_settings_scope.dart';
import '../../theme/tokens/ke_tokens.dart';
import 'ke_markdown.dart';

/// An animated, collapsible Thinking/Reasoning card.
class ReasoningDrawer extends StatefulWidget {
  const ReasoningDrawer({super.key, required this.text, this.isLive = false});

  final String text;
  final bool isLive;

  @override
  State<ReasoningDrawer> createState() => _ReasoningDrawerState();
}

class _ReasoningDrawerState extends State<ReasoningDrawer>
    with SingleTickerProviderStateMixin {
  late bool _expanded;

  @override
  void initState() {
    super.initState();
    // Live reasoning starts expanded; completed reasoning defaults to collapsed.
    _expanded = widget.isLive;
  }

  @override
  void didUpdateWidget(covariant ReasoningDrawer oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!oldWidget.isLive && widget.isLive) {
      _expanded = true;
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isDark = colors.isDark;
    final display = DisplaySettingsScope.of(context);

    return Container(
      margin: EdgeInsets.only(bottom: tokens.spacing.sm),
      decoration: BoxDecoration(
        color: isDark ? const Color(0x1AFFFFFF) : const Color(0x0A000000),
        borderRadius: BorderRadius.circular(tokens.radii.control),
        border: Border.all(
          color: colors.separator.withValues(alpha: 0.25),
          width: 0.5,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          InkWell(
            onTap: () => setState(() => _expanded = !_expanded),
            child: Padding(
              padding: EdgeInsets.symmetric(
                horizontal: tokens.spacing.md,
                vertical: tokens.spacing.sm,
              ),
              child: Row(
                children: [
                  Icon(
                    Icons.psychology_outlined,
                    size: 16,
                    color: widget.isLive ? colors.accent : colors.textSecondary,
                  ),
                  SizedBox(width: tokens.spacing.sm),
                  Expanded(
                    child: Text(
                      widget.isLive ? 'Thinking…' : 'Thought process',
                      style: tokens.typography.caption.copyWith(
                        color: widget.isLive
                            ? colors.accent
                            : colors.textSecondary,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                  if (widget.isLive) ...[
                    SizedBox(
                      width: 10,
                      height: 10,
                      child: CircularProgressIndicator(
                        strokeWidth: 1.5,
                        valueColor: AlwaysStoppedAnimation<Color>(
                          colors.accent,
                        ),
                      ),
                    ),
                    SizedBox(width: tokens.spacing.sm),
                  ],
                  AnimatedRotation(
                    turns: _expanded ? 0.5 : 0.0,
                    duration: tokens.motion.durationFast,
                    curve: Curves.easeOutCubic,
                    child: Icon(
                      Icons.keyboard_arrow_down,
                      size: 18,
                      color: colors.textTertiary,
                    ),
                  ),
                ],
              ),
            ),
          ),
          AnimatedCrossFade(
            duration: tokens.motion.durationFast,
            sizeCurve: Curves.easeOutCubic,
            crossFadeState: _expanded
                ? CrossFadeState.showFirst
                : CrossFadeState.showSecond,
            firstChild: Padding(
              padding: EdgeInsets.fromLTRB(
                tokens.spacing.md,
                0,
                tokens.spacing.md,
                tokens.spacing.sm,
              ),
              child: display.markdownReasoning
                  ? KeMarkdown(data: widget.text, selectable: true)
                  : SelectableText(
                      widget.text,
                      style: tokens.typography.subheadline.copyWith(
                        color: colors.textSecondary,
                        fontStyle: FontStyle.italic,
                        height: 1.45,
                      ),
                    ),
            ),
            secondChild: const SizedBox.shrink(),
          ),
        ],
      ),
    );
  }
}
