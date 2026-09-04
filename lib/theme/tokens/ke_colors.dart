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
    required this.secondaryAccent,
    required this.tertiaryAccent,
    required this.userBubble,
    required this.assistantBubble,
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
  final Color secondaryAccent;
  final Color tertiaryAccent;
  final Color userBubble;
  final Color assistantBubble;
  final Color glassFill;
  final Color glassTint;
  final Color glassHighlight;
  final bool isDark;

  factory KeColorTokens.light() {
    return const KeColorTokens(
      page: Color(0xFFF2F0EA),
      surface: Color(0xFFFBF8F3),
      surfaceElevated: Color(0xFFEAE6E0),
      surfaceTransient: Color(0xEBFBF8F3),
      textPrimary: Color(0xFF1B1917),
      textSecondary: Color(0xFF5F5A54),
      textTertiary: Color(0xFF8A847C),
      accent: Color(0xFF6D4B57),
      onAccent: Color(0xFFFFFFFF),
      separator: Color(0x29ABA49B),
      danger: Color(0xFFA24D4D),
      onDanger: Color(0xFFFFFFFF),
      success: Color(0xFF5A7A63),
      secondaryAccent: Color(0xFF5A7A63),
      tertiaryAccent: Color(0xFF5F6E86),
      userBubble: Color(0xFFE9E3DE),
      assistantBubble: Color(0xFFF7F3EE),
      glassFill: Color(0xCCF2F0EA),
      glassTint: Color(0x086D4B57),
      glassHighlight: Color(0x60FFFFFF),
      isDark: false,
    );
  }

  factory KeColorTokens.dark() {
    return const KeColorTokens(
      page: Color(0xFF1B1917),
      surface: Color(0xFF211E1B),
      surfaceElevated: Color(0xFF302C27),
      surfaceTransient: Color(0xEB211E1B),
      textPrimary: Color(0xFFECE6DE),
      textSecondary: Color(0xFFC8C0B7),
      textTertiary: Color(0xFFA9A299),
      accent: Color(0xFFE0B6C4),
      onAccent: Color(0xFF41202C),
      separator: Color(0x297E776E),
      danger: Color(0xFFF0B0B0),
      onDanger: Color(0xFF561D1D),
      success: Color(0xFFA9CBAF),
      secondaryAccent: Color(0xFFA9CBAF),
      tertiaryAccent: Color(0xFFB7C6E0),
      userBubble: Color(0xFF31282B),
      assistantBubble: Color(0xFF211E1B),
      glassFill: Color(0xCC1B1917),
      glassTint: Color(0x0DE0B6C4),
      glassHighlight: Color(0x33FFFFFF),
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
        success: cs.secondary,
        secondaryAccent: cs.secondary,
        tertiaryAccent: cs.tertiary,
        userBubble: cs.surfaceContainerHigh,
        assistantBubble: cs.surface,
        glassFill: cs.surfaceContainerLow.withValues(alpha: 0.82),
        glassTint: cs.primary.withValues(alpha: 0.05),
        glassHighlight: const Color(0x33FFFFFF),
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
        success: cs.secondary,
        secondaryAccent: cs.secondary,
        tertiaryAccent: cs.tertiary,
        userBubble: cs.surfaceContainerHigh,
        assistantBubble: cs.surface,
        glassFill: cs.surface.withValues(alpha: 0.85),
        glassTint: cs.primary.withValues(alpha: 0.03),
        glassHighlight: const Color(0x60FFFFFF),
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
    Color? secondaryAccent,
    Color? tertiaryAccent,
    Color? userBubble,
    Color? assistantBubble,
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
      secondaryAccent: secondaryAccent ?? this.secondaryAccent,
      tertiaryAccent: tertiaryAccent ?? this.tertiaryAccent,
      userBubble: userBubble ?? this.userBubble,
      assistantBubble: assistantBubble ?? this.assistantBubble,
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
      secondaryAccent: Color.lerp(secondaryAccent, other.secondaryAccent, t)!,
      tertiaryAccent: Color.lerp(tertiaryAccent, other.tertiaryAccent, t)!,
      userBubble: Color.lerp(userBubble, other.userBubble, t)!,
      assistantBubble: Color.lerp(assistantBubble, other.assistantBubble, t)!,
      glassFill: Color.lerp(glassFill, other.glassFill, t)!,
      glassTint: Color.lerp(glassTint, other.glassTint, t)!,
      glassHighlight: Color.lerp(glassHighlight, other.glassHighlight, t)!,
      isDark: t < 0.5 ? isDark : other.isDark,
    );
  }
}
