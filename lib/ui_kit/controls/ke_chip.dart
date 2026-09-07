import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart'
    show Icons, MaterialLocalizations, Tooltip;

import '../../theme/tokens/ke_tokens.dart';

/// Compact labels and selectable pills share the same content surface.
class KeChip extends StatelessWidget {
  const KeChip({
    super.key,
    required this.label,
    this.selected,
    this.onSelected,
    this.onPressed,
    this.onDeleted,
  });
  final Widget label;
  final bool? selected;
  final ValueChanged<bool>? onSelected;
  final VoidCallback? onPressed, onDeleted;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final action =
        onPressed ??
        (onSelected == null ? null : () => onSelected!(!(selected ?? false)));
    final content = DefaultTextStyle.merge(
      style: tokens.typography.subheadline.copyWith(
        color: tokens.colors.textPrimary,
      ),
      child: Padding(
        padding: EdgeInsets.symmetric(
          horizontal: tokens.spacing.md,
          vertical: tokens.spacing.sm,
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (selected == true) ...[
              Icon(Icons.check, size: 16, color: tokens.colors.accent),
              SizedBox(width: tokens.spacing.xs),
            ],
            Flexible(child: label),
            if (onDeleted != null)
              Tooltip(
                message: MaterialLocalizations.of(context).deleteButtonTooltip,
                child: CupertinoButton(
                  padding: EdgeInsets.zero,
                  minimumSize: Size.square(tokens.sizes.tapTarget),
                  onPressed: onDeleted,
                  child: Icon(
                    Icons.close,
                    size: 16,
                    color: tokens.colors.textSecondary,
                  ),
                ),
              ),
          ],
        ),
      ),
    );
    return Semantics(
      selected: selected,
      enabled: selected == null ? null : action != null,
      child: Opacity(
        opacity: selected != null && action == null ? 0.4 : 1,
        child: DecoratedBox(
          decoration: BoxDecoration(
            color: selected == true
                ? tokens.colors.accent.withValues(alpha: 0.14)
                : tokens.colors.surfaceElevated,
            borderRadius: BorderRadius.circular(tokens.radii.full),
          ),
          child: action == null
              ? content
              : CupertinoButton(
                  padding: EdgeInsets.zero,
                  minimumSize: Size(0, tokens.sizes.tapTarget),
                  onPressed: action,
                  child: content,
                ),
        ),
      ),
    );
  }
}
