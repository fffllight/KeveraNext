import 'package:flutter/material.dart';

import 'tokens/ke_colors.dart';
import 'tokens/ke_tokens.dart';
import 'tokens/ke_typography.dart';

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

  /// Default text theme with the bundled Anthropic Sans family and the
  /// Noto Sans CJK SC fallback applied to every style, so widget text
  /// that does not go through [KeTypographyTokens] still carries both.
  static TextTheme _appliedTextTheme(ThemeData base) => base.textTheme.apply(
    fontFamily: kKeFontSans,
    fontFamilyFallback: kKeFontFallback,
  );

  static ThemeData light({Color? seedColor}) {
    final KeTokens tokens;
    final ColorScheme colorScheme;
    if (seedColor != null) {
      colorScheme = ColorScheme.fromSeed(
        seedColor: seedColor,
        brightness: Brightness.light,
      );
      tokens = KeTokens(
        colors: KeColorTokens.fromColorScheme(colorScheme, isDark: false),
      );
    } else {
      tokens = KeTokens.light();
      colorScheme = const ColorScheme(
        brightness: Brightness.light,
        primary: Color(0xFF6D4B57),
        onPrimary: Color(0xFFFFFFFF),
        primaryContainer: Color(0xFFEDE6E9),
        onPrimaryContainer: Color(0xFF2B151F),
        secondary: Color(0xFF5A7A63),
        onSecondary: Color(0xFFFFFFFF),
        secondaryContainer: Color(0xFFDDE8DF),
        onSecondaryContainer: Color(0xFF162B1D),
        tertiary: Color(0xFF5F6E86),
        onTertiary: Color(0xFFFFFFFF),
        tertiaryContainer: Color(0xFFDEE4EE),
        onTertiaryContainer: Color(0xFF1B283C),
        error: Color(0xFFA24D4D),
        onError: Color(0xFFFFFFFF),
        errorContainer: Color(0xFFF9DEDC),
        onErrorContainer: Color(0xFF410E0B),
        surface: Color(0xFFFBF8F3),
        onSurface: Color(0xFF1B1917),
        onSurfaceVariant: Color(0xFF5F5A54),
        outline: Color(0xFFABA49B),
        outlineVariant: Color(0xFFEAE6E0),
        surfaceContainerLowest: Color(0xFFF2F0EA),
        surfaceContainerLow: Color(0xFFFAF6F0),
        surfaceContainer: Color(0xFFF5F0E8),
        surfaceContainerHigh: Color(0xFFEAE6E0),
        surfaceContainerHighest: Color(0xFFE4DFD7),
      );
    }

    final baseTextTheme = _appliedTextTheme(
      ThemeData(
        useMaterial3: true,
        brightness: Brightness.light,
        colorScheme: colorScheme,
      ),
    );

    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.light,
      colorScheme: colorScheme,
      scaffoldBackgroundColor: tokens.colors.page,
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      textTheme: baseTextTheme,
      floatingActionButtonTheme: FloatingActionButtonThemeData(
        backgroundColor: tokens.colors.accent,
        foregroundColor: tokens.colors.onAccent,
      ),
      extensions: [tokens],
    );
  }

  static ThemeData dark({Color? seedColor}) {
    final KeTokens tokens;
    final ColorScheme colorScheme;
    if (seedColor != null) {
      colorScheme = ColorScheme.fromSeed(
        seedColor: seedColor,
        brightness: Brightness.dark,
      );
      tokens = KeTokens(
        colors: KeColorTokens.fromColorScheme(colorScheme, isDark: true),
      );
    } else {
      tokens = KeTokens.dark();
      colorScheme = const ColorScheme(
        brightness: Brightness.dark,
        primary: Color(0xFFE0B6C4),
        onPrimary: Color(0xFF41202C),
        primaryContainer: Color(0xFF5A3542),
        onPrimaryContainer: Color(0xFFFFD9E2),
        secondary: Color(0xFFA9CBAF),
        onSecondary: Color(0xFF143720),
        secondaryContainer: Color(0xFF334C3A),
        onSecondaryContainer: Color(0xFFC5E8CA),
        tertiary: Color(0xFFB7C6E0),
        onTertiary: Color(0xFF213045),
        tertiaryContainer: Color(0xFF3B4A61),
        onTertiaryContainer: Color(0xFFD3E2FC),
        error: Color(0xFFF0B0B0),
        onError: Color(0xFF561D1D),
        errorContainer: Color(0xFF8C1D18),
        onErrorContainer: Color(0xFFF9DEDC),
        surface: Color(0xFF211E1B),
        onSurface: Color(0xFFECE6DE),
        onSurfaceVariant: Color(0xFFC8C0B7),
        outline: Color(0xFF7E776E),
        outlineVariant: Color(0xFF3A3630),
        surfaceContainerLowest: Color(0xFF1B1917),
        surfaceContainerLow: Color(0xFF26221F),
        surfaceContainer: Color(0xFF2C2825),
        surfaceContainerHigh: Color(0xFF302C27),
        surfaceContainerHighest: Color(0xFF3B3631),
      );
    }

    final baseTextTheme = _appliedTextTheme(
      ThemeData(
        useMaterial3: true,
        brightness: Brightness.dark,
        colorScheme: colorScheme,
      ),
    );

    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.dark,
      colorScheme: colorScheme,
      scaffoldBackgroundColor: tokens.colors.page,
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      textTheme: baseTextTheme,
      floatingActionButtonTheme: FloatingActionButtonThemeData(
        backgroundColor: tokens.colors.accent,
        foregroundColor: tokens.colors.onAccent,
      ),
      extensions: [tokens],
    );
  }
}
