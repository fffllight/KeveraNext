import 'package:flutter/material.dart';

/// Semantic colors for Kevera Next surface hierarchy and actions.
@immutable
class KeColorTokens {
  const KeColorTokens({
    required this.page,
    required this.surface,
    required this.surfaceElevated,
    required this.surfaceTransient,
    required this.textPrimary,
    required this.textSecondary,
    required this.textTertiary,
    required this.accent,
    required this.onAccent,
    required this.separator,
    required this.danger,
    required this.onDanger,
    required this.success,
    required this.glassFill,
    required this.glassTint,
    required this.glassHighlight,
    required this.isDark,
  });

  final Color page;
  final Color surface;
  final Color surfaceElevated;
  final Color surfaceTransient;
  final Color textPrimary;
  final Color textSecondary;
  final Color textTertiary;
  final Color accent;
  final Color onAccent;
  final Color separator;
  final Color danger;
  final Color onDanger;
  final Color success;
  final Color glassFill;
  final Color glassTint;
  final Color glassHighlight;
  final bool isDark;

  factory KeColorTokens.light() {
    return const KeColorTokens(
      page: Color(0xFFF7F8FA),
      surface: Color(0xFFFFFFFF),
      surfaceElevated: Color(0xFFF0F2F5),
      surfaceTransient: Color(0xEBFFFFFF),
      textPrimary: Color(0xFF1A1C1E),
      textSecondary: Color(0xFF71767B),
      textTertiary: Color(0xFF9EABB5),
      accent: Color(0xFF0F6CBD),
      onAccent: Color(0xFFFFFFFF),
      separator: Color(0x1F000000),
      danger: Color(0xFFD32F2F),
      onDanger: Color(0xFFFFFFFF),
      success: Color(0xFF2E7D32),
      glassFill: Color(0xCCF7F8FA),
      glassTint: Color(0x1A0F6CBD),
      glassHighlight: Color(0x80FFFFFF),
      isDark: false,
    );
  }

  factory KeColorTokens.dark() {
    return const KeColorTokens(
      page: Color(0xFF101214),
      surface: Color(0xFF1A1D20),
      surfaceElevated: Color(0xFF24282D),
      surfaceTransient: Color(0xEB1A1D20),
      textPrimary: Color(0xFFF1F3F5),
      textSecondary: Color(0xFF9DA3A8),
      textTertiary: Color(0xFF656D76),
      accent: Color(0xFF479EF5),
      onAccent: Color(0xFF002F56),
      separator: Color(0x1FFFFFFF),
      danger: Color(0xFFF87171),
      onDanger: Color(0xFF450A0A),
      success: Color(0xFF4ADE80),
      glassFill: Color(0xCC181B1E),
      glassTint: Color(0x26479EF5),
      glassHighlight: Color(0x40FFFFFF),
      isDark: true,
    );
  }

  factory KeColorTokens.fromColorScheme(
    ColorScheme cs, {
    required bool isDark,
  }) {
    if (isDark) {
      return KeColorTokens(
        page: cs.surfaceContainerLowest,
        surface: cs.surface,
        surfaceElevated: cs.surfaceContainerHigh,
        surfaceTransient: cs.surfaceContainer.withValues(alpha: 0.92),
        textPrimary: cs.onSurface,
        textSecondary: cs.onSurfaceVariant,
        textTertiary: cs.outline,
        accent: cs.primary,
        onAccent: cs.onPrimary,
        separator: cs.outlineVariant.withValues(alpha: 0.35),
        danger: cs.error,
        onDanger: cs.onError,
        success: const Color(0xFF4ADE80),
        glassFill: cs.surfaceContainerLow.withValues(alpha: 0.82),
        glassTint: cs.primary.withValues(alpha: 0.12),
        glassHighlight: const Color(0x40FFFFFF),
        isDark: true,
      );
    } else {
      return KeColorTokens(
        page: cs.surfaceContainerLowest,
        surface: cs.surface,
        surfaceElevated: cs.surfaceContainerLow,
        surfaceTransient: cs.surfaceContainer.withValues(alpha: 0.92),
        textPrimary: cs.onSurface,
        textSecondary: cs.onSurfaceVariant,
        textTertiary: cs.outline,
        accent: cs.primary,
        onAccent: cs.onPrimary,
        separator: cs.outlineVariant.withValues(alpha: 0.45),
        danger: cs.error,
        onDanger: cs.onError,
        success: const Color(0xFF2E7D32),
        glassFill: cs.surface.withValues(alpha: 0.85),
        glassTint: cs.primary.withValues(alpha: 0.08),
        glassHighlight: const Color(0x80FFFFFF),
        isDark: false,
      );
    }
  }

  KeColorTokens copyWith({
    Color? page,
    Color? surface,
    Color? surfaceElevated,
    Color? surfaceTransient,
    Color? textPrimary,
    Color? textSecondary,
    Color? textTertiary,
    Color? accent,
    Color? onAccent,
    Color? separator,
    Color? danger,
    Color? onDanger,
    Color? success,
    Color? glassFill,
    Color? glassTint,
    Color? glassHighlight,
    bool? isDark,
  }) {
    return KeColorTokens(
      page: page ?? this.page,
      surface: surface ?? this.surface,
      surfaceElevated: surfaceElevated ?? this.surfaceElevated,
      surfaceTransient: surfaceTransient ?? this.surfaceTransient,
      textPrimary: textPrimary ?? this.textPrimary,
      textSecondary: textSecondary ?? this.textSecondary,
      textTertiary: textTertiary ?? this.textTertiary,
      accent: accent ?? this.accent,
      onAccent: onAccent ?? this.onAccent,
      separator: separator ?? this.separator,
      danger: danger ?? this.danger,
      onDanger: onDanger ?? this.onDanger,
      success: success ?? this.success,
      glassFill: glassFill ?? this.glassFill,
      glassTint: glassTint ?? this.glassTint,
      glassHighlight: glassHighlight ?? this.glassHighlight,
      isDark: isDark ?? this.isDark,
    );
  }

  KeColorTokens lerp(KeColorTokens other, double t) {
    return KeColorTokens(
      page: Color.lerp(page, other.page, t)!,
      surface: Color.lerp(surface, other.surface, t)!,
      surfaceElevated: Color.lerp(surfaceElevated, other.surfaceElevated, t)!,
      surfaceTransient: Color.lerp(
        surfaceTransient,
        other.surfaceTransient,
        t,
      )!,
      textPrimary: Color.lerp(textPrimary, other.textPrimary, t)!,
      textSecondary: Color.lerp(textSecondary, other.textSecondary, t)!,
      textTertiary: Color.lerp(textTertiary, other.textTertiary, t)!,
      accent: Color.lerp(accent, other.accent, t)!,
      onAccent: Color.lerp(onAccent, other.onAccent, t)!,
      separator: Color.lerp(separator, other.separator, t)!,
      danger: Color.lerp(danger, other.danger, t)!,
      onDanger: Color.lerp(onDanger, other.onDanger, t)!,
      success: Color.lerp(success, other.success, t)!,
      glassFill: Color.lerp(glassFill, other.glassFill, t)!,
      glassTint: Color.lerp(glassTint, other.glassTint, t)!,
      glassHighlight: Color.lerp(glassHighlight, other.glassHighlight, t)!,
      isDark: t < 0.5 ? isDark : other.isDark,
    );
  }
}
