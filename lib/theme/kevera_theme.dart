import 'package:flutter/material.dart';

import 'tokens/ke_colors.dart';
import 'tokens/ke_tokens.dart';

export 'glass/ke_glass_surface.dart';

export 'glass/ke_liquid_glass_filter.dart';
export 'tokens/ke_colors.dart';
export 'tokens/ke_motion.dart';
export 'tokens/ke_radii.dart';
export 'tokens/ke_spacing.dart';
export 'tokens/ke_tokens.dart';
export 'tokens/ke_typography.dart';

class KeveraTheme {
  const KeveraTheme._();

  static ThemeData light({Color seedColor = const Color(0xFF0F6CBD)}) {
    final colorScheme = ColorScheme.fromSeed(
      seedColor: seedColor,
      brightness: Brightness.light,
    );
    final tokens = KeTokens(
      colors: KeColorTokens.fromColorScheme(colorScheme, isDark: false),
    );

    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.light,
      colorScheme: colorScheme,
      scaffoldBackgroundColor: tokens.colors.page,
      extensions: [tokens],
    );
  }

  static ThemeData dark({Color seedColor = const Color(0xFF479EF5)}) {
    final colorScheme = ColorScheme.fromSeed(
      seedColor: seedColor,
      brightness: Brightness.dark,
    );
    final tokens = KeTokens(
      colors: KeColorTokens.fromColorScheme(colorScheme, isDark: true),
    );

    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.dark,
      colorScheme: colorScheme,
      scaffoldBackgroundColor: tokens.colors.page,
      extensions: [tokens],
    );
  }
}
