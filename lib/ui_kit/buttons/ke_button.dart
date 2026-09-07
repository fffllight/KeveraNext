import 'package:flutter/material.dart' show Colors, Icon, IconData;
import 'package:flutter/widgets.dart';

import '../../theme/tokens/ke_tokens.dart';
import '../feedback/ke_activity_indicator.dart';
import 'ke_pressable.dart';

enum KeButtonRole { primary, secondary, destructive, plain }

/// Token-sized action with a spring press and an explicit disabled state.
class KeButton extends StatelessWidget {
  const KeButton({
    super.key,
    required this.onPressed,
    required String this.label,
    this.icon,
    this.role = KeButtonRole.primary,
    this.isLoading = false,
    this.minWidth,
    this.minHeight,
    this.foregroundColor,
  }) : child = null,
       backgroundColor = null,
       padding = null;

  const KeButton.content({
    super.key,
    required this.onPressed,
    required Widget this.child,
    this.role = KeButtonRole.plain,
    this.foregroundColor,
    this.backgroundColor,
    this.padding,
    this.minWidth,
    this.minHeight,
  }) : label = null,
       icon = null,
       isLoading = false;

  final VoidCallback? onPressed;
  final String? label;
  final IconData? icon;
  final Widget? child;
  final KeButtonRole role;
  final bool isLoading;
  final double? minWidth, minHeight;
  final Color? foregroundColor, backgroundColor;
  final EdgeInsetsGeometry? padding;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final enabled = onPressed != null && !isLoading;
    final bg =
        backgroundColor ??
        switch (role) {
          KeButtonRole.primary => colors.accent,
          KeButtonRole.secondary =>
            colors.isDark ? const Color(0x1FFFFFFF) : const Color(0x0A000000),
          KeButtonRole.destructive => colors.danger.withValues(
            alpha: colors.isDark ? 0.25 : 0.12,
          ),
          KeButtonRole.plain => Colors.transparent,
        };
    final fg =
        foregroundColor ??
        switch (role) {
          KeButtonRole.primary => colors.onAccent,
          KeButtonRole.secondary => colors.textPrimary,
          KeButtonRole.destructive => colors.danger,
          KeButtonRole.plain => colors.accent,
        };
    return KePressable(
      onPressed: enabled ? onPressed : null,
      child: Opacity(
        opacity: enabled ? 1 : 0.4,
        child: ConstrainedBox(
          constraints: BoxConstraints(
            minWidth: minWidth ?? tokens.sizes.tapTarget,
            minHeight: minHeight ?? tokens.sizes.tapTarget,
          ),
          child: DecoratedBox(
            decoration: BoxDecoration(
              color: bg,
              borderRadius: BorderRadius.circular(tokens.radii.control),
              border: role == KeButtonRole.secondary
                  ? Border.all(color: colors.separator, width: 0.5)
                  : null,
            ),
            child: Padding(
              padding:
                  padding ??
                  EdgeInsets.symmetric(
                    horizontal: tokens.spacing.lg,
                    vertical: tokens.spacing.sm,
                  ),
              child: IconTheme(
                data: IconThemeData(color: fg, size: 18),
                child: DefaultTextStyle.merge(
                  style: tokens.typography.bodyMedium.copyWith(color: fg),
                  child:
                      child ??
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          if (isLoading) ...[
                            SizedBox.square(
                              dimension: 16,
                              child: KeActivityIndicator(color: fg),
                            ),
                            SizedBox(width: tokens.spacing.sm),
                          ] else if (icon != null) ...[
                            Icon(icon),
                            SizedBox(width: tokens.spacing.sm),
                          ],
                          Flexible(child: Text(label!)),
                        ],
                      ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
