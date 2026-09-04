import 'package:flutter/material.dart';

import '../tokens/ke_tokens.dart';
import 'ke_liquid_glass_filter.dart';

/// The 8 whitelisted semantic roles for Liquid Glass material.
enum KeGlassRole {
  navigation,
  tabBar,
  composer,
  sheet,
  popover,
  contextMenu,
  shortInteractionControls,
  overlayClear,
}

/// Semantic Liquid Glass surface component.
class KeGlassSurface extends StatelessWidget {
  const KeGlassSurface({
    super.key,
    required this.role,
    required this.child,
    this.border,
    this.borderRadius,
    this.forceFallback = false,
  });

  final KeGlassRole role;
  final Widget child;
  final BoxBorder? border;
  final BorderRadius? borderRadius;
  final bool forceFallback;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final isDark = tokens.colors.isDark;
    var spec = _resolveSpec(role, tokens, isDark);
    if (borderRadius != null) {
      spec = spec.copyWith(borderRadius: borderRadius);
    }

    final isTabBar = role == KeGlassRole.tabBar;
    return DecoratedBox(
      decoration: BoxDecoration(
        borderRadius: spec.resolvedBorderRadius,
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
      child: KeveraLiquidGlassFilter(
        spec: spec,
        forceFallback: forceFallback,
        child: child,
      ),
    );
  }

  static KeveraLiquidGlassSpec _resolveSpec(
    KeGlassRole role,
    KeTokens tokens,
    bool isDark,
  ) {
    final radii = tokens.radii;
    final colors = tokens.colors;

    final defaultHighlightAlpha = isDark ? 0.32 : 0.48;

    switch (role) {
      case KeGlassRole.navigation:
        return KeveraLiquidGlassSpec(
          blurSigma: 16,
          radius: radii.navigation,
          refractionHeight: 12,
          refractionAmount: 8,
          tint: colors.glassFill,
          highlightAlpha: defaultHighlightAlpha * 0.9,
          saturation: 1.12,
        );
      case KeGlassRole.tabBar:
        return KeveraLiquidGlassSpec(
          blurSigma: 18,
          radius: 27,
          refractionHeight: 6,
          refractionAmount: 3,
          tint: colors.glassFill.withValues(alpha: isDark ? 0.44 : 0.36),
          highlightAlpha: defaultHighlightAlpha * 0.40,
          saturation: 1.06,
        );
      case KeGlassRole.composer:
        return KeveraLiquidGlassSpec(
          blurSigma: 14,
          radius: radii.sheet,
          refractionHeight: 14,
          refractionAmount: 10,
          tint: colors.glassFill,
          highlightAlpha: defaultHighlightAlpha,
          saturation: 1.14,
        );
      case KeGlassRole.sheet:
        return KeveraLiquidGlassSpec(
          blurSigma: 20,
          borderRadius: BorderRadius.vertical(
            top: Radius.circular(radii.sheet),
          ),
          refractionHeight: 12,
          refractionAmount: 6,
          tint: colors.surfaceTransient,
          highlightAlpha: defaultHighlightAlpha * 0.8,
        );
      case KeGlassRole.popover:
      case KeGlassRole.contextMenu:
        return KeveraLiquidGlassSpec(
          blurSigma: 14,
          radius: radii.group,
          refractionHeight: 12,
          refractionAmount: 8,
          tint: colors.surfaceTransient,
          highlightAlpha: defaultHighlightAlpha,
        );
      case KeGlassRole.shortInteractionControls:
        return KeveraLiquidGlassSpec(
          blurSigma: 10,
          radius: radii.control,
          refractionHeight: 10,
          refractionAmount: 8,
          tint: colors.glassFill,
          highlightAlpha: defaultHighlightAlpha * 1.1,
        );
      case KeGlassRole.overlayClear:
        return KeveraLiquidGlassSpec(
          blurSigma: 8,
          radius: radii.control,
          refractionHeight: 8,
          refractionAmount: 6,
          tint: colors.glassFill.withValues(alpha: 0.5),
          highlightAlpha: defaultHighlightAlpha * 0.7,
        );
    }
  }
}
