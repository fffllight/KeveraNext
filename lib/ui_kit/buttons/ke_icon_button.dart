import 'package:flutter/material.dart' show Tooltip;
import 'package:flutter/widgets.dart';

import '../../theme/tokens/ke_tokens.dart';
import 'ke_pressable.dart';

/// Tactile icon action with a >=44px touch target and keyboard support.
class KeIconButton extends StatelessWidget {
  const KeIconButton({
    super.key,
    required IconData this.icon,
    required this.onPressed,
    this.tooltip,
    this.size = 20,
    this.color,
    this.backgroundColor,
    this.isCircle = true,
    this.extent = 44,
  }) : child = null;

  const KeIconButton.content({
    super.key,
    required Widget this.child,
    required this.onPressed,
    this.tooltip,
    this.size = 20,
    this.color,
    this.backgroundColor,
    this.isCircle = true,
    this.extent = 44,
  }) : icon = null;

  final IconData? icon;
  final Widget? child;
  final VoidCallback? onPressed;
  final String? tooltip;
  final double size, extent;
  final Color? color, backgroundColor;
  final bool isCircle;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final fg = color ?? tokens.colors.textPrimary;
    Widget content = KePressable(
      onPressed: onPressed,
      pressedScale: 0.94,
      child: Opacity(
        opacity: onPressed == null ? 0.4 : 1,
        child: SizedBox.square(
          dimension: extent.clamp(tokens.sizes.tapTarget, double.infinity),
          child: Center(
            child: Container(
              width: extent - 8,
              height: extent - 8,
              decoration: backgroundColor == null
                  ? null
                  : BoxDecoration(
                      color: backgroundColor,
                      shape: isCircle ? BoxShape.circle : BoxShape.rectangle,
                      borderRadius: isCircle
                          ? null
                          : BorderRadius.circular(tokens.radii.sm),
                    ),
              child: Center(
                child: IconTheme(
                  data: IconThemeData(size: size, color: fg),
                  child: child ?? Icon(icon),
                ),
              ),
            ),
          ),
        ),
      ),
    );
    if (tooltip != null && tooltip!.isNotEmpty) {
      content = Tooltip(message: tooltip!, child: content);
    }
    return content;
  }
}
