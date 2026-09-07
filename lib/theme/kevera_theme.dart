import 'package:flutter/material.dart';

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

  static TextTheme _appliedTextTheme(ThemeData base) {
    const type = KeTypographyTokens();
    return TextTheme(
      displayLarge: type.largeTitle,
      displayMedium: type.largeTitle,
      displaySmall: type.largeTitle,
      headlineLarge: type.largeTitle,
      headlineMedium: type.title,
      headlineSmall: type.title,
      titleLarge: type.headline,
      titleMedium: type.bodyMedium,
      titleSmall: type.subheadline,
      bodyLarge: type.body,
      bodyMedium: type.body,
      bodySmall: type.subheadline,
      labelLarge: type.bodyMedium,
      labelMedium: type.subheadline,
      labelSmall: type.caption,
    ).apply(
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      bodyColor: base.colorScheme.onSurface,
      displayColor: base.colorScheme.onSurface,
    );
  }

  static ThemeData _components(ThemeData base, KeTokens tokens) {
    final colors = tokens.colors;
    final radius = BorderRadius.circular(tokens.radii.control);
    final border = OutlineInputBorder(
      borderRadius: radius,
      borderSide: BorderSide.none,
    );
    return base.copyWith(
      inputDecorationTheme: InputDecorationThemeData(
        filled: true,
        fillColor: colors.surfaceElevated,
        isDense: true,
        contentPadding: EdgeInsets.symmetric(
          horizontal: tokens.spacing.md,
          vertical: tokens.spacing.md,
        ),
        constraints: BoxConstraints(minHeight: tokens.sizes.tapTarget),
        border: border,
        enabledBorder: border,
        disabledBorder: border,
        focusedBorder: border.copyWith(
          borderSide: BorderSide(color: colors.accent, width: 1.5),
        ),
        errorBorder: border.copyWith(
          borderSide: BorderSide(color: colors.danger),
        ),
        focusedErrorBorder: border.copyWith(
          borderSide: BorderSide(color: colors.danger, width: 1.5),
        ),
        hintStyle: tokens.typography.body.copyWith(color: colors.textTertiary),
        helperStyle: tokens.typography.subheadline.copyWith(
          color: colors.textSecondary,
        ),
        errorStyle: tokens.typography.subheadline.copyWith(
          color: colors.danger,
        ),
        prefixIconColor: colors.textSecondary,
        suffixIconColor: colors.textSecondary,
      ),
      menuButtonTheme: MenuButtonThemeData(
        style: ButtonStyle(
          splashFactory: NoSplash.splashFactory,
          overlayColor: WidgetStatePropertyAll(
            colors.accent.withValues(alpha: 0.08),
          ),
          minimumSize: WidgetStatePropertyAll(Size(0, tokens.sizes.rowHeight)),
          textStyle: WidgetStatePropertyAll(base.textTheme.bodyMedium),
          foregroundColor: WidgetStatePropertyAll(colors.textPrimary),
          iconColor: WidgetStateProperty.resolveWith(
            (states) => states.contains(WidgetState.disabled)
                ? colors.textTertiary
                : colors.textPrimary,
          ),
          iconSize: const WidgetStatePropertyAll(20),
          padding: WidgetStatePropertyAll(
            EdgeInsets.symmetric(
              horizontal: tokens.spacing.lg,
              vertical: tokens.spacing.sm,
            ),
          ),
          shape: WidgetStatePropertyAll(
            RoundedRectangleBorder(borderRadius: radius),
          ),
          backgroundColor: const WidgetStatePropertyAll(Colors.transparent),
          elevation: const WidgetStatePropertyAll(0),
          shadowColor: const WidgetStatePropertyAll(Colors.transparent),
          surfaceTintColor: const WidgetStatePropertyAll(Colors.transparent),
          side: const WidgetStatePropertyAll(BorderSide.none),
          visualDensity: VisualDensity.standard,
          tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        ),
      ),
      dividerTheme: DividerThemeData(
        color: colors.separator,
        thickness: 0.5,
        space: 0.5,
      ),
      scrollbarTheme: ScrollbarThemeData(
        thumbColor: WidgetStateProperty.resolveWith((states) {
          if (states.contains(WidgetState.dragged)) return colors.accent;
          if (states.contains(WidgetState.hovered)) return colors.textSecondary;
          return colors.textTertiary;
        }),
        thickness: WidgetStatePropertyAll(tokens.spacing.xs),
        radius: Radius.circular(tokens.radii.full),
      ),
      tooltipTheme: TooltipThemeData(
        decoration: BoxDecoration(
          color: colors.surfaceTransient,
          borderRadius: radius,
          border: Border.all(color: colors.separator, width: 0.5),
        ),
        textStyle: tokens.typography.subheadline.copyWith(
          color: colors.textPrimary,
        ),
        padding: EdgeInsets.symmetric(
          horizontal: tokens.spacing.md,
          vertical: tokens.spacing.sm,
        ),
      ),
    );
  }

  static ThemeData light() {
    final tokens = KeTokens.light();
    const colorScheme = ColorScheme(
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

    final baseTextTheme = _appliedTextTheme(
      ThemeData(
        useMaterial3: true,
        brightness: Brightness.light,
        colorScheme: colorScheme,
      ),
    );

    return _components(
      ThemeData(
        useMaterial3: true,
        brightness: Brightness.light,
        colorScheme: colorScheme,
        scaffoldBackgroundColor: tokens.colors.page,
        fontFamily: kKeFontSans,
        fontFamilyFallback: kKeFontFallback,
        textTheme: baseTextTheme,
        extensions: [tokens],
      ),
      tokens,
    );
  }

  static ThemeData dark() {
    final tokens = KeTokens.dark();
    const colorScheme = ColorScheme(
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

    final baseTextTheme = _appliedTextTheme(
      ThemeData(
        useMaterial3: true,
        brightness: Brightness.dark,
        colorScheme: colorScheme,
      ),
    );

    return _components(
      ThemeData(
        useMaterial3: true,
        brightness: Brightness.dark,
        colorScheme: colorScheme,
        scaffoldBackgroundColor: tokens.colors.page,
        fontFamily: kKeFontSans,
        fontFamilyFallback: kKeFontFallback,
        textTheme: baseTextTheme,
        extensions: [tokens],
      ),
      tokens,
    );
  }
}
