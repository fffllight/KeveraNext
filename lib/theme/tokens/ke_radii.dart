import 'dart:ui' show lerpDouble;

import 'package:flutter/foundation.dart';

/// Corner radius tokens following the [12, 20, 26, 28, 32] hierarchy.
@immutable
class KeRadiusTokens {
  const KeRadiusTokens({
    this.xs = 6.0,
    this.sm = 8.0,
    this.control = 12.0,
    this.group = 20.0,
    this.card = 26.0,
    this.sheet = 28.0,
    this.navigation = 32.0,
    this.full = 9999.0,
  });

  final double xs;
  final double sm;
  final double control;
  final double group;
  final double card;
  final double sheet;
  final double navigation;
  final double full;

  KeRadiusTokens copyWith({
    double? xs,
    double? sm,
    double? control,
    double? group,
    double? card,
    double? sheet,
    double? navigation,
    double? full,
  }) {
    return KeRadiusTokens(
      xs: xs ?? this.xs,
      sm: sm ?? this.sm,
      control: control ?? this.control,
      group: group ?? this.group,
      card: card ?? this.card,
      sheet: sheet ?? this.sheet,
      navigation: navigation ?? this.navigation,
      full: full ?? this.full,
    );
  }

  KeRadiusTokens lerp(KeRadiusTokens other, double t) {
    return KeRadiusTokens(
      xs: lerpDouble(xs, other.xs, t)!,
      sm: lerpDouble(sm, other.sm, t)!,
      control: lerpDouble(control, other.control, t)!,
      group: lerpDouble(group, other.group, t)!,
      card: lerpDouble(card, other.card, t)!,
      sheet: lerpDouble(sheet, other.sheet, t)!,
      navigation: lerpDouble(navigation, other.navigation, t)!,
      full: lerpDouble(full, other.full, t)!,
    );
  }
}
