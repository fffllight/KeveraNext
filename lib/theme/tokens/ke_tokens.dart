import 'package:flutter/material.dart';

import 'ke_colors.dart';
import 'ke_motion.dart';
import 'ke_radii.dart';
import 'ke_spacing.dart';
import 'ke_typography.dart';

@immutable
class KeSizeTokens {
  const KeSizeTokens({
    this.tapTarget = 44.0,
    this.rowHeight = 52.0,
    this.tabHeight = 64.0,
    this.navHeight = 52.0,
    this.sheetHandleWidth = 36.0,
    this.sheetHandleHeight = 4.0,
  });

  final double tapTarget;
  final double rowHeight;
  final double tabHeight;
  final double navHeight;
  final double sheetHandleWidth;
  final double sheetHandleHeight;

  KeSizeTokens copyWith({
    double? tapTarget,
    double? rowHeight,
    double? tabHeight,
    double? navHeight,
    double? sheetHandleWidth,
    double? sheetHandleHeight,
  }) {
    return KeSizeTokens(
      tapTarget: tapTarget ?? this.tapTarget,
      rowHeight: rowHeight ?? this.rowHeight,
      tabHeight: tabHeight ?? this.tabHeight,
      navHeight: navHeight ?? this.navHeight,
      sheetHandleWidth: sheetHandleWidth ?? this.sheetHandleWidth,
      sheetHandleHeight: sheetHandleHeight ?? this.sheetHandleHeight,
    );
  }
}

/// Unified token bundle for Kevera Next.
@immutable
class KeTokens extends ThemeExtension<KeTokens> {
  const KeTokens({
    required this.colors,
    this.spacing = const KeSpacingTokens(),
    this.radii = const KeRadiusTokens(),
    this.typography = const KeTypographyTokens(),
    this.motion = const KeMotionTokens(),
    this.sizes = const KeSizeTokens(),
  });

  final KeColorTokens colors;
  final KeSpacingTokens spacing;
  final KeRadiusTokens radii;
  final KeTypographyTokens typography;
  final KeMotionTokens motion;
  final KeSizeTokens sizes;

  factory KeTokens.light() {
    return KeTokens(colors: KeColorTokens.light());
  }

  factory KeTokens.dark() {
    return KeTokens(colors: KeColorTokens.dark());
  }

  factory KeTokens.fromTheme(ThemeData theme) {
    return KeTokens(
      colors: KeColorTokens.fromColorScheme(
        theme.colorScheme,
        isDark: theme.brightness == Brightness.dark,
      ),
    );
  }

  static KeTokens of(BuildContext context) {
    final tokens = Theme.of(context).extension<KeTokens>();
    if (tokens != null) {
      return tokens;
    }
    final brightness = Theme.of(context).brightness;
    return brightness == Brightness.dark ? KeTokens.dark() : KeTokens.light();
  }

  @override
  KeTokens copyWith({
    KeColorTokens? colors,
    KeSpacingTokens? spacing,
    KeRadiusTokens? radii,
    KeTypographyTokens? typography,
    KeMotionTokens? motion,
    KeSizeTokens? sizes,
  }) {
    return KeTokens(
      colors: colors ?? this.colors,
      spacing: spacing ?? this.spacing,
      radii: radii ?? this.radii,
      typography: typography ?? this.typography,
      motion: motion ?? this.motion,
      sizes: sizes ?? this.sizes,
    );
  }

  @override
  KeTokens lerp(ThemeExtension<KeTokens>? other, double t) {
    if (other is! KeTokens) return this;
    return KeTokens(
      colors: colors.lerp(other.colors, t),
      spacing: spacing.lerp(other.spacing, t),
      radii: radii.lerp(other.radii, t),
      typography: typography.lerp(other.typography, t),
      motion: motion,
      sizes: sizes,
    );
  }
}

extension KeTokensExtension on BuildContext {
  KeTokens get keTokens => KeTokens.of(this);
}
