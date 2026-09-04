import 'package:flutter/material.dart';

import '../../theme/tokens/ke_tokens.dart';

enum KeListRowRole { standard, destructive }

/// Standard 52px list row adhering to Token contract.
class KeListRow extends StatelessWidget {
  const KeListRow({
    super.key,
    this.title,
    this.titleWidget,
    this.subtitle,
    this.subtitleWidget,
    this.leading,
    this.trailing,
    this.onTap,
    this.role = KeListRowRole.standard,
    this.enabled = true,
    this.titleMaxLines,
    this.subtitleMaxLines,
  }) : assert(title != null || titleWidget != null);

  final String? title;
  final Widget? titleWidget;
  final String? subtitle;
  final Widget? subtitleWidget;
  final Widget? leading;
  final Widget? trailing;
  final VoidCallback? onTap;
  final KeListRowRole role;
  final bool enabled;
  final int? titleMaxLines;
  final int? subtitleMaxLines;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    final isDestructive = role == KeListRowRole.destructive;
    final titleColor = !enabled
        ? colors.textTertiary
        : isDestructive
        ? colors.danger
        : colors.textPrimary;

    Widget? resolvedTrailing = trailing;
    if (resolvedTrailing == null && onTap != null) {
      resolvedTrailing = Icon(
        Icons.chevron_right,
        size: 20,
        color: colors.textTertiary,
      );
    }

    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: enabled ? onTap : null,
        child: ConstrainedBox(
          constraints: BoxConstraints(minHeight: tokens.sizes.rowHeight),
          child: Padding(
            padding: EdgeInsets.symmetric(
              horizontal: tokens.spacing.lg,
              vertical: tokens.spacing.sm,
            ),
            child: Row(
              children: [
                if (leading != null) ...[
                  leading!,
                  SizedBox(width: tokens.spacing.md),
                ],
                Expanded(
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      titleWidget ??
                          Text(
                            title!,
                            maxLines: titleMaxLines,
                            overflow: titleMaxLines == null
                                ? null
                                : TextOverflow.ellipsis,
                            style: tokens.typography.bodyMedium.copyWith(
                              color: titleColor,
                            ),
                          ),
                      if (subtitleWidget != null ||
                          (subtitle != null && subtitle!.isNotEmpty)) ...[
                        const SizedBox(height: 2),
                        subtitleWidget ??
                            Text(
                              subtitle!,
                              maxLines: subtitleMaxLines,
                              overflow: subtitleMaxLines == null
                                  ? null
                                  : TextOverflow.ellipsis,
                              style: tokens.typography.subheadline.copyWith(
                                color: colors.textSecondary,
                              ),
                            ),
                      ],
                    ],
                  ),
                ),
                if (resolvedTrailing != null) ...[
                  SizedBox(width: tokens.spacing.sm),
                  resolvedTrailing,
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
