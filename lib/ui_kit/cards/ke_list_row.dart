import '../buttons/ke_pressable.dart';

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
    this.onLongPress,
    this.selected,
    this.padding,
    this.showChevron = true,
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
  final VoidCallback? onTap, onLongPress;
  final bool? selected;
  final bool showChevron;
  final EdgeInsetsGeometry? padding;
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
        : selected == true
        ? colors.accent
        : isDestructive
        ? colors.danger
        : colors.textPrimary;

    Widget? resolvedTrailing = trailing;
    if (showChevron && resolvedTrailing == null && onTap != null) {
      resolvedTrailing = Icon(
        Icons.chevron_right,
        size: 20,
        color: colors.textTertiary,
      );
    }

    final content = ConstrainedBox(
      constraints: BoxConstraints(minHeight: tokens.sizes.rowHeight),
      child: Padding(
        padding:
            padding ??
            EdgeInsets.symmetric(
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
                  if (titleWidget != null)
                    DefaultTextStyle.merge(
                      style: tokens.typography.bodyMedium.copyWith(
                        color: titleColor,
                      ),
                      child: titleWidget!,
                    )
                  else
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
                    if (subtitleWidget != null)
                      DefaultTextStyle.merge(
                        style: tokens.typography.subheadline.copyWith(
                          color: colors.textSecondary,
                        ),
                        child: subtitleWidget!,
                      )
                    else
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
    );
    final interactiveContent = onTap == null && onLongPress == null
        ? content
        : KePressable(
            onLongPress: enabled ? onLongPress : null,
            onPressed: enabled ? onTap : null,
            child: content,
          );
    return Semantics(selected: selected, child: interactiveContent);
  }
}
