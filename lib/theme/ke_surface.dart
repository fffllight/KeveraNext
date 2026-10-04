import 'package:flutter/material.dart';

import 'tokens/ke_tokens.dart';

/// Semantic roles for floating surfaces; each resolves its own shape.
enum KeSurfaceRole {
  navigation,
  tabBar,
  composer,
  sheet,
  popover,
  contextMenu,
  shortInteractionControls,
  overlayClear,
}

/// Opaque floating surface. Deliberately not a backdrop blur: per-surface
/// `BackdropFilter` readback cost too much GPU time while content scrolls
/// underneath.
class KeSurface extends StatelessWidget {
  const KeSurface({
    super.key,
    required this.role,
    required this.child,
    this.border,
    this.borderRadius,
  });

  final KeSurfaceRole role;
  final Widget child;
  final BoxBorder? border;
  final BorderRadius? borderRadius;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final isDark = tokens.colors.isDark;
    final radius = borderRadius ?? _resolveRadius(role, tokens);
    final isTabBar = role == KeSurfaceRole.tabBar;
    return DecoratedBox(
      decoration: BoxDecoration(
        color: tokens.colors.floating,
        borderRadius: radius,
        border:
            border ??
            Border.all(
              color: isTabBar
                  ? (isDark ? const Color(0x12FFFFFF) : const Color(0x0A000000))
                  : tokens.colors.separator,
              width: 0.5,
            ),
        boxShadow: [
          BoxShadow(
            color: isTabBar
                ? (isDark ? const Color(0x1E000000) : const Color(0x06000000))
                : (isDark ? const Color(0x33000000) : const Color(0x0F000000)),
            blurRadius: isTabBar ? 14 : 16,
            offset: isTabBar ? const Offset(0, 3) : const Offset(0, 4),
            spreadRadius: isTabBar ? -1 : 0,
          ),
        ],
      ),
      child: ClipRRect(borderRadius: radius, child: child),
    );
  }

  static BorderRadius _resolveRadius(KeSurfaceRole role, KeTokens tokens) {
    final radii = tokens.radii;
    return switch (role) {
      KeSurfaceRole.navigation => BorderRadius.circular(radii.navigation),
      KeSurfaceRole.tabBar => BorderRadius.circular(27),
      KeSurfaceRole.composer => BorderRadius.circular(radii.sheet),
      KeSurfaceRole.sheet => BorderRadius.vertical(
        top: Radius.circular(radii.sheet),
      ),
      KeSurfaceRole.popover ||
      KeSurfaceRole.contextMenu => BorderRadius.circular(radii.group),
      KeSurfaceRole.shortInteractionControls ||
      KeSurfaceRole.overlayClear => BorderRadius.circular(radii.control),
    };
  }
}
