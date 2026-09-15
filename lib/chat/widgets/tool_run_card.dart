import 'package:kevera_next/platform/display_activity.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';
import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';

import '../../theme/tokens/ke_tokens.dart';

/// Semantic, compact card for displaying tool calls & results.
class ToolRunCard extends StatefulWidget {
  const ToolRunCard({
    super.key,
    required this.name,
    this.parameters,
    this.result,
    this.isLive = false,
    this.isError = false,
    this.statusLabel,
  });

  final String name;
  final String? parameters;
  final String? result;
  final bool isLive;
  final bool isError;
  final String? statusLabel;

  @override
  State<ToolRunCard> createState() => _ToolRunCardState();
}

class _ToolRunCardState extends State<ToolRunCard> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isDark = colors.isDark;

    final statusColor = widget.isError
        ? colors.danger
        : (widget.isLive ? colors.accent : colors.success);

    return Container(
      margin: EdgeInsets.only(bottom: tokens.spacing.sm),
      decoration: BoxDecoration(
        color: isDark ? const Color(0x14FFFFFF) : const Color(0x0A000000),
        borderRadius: BorderRadius.circular(tokens.radii.control),
        border: Border.all(
          color: colors.separator.withValues(alpha: 0.3),
          width: 0.5,
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          KePressable(
            borderRadius: BorderRadius.circular(tokens.radii.control),
            onPressed: widget.parameters != null || widget.result != null
                ? () => setState(() => _expanded = !_expanded)
                : null,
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
                    Container(
                      width: 24,
                      height: 24,
                      decoration: BoxDecoration(
                        color: statusColor.withValues(alpha: 0.12),
                        shape: BoxShape.circle,
                      ),
                      child: Center(
                        child: widget.isLive
                            ? SizedBox(
                                width: 12,
                                height: 12,
                                child: KeActivityIndicator(color: statusColor),
                              )
                            : Icon(
                                widget.isError
                                    ? Icons.error_outline
                                    : Icons.terminal_outlined,
                                size: 14,
                                color: statusColor,
                              ),
                      ),
                    ),
                    SizedBox(width: tokens.spacing.sm),
                    Expanded(
                      child: Text(
                        widget.isLive
                            ? context.l10n.usingNamedTool(widget.name)
                            : widget.statusLabel != null
                            ? '${widget.statusLabel}: ${widget.name}'
                            : context.l10n.namedTool(widget.name),
                        style: tokens.typography.caption.copyWith(
                          color: colors.textPrimary,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                    if (widget.parameters != null || widget.result != null)
                      AnimatedRotation(
                        turns: _expanded ? 0.5 : 0.0,
                        duration: tokens.motion.durationFast,
                        curve: Curves.easeOutCubic,
                        child: Icon(
                          Icons.keyboard_arrow_down,
                          size: 16,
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
          if (_expanded) ...[
            Divider(
              height: 0.5,
              thickness: 0.5,
              color: colors.separator.withValues(alpha: 0.3),
            ),
            Padding(
              padding: EdgeInsets.all(tokens.spacing.md),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (widget.parameters != null) ...[
                    Text(
                      context.l10n.toolArguments,
                      style: tokens.typography.caption.copyWith(
                        color: colors.textSecondary,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                    SizedBox(height: tokens.spacing.xs),
                    SelectableText(
                      selectionControls: cupertinoTextSelectionHandleControls,
                      contextMenuBuilder: KeSelectionToolbar.editable,
                      magnifierConfiguration:
                          KeSelectionToolbar.magnifierConfiguration,

                      widget.parameters!,
                      style: tokens.typography.code.copyWith(
                        color: colors.textPrimary,
                      ),
                    ),
                    SizedBox(height: tokens.spacing.sm),
                  ],
                  if (widget.result != null) ...[
                    Text(
                      context.l10n.toolOutput,
                      style: tokens.typography.caption.copyWith(
                        color: colors.textSecondary,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                    SizedBox(height: tokens.spacing.xs),
                    SelectableText(
                      selectionControls: cupertinoTextSelectionHandleControls,
                      contextMenuBuilder: KeSelectionToolbar.editable,
                      magnifierConfiguration:
                          KeSelectionToolbar.magnifierConfiguration,

                      widget.result!,
                      style: tokens.typography.code.copyWith(
                        color: colors.textPrimary,
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }
}
