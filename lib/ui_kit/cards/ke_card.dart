import 'package:flutter/material.dart';

import '../../theme/tokens/ke_tokens.dart';

/// Clean card container following the Elevated surface layer.
class KeCard extends StatelessWidget {
  const KeCard({
    super.key,
    required this.child,
    this.padding,
    this.margin,
    this.borderRadius,
    this.backgroundColor,
    this.border,
    this.onTap,
  });

  final Widget child;
  final EdgeInsetsGeometry? padding;
  final EdgeInsetsGeometry? margin;
  final BorderRadius? borderRadius;
  final Color? backgroundColor;
  final BoxBorder? border;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final isDark = tokens.colors.isDark;
    final radius = borderRadius ?? BorderRadius.circular(tokens.radii.card);

    Widget content = Container(
      padding: padding ?? EdgeInsets.all(tokens.spacing.md),
      decoration: BoxDecoration(
        color: backgroundColor ?? tokens.colors.surface,
        borderRadius: radius,
        border:
            border ?? Border.all(color: tokens.colors.separator, width: 0.5),
        boxShadow: [
          BoxShadow(
            color: isDark ? const Color(0x33000000) : const Color(0x0A000000),
            blurRadius: 10,
            offset: const Offset(0, 2),
          ),
        ],
      ),
      child: child,
    );

    if (onTap != null) {
      content = Material(
        color: Colors.transparent,
        borderRadius: radius,
        child: InkWell(borderRadius: radius, onTap: onTap, child: content),
      );
    }

    if (margin != null) {
      content = Padding(padding: margin!, child: content);
    }

    return content;
  }
}
