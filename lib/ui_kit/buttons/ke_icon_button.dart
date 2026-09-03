import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../theme/tokens/ke_tokens.dart';

/// Tactile icon button with >= 44x44 touch target and spring scale feedback.
class KeIconButton extends StatefulWidget {
  const KeIconButton({
    super.key,
    required this.icon,
    required this.onPressed,
    this.tooltip,
    this.size = 20.0,
    this.color,
    this.backgroundColor,
    this.isCircle = true,
  });

  final IconData icon;
  final VoidCallback? onPressed;
  final String? tooltip;
  final double size;
  final Color? color;
  final Color? backgroundColor;
  final bool isCircle;

  @override
  State<KeIconButton> createState() => _KeIconButtonState();
}

class _KeIconButtonState extends State<KeIconButton>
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
    _scaleAnimation = Tween<double>(begin: 1.0, end: 0.94).animate(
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
    if (widget.onPressed == null) return;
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
    final enabled = widget.onPressed != null;
    final fg =
        widget.color ??
        (enabled ? tokens.colors.textPrimary : tokens.colors.textTertiary);

    Widget content = ScaleTransition(
      scale: _scaleAnimation,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapDown: _handleTapDown,
        onTapUp: _handleTapUp,
        onTapCancel: _handleTapCancel,
        onTap: widget.onPressed,
        child: SizedBox(
          width: tokens.sizes.tapTarget,
          height: tokens.sizes.tapTarget,
          child: Center(
            child: Container(
              width: 36,
              height: 36,
              decoration: widget.backgroundColor != null
                  ? BoxDecoration(
                      color: widget.backgroundColor,
                      shape: widget.isCircle
                          ? BoxShape.circle
                          : BoxShape.rectangle,
                      borderRadius: widget.isCircle
                          ? null
                          : BorderRadius.circular(tokens.radii.sm),
                    )
                  : null,
              child: Center(
                child: Icon(widget.icon, size: widget.size, color: fg),
              ),
            ),
          ),
        ),
      ),
    );

    if (widget.tooltip != null && widget.tooltip!.isNotEmpty) {
      content = Tooltip(message: widget.tooltip!, child: content);
    }

    return content;
  }
}
