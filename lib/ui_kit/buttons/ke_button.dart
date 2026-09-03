import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../theme/tokens/ke_tokens.dart';

enum KeButtonRole { primary, secondary, destructive }

/// A tactile button with physical spring scale feedback (0.96) and haptic feedback.
class KeButton extends StatefulWidget {
  const KeButton({
    super.key,
    required this.onPressed,
    required this.label,
    this.icon,
    this.role = KeButtonRole.primary,
    this.isLoading = false,
    this.minWidth,
  });

  final VoidCallback? onPressed;
  final String label;
  final IconData? icon;
  final KeButtonRole role;
  final bool isLoading;
  final double? minWidth;

  @override
  State<KeButton> createState() => _KeButtonState();
}

class _KeButtonState extends State<KeButton>
    with SingleTickerProviderStateMixin {
  late final AnimationController _scaleController;
  late final Animation<double> _scaleAnimation;

  @override
  void initState() {
    super.initState();
    _scaleController = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 100),
      reverseDuration: const Duration(milliseconds: 180),
    );
    _scaleAnimation = Tween<double>(begin: 1.0, end: 0.96).animate(
      CurvedAnimation(
        parent: _scaleController,
        curve: Curves.easeOutCubic,
        reverseCurve: Curves.easeOutBack,
      ),
    );
  }

  @override
  void dispose() {
    _scaleController.dispose();
    super.dispose();
  }

  void _handleTapDown(TapDownDetails _) {
    if (widget.onPressed == null || widget.isLoading) return;
    HapticFeedback.lightImpact();
    _scaleController.forward();
  }

  void _handleTapUp(TapUpDetails _) {
    _scaleController.reverse();
  }

  void _handleTapCancel() {
    _scaleController.reverse();
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final enabled = widget.onPressed != null && !widget.isLoading;

    Color bg;
    Color fg;
    Border? border;

    switch (widget.role) {
      case KeButtonRole.primary:
        bg = enabled ? colors.accent : colors.accent.withValues(alpha: 0.4);
        fg = colors.onAccent;
        break;
      case KeButtonRole.secondary:
        bg = enabled
            ? (colors.isDark
                  ? const Color(0x1FFFFFFF)
                  : const Color(0x0A000000))
            : Colors.transparent;
        fg = enabled ? colors.textPrimary : colors.textTertiary;
        border = Border.all(color: colors.separator, width: 0.5);
        break;
      case KeButtonRole.destructive:
        bg = enabled
            ? colors.danger.withValues(alpha: colors.isDark ? 0.25 : 0.12)
            : colors.danger.withValues(alpha: 0.05);
        fg = enabled ? colors.danger : colors.danger.withValues(alpha: 0.4);
        break;
    }

    return ScaleTransition(
      scale: _scaleAnimation,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapDown: _handleTapDown,
        onTapUp: _handleTapUp,
        onTapCancel: _handleTapCancel,
        onTap: enabled ? widget.onPressed : null,
        child: ConstrainedBox(
          constraints: BoxConstraints(
            minWidth: widget.minWidth ?? tokens.sizes.tapTarget,
            minHeight: tokens.sizes.tapTarget,
          ),
          child: AnimatedContainer(
            duration: tokens.motion.durationFast,
            padding: EdgeInsets.symmetric(
              horizontal: tokens.spacing.lg,
              vertical: tokens.spacing.sm,
            ),
            decoration: BoxDecoration(
              color: bg,
              borderRadius: BorderRadius.circular(tokens.radii.control),
              border: border,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                if (widget.isLoading) ...[
                  SizedBox(
                    width: 16,
                    height: 16,
                    child: CircularProgressIndicator(
                      strokeWidth: 2,
                      valueColor: AlwaysStoppedAnimation<Color>(fg),
                    ),
                  ),
                  SizedBox(width: tokens.spacing.sm),
                ] else if (widget.icon != null) ...[
                  Icon(widget.icon, size: 18, color: fg),
                  SizedBox(width: tokens.spacing.sm),
                ],
                Text(
                  widget.label,
                  style: tokens.typography.bodyMedium.copyWith(color: fg),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
