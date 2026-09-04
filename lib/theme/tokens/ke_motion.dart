import 'package:flutter/material.dart';

/// Motion tokens for responsive, physical micro-interactions.
@immutable
class KeMotionTokens {
  const KeMotionTokens({
    this.durationFast = const Duration(milliseconds: 120),
    this.durationMedium = const Duration(milliseconds: 240),
    this.durationSlow = const Duration(milliseconds: 320),
    this.pressScale = 0.96,
    this.curve = Curves.easeOutCubic,
  });

  final Duration durationFast;
  final Duration durationMedium;
  final Duration durationSlow;
  final double pressScale;
  final Curve curve;
}
