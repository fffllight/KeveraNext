import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:kevera_next/platform/display_activity.dart';

import '../../theme/tokens/ke_tokens.dart';

/// Shared spring feedback with keyboard activation and button semantics.
class KePressable extends StatefulWidget {
  const KePressable({
    super.key,
    required this.onPressed,
    required this.child,
    this.pressedScale = 0.96,
    this.onLongPress,
    this.borderRadius,
  });

  final VoidCallback? onPressed;
  final VoidCallback? onLongPress;
  final Widget child;
  final double pressedScale;
  final BorderRadius? borderRadius;

  @override
  State<KePressable> createState() => _KePressableState();
}

class _KePressableState extends State<KePressable>
    with SingleTickerProviderStateMixin {
  late final _controller = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 100),
    reverseDuration: const Duration(milliseconds: 180),
  );
  @override
  void initState() {
    super.initState();
    _controller.addStatusListener((_) {
      DisplayActivity.instance.setActive(this, _controller.isAnimating);
    });
  }

  late final _curve = CurvedAnimation(
    parent: _controller,
    curve: Curves.easeOutCubic,
    reverseCurve: Curves.easeOutBack,
  );
  bool _focused = false;

  @override
  void didUpdateWidget(KePressable oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.onPressed == null && widget.onLongPress == null) {
      _controller.reverse();
    }
  }

  @override
  void dispose() {
    DisplayActivity.instance.setActive(this, false);
    _curve.dispose();
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final enabled = widget.onPressed != null || widget.onLongPress != null;
    final tokens = context.keTokens;
    return Semantics(
      button: true,
      enabled: enabled,
      child: FocusableActionDetector(
        enabled: enabled,
        mouseCursor: enabled ? SystemMouseCursors.click : MouseCursor.defer,
        onShowFocusHighlight: (value) => setState(() => _focused = value),
        shortcuts: const {
          SingleActivator(LogicalKeyboardKey.enter): ActivateIntent(),
          SingleActivator(LogicalKeyboardKey.space): ActivateIntent(),
        },
        actions: {
          ActivateIntent: CallbackAction<ActivateIntent>(
            onInvoke: (_) {
              if (widget.onPressed != null) {
                HapticFeedback.lightImpact();
                widget.onPressed!();
              }
              return null;
            },
          ),
        },
        child: ScaleTransition(
          scale: Tween(begin: 1.0, end: widget.pressedScale).animate(_curve),
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: widget.onPressed,
            onLongPress: widget.onLongPress == null
                ? null
                : () {
                    _controller.reverse();
                    widget.onLongPress!();
                  },
            onTapDown: !enabled
                ? null
                : (_) {
                    HapticFeedback.lightImpact();
                    _controller.forward();
                  },
            onTapUp: enabled ? (_) => _controller.reverse() : null,
            onTapCancel: enabled ? _controller.reverse : null,
            child: DecoratedBox(
              position: DecorationPosition.foreground,
              decoration: BoxDecoration(
                borderRadius:
                    widget.borderRadius ??
                    BorderRadius.circular(tokens.radii.control),
                border: _focused && enabled
                    ? Border.all(color: tokens.colors.accent, width: 2)
                    : null,
              ),
              child: widget.child,
            ),
          ),
        ),
      ),
    );
  }
}
