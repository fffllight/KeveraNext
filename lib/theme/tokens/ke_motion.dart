import 'package:flutter/material.dart';
import 'package:flutter/physics.dart';

/// Motion & physics tokens for responsive, physical micro-interactions.
@immutable
class KeMotionTokens {
  const KeMotionTokens({
    this.durationFast = const Duration(milliseconds: 120),
    this.durationMedium = const Duration(milliseconds: 240),
    this.durationSlow = const Duration(milliseconds: 320),
    this.pressScale = 0.96,
    this.springMass = 1.0,
    this.springStiffness = 380.0,
    this.springDamping = 34.0,
    this.curve = Curves.easeOutCubic,
  });

  final Duration durationFast;
  final Duration durationMedium;
  final Duration durationSlow;
  final double pressScale;
  final double springMass;
  final double springStiffness;
  final double springDamping;
  final Curve curve;

  SpringDescription get springDescription => SpringDescription(
    mass: springMass,
    stiffness: springStiffness,
    damping: springDamping,
  );

  SpringSimulation createSpring({
    double start = 0.0,
    double end = 1.0,
    double velocity = 0.0,
  }) {
    return SpringSimulation(springDescription, start, end, velocity);
  }
}
