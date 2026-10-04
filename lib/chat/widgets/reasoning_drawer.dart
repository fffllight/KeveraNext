import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/display_activity.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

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
    // Default to collapsed so streaming reasoning does not push the viewport around
    _expanded = false;
  }

  @override
  void didUpdateWidget(covariant ReasoningDrawer oldWidget) {
    super.didUpdateWidget(oldWidget);
    // Keep user's chosen expansion state across widget rebuilds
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
        color: isDark ? const Color(0x10FFFFFF) : const Color(0x06000000),
        borderRadius: BorderRadius.circular(tokens.radii.control),
        border: Border.all(
          color: colors.separator.withValues(alpha: 0.15),
          width: 0.5,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          KePressable(
            onPressed: () => setState(() => _expanded = !_expanded),
            child: ConstrainedBox(
              constraints: BoxConstraints(
                minHeight: context.keTokens.sizes.tapTarget,
              ),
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
                      color: widget.isLive
                          ? colors.accent
                          : colors.textSecondary,
                    ),
                    SizedBox(width: tokens.spacing.sm),
                    Expanded(
                      child: Text(
                        widget.isLive
                            ? context.l10n.thinkingEllipsis
                            : context.l10n.thoughtProcess,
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
                        child: KeActivityIndicator(color: colors.accent),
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
                    ).withDisplayTransition(
                      value: _expanded,
                      duration: tokens.motion.durationFast,
                    ),
                  ],
                ),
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
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 280),
                child: SingleChildScrollView(
                  child: display.markdownReasoning
                      ? KeMarkdown(data: widget.text, selectable: true)
                      : SelectableText(
                          selectionControls:
                              cupertinoTextSelectionHandleControls,
                          contextMenuBuilder: KeSelectionToolbar.editable,
                          magnifierConfiguration:
                              KeSelectionToolbar.magnifierConfiguration,

                          widget.text,
                          style: tokens.typography.subheadline.copyWith(
                            color: colors.textSecondary,
                            fontStyle: FontStyle.italic,
                            height: 1.45,
                          ),
                        ),
                ),
              ),
            ),
            secondChild: const SizedBox.shrink(),
          ).withDisplayTransition(
            value: _expanded,
            duration: tokens.motion.durationFast,
          ),
        ],
      ),
    );
  }
}
