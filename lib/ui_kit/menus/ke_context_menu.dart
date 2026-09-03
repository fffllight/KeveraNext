import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../theme/glass/ke_glass_surface.dart';
import '../../theme/tokens/ke_tokens.dart';

class KeContextMenuAction {
  const KeContextMenuAction({
    required this.label,
    this.icon,
    required this.onPressed,
    this.isDestructive = false,
  });

  final String label;
  final IconData? icon;
  final VoidCallback onPressed;
  final bool isDestructive;
}

/// A compact, localized context menu anchored right next to the target element,
/// avoiding screen-filling bottom sheets.
class KeContextMenuAnchor extends StatefulWidget {
  const KeContextMenuAnchor({
    super.key,
    required this.actions,
    required this.child,
    this.enabled = true,
  });

  final List<KeContextMenuAction> actions;
  final Widget child;
  final bool enabled;

  @override
  State<KeContextMenuAnchor> createState() => _KeContextMenuAnchorState();
}

class _KeContextMenuAnchorState extends State<KeContextMenuAnchor> {
  final MenuController _controller = MenuController();

  void _open() {
    if (!widget.enabled || widget.actions.isEmpty) return;
    HapticFeedback.mediumImpact();
    _controller.open();
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return MenuAnchor(
      controller: _controller,
      style: MenuStyle(
        backgroundColor: const WidgetStatePropertyAll(Colors.transparent),
        elevation: const WidgetStatePropertyAll(0),
        padding: const WidgetStatePropertyAll(EdgeInsets.zero),
        shape: WidgetStatePropertyAll(
          RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(tokens.radii.group),
          ),
        ),
      ),
      builder: (context, controller, child) {
        return GestureDetector(
          behavior: HitTestBehavior.opaque,
          onLongPress: _open,
          child: widget.child,
        );
      },
      menuChildren: [
        KeGlassSurface(
          role: KeGlassRole.contextMenu,
          child: IntrinsicWidth(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (int i = 0; i < widget.actions.length; i++) ...[
                  _buildAction(context, widget.actions[i]),
                  if (i < widget.actions.length - 1)
                    Divider(
                      height: 0.5,
                      thickness: 0.5,
                      color: colors.separator,
                    ),
                ],
              ],
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildAction(BuildContext context, KeContextMenuAction action) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final fg = action.isDestructive ? colors.danger : colors.textPrimary;

    return InkWell(
      onTap: () {
        _controller.close();
        action.onPressed();
      },
      child: Padding(
        padding: EdgeInsets.symmetric(
          horizontal: tokens.spacing.lg,
          vertical: tokens.spacing.md,
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (action.icon != null) ...[
              Icon(action.icon, size: 18, color: fg),
              SizedBox(width: tokens.spacing.md),
            ],
            Text(
              action.label,
              style: tokens.typography.bodyMedium.copyWith(color: fg),
            ),
            const SizedBox(width: 24),
          ],
        ),
      ),
    );
  }
}
