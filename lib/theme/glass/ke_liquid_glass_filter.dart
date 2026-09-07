import 'package:kevera_next/logging/application_log_capture.dart';

import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

const _shaderAsset = 'assets/shaders/kevera_liquid_glass.frag';

@immutable
class KeveraLiquidGlassSpec {
  const KeveraLiquidGlassSpec({
    this.blurSigma = 10,
    this.radius = 28,
    this.borderRadius,
    this.refractionHeight = 16,
    this.refractionAmount = 12,
    this.depthEffect = 0.06,
    this.dispersion = 0,
    this.tint = const Color(0x1AFFFFFF),
    this.saturation = 1.14,
    this.highlightAngle = -0.8,
    this.highlightAlpha = 0.45,
    this.highlightWidth = 1.3,
    this.innerShadowAlpha = 0,
  });

  final double blurSigma;
  final double radius;
  final BorderRadius? borderRadius;
  final double refractionHeight;
  final double refractionAmount;
  final double depthEffect;
  final double dispersion;
  final Color tint;
  final double saturation;
  final double highlightAngle;
  final double highlightAlpha;
  final double highlightWidth;
  final double innerShadowAlpha;

  BorderRadius get resolvedBorderRadius =>
      borderRadius ?? BorderRadius.circular(radius);

  KeveraLiquidGlassSpec copyWith({
    double? blurSigma,
    double? radius,
    BorderRadius? borderRadius,
    double? refractionHeight,
    double? refractionAmount,
    double? depthEffect,
    double? dispersion,
    Color? tint,
    double? saturation,
    double? highlightAngle,
    double? highlightAlpha,
    double? highlightWidth,
    double? innerShadowAlpha,
  }) => KeveraLiquidGlassSpec(
    blurSigma: blurSigma ?? this.blurSigma,
    radius: radius ?? this.radius,
    borderRadius: borderRadius ?? this.borderRadius,
    refractionHeight: refractionHeight ?? this.refractionHeight,
    refractionAmount: refractionAmount ?? this.refractionAmount,
    depthEffect: depthEffect ?? this.depthEffect,
    dispersion: dispersion ?? this.dispersion,
    tint: tint ?? this.tint,
    saturation: saturation ?? this.saturation,
    highlightAngle: highlightAngle ?? this.highlightAngle,
    highlightAlpha: highlightAlpha ?? this.highlightAlpha,
    highlightWidth: highlightWidth ?? this.highlightWidth,
    innerShadowAlpha: innerShadowAlpha ?? this.innerShadowAlpha,
  );
}

/// Impeller-accelerated Liquid Glass backdrop filter with smooth blur+tint fallback.
class KeveraLiquidGlassFilter extends StatefulWidget {
  const KeveraLiquidGlassFilter({
    super.key,
    required this.spec,
    required this.child,
    this.forceFallback = false,
  });

  final KeveraLiquidGlassSpec spec;
  final Widget child;
  final bool forceFallback;

  @override
  State<KeveraLiquidGlassFilter> createState() =>
      _KeveraLiquidGlassFilterState();
}

class _KeveraLiquidGlassFilterState extends State<KeveraLiquidGlassFilter> {
  static Future<ui.FragmentProgram>? _programFuture;

  ui.FragmentShader? _shader;
  Object? _loadError;

  static bool _diagnosticsReported = false;

  static void _reportDiagnostics({
    required bool shaderFilterSupported,
    required bool programLoaded,
    required bool fallbackActive,
  }) {
    if (_diagnosticsReported) return;
    _diagnosticsReported = true;
    if (kDebugMode) {
      debugPrint(
        'Impeller shader filter supported: $shaderFilterSupported\n'
        'Liquid Glass fragment program loaded: $programLoaded\n'
        'Liquid Glass fallback active: $fallbackActive',
      );
    }
  }

  @override
  void initState() {
    super.initState();
    unawaited(_loadShader());
  }

  Future<void> _loadShader() async {
    final supported = ui.ImageFilter.isShaderFilterSupported;
    if (!supported) {
      _reportDiagnostics(
        shaderFilterSupported: false,
        programLoaded: false,
        fallbackActive: true,
      );
      return;
    }
    try {
      final program = await (_programFuture ??= ui.FragmentProgram.fromAsset(
        _shaderAsset,
      ));
      if (!mounted) return;
      setState(() => _shader = program.fragmentShader());
      _reportDiagnostics(
        shaderFilterSupported: true,
        programLoaded: true,
        fallbackActive: widget.forceFallback,
      );
    } catch (error, stackTrace) {
      ApplicationLogCapture.captureHandled(
        'theme/glass/ke_liquid_glass_filter',
        error,
        stackTrace,
      );
      if (kDebugMode) {
        debugPrint('Kevera Liquid Glass shader unavailable: $error');
        debugPrintStack(stackTrace: stackTrace);
      }
      if (mounted) setState(() => _loadError = error);
      _reportDiagnostics(
        shaderFilterSupported: true,
        programLoaded: false,
        fallbackActive: true,
      );
    }
  }

  @override
  void dispose() {
    _shader?.dispose();
    super.dispose();
  }

  ui.ImageFilter _filter(double devicePixelRatio) {
    final blur = ui.ImageFilter.blur(
      sigmaX: widget.spec.blurSigma,
      sigmaY: widget.spec.blurSigma,
      tileMode: TileMode.clamp,
    );
    final shader = _shader;
    if (widget.forceFallback || shader == null || _loadError != null) {
      return blur;
    }

    final scale = devicePixelRatio;
    final radius = widget.spec.resolvedBorderRadius;
    shader
      ..setFloat(2, radius.topLeft.x * scale)
      ..setFloat(3, radius.topRight.x * scale)
      ..setFloat(4, radius.bottomRight.x * scale)
      ..setFloat(5, radius.bottomLeft.x * scale)
      ..setFloat(6, widget.spec.refractionHeight * scale)
      ..setFloat(7, widget.spec.refractionAmount * scale)
      ..setFloat(8, widget.spec.depthEffect)
      ..setFloat(9, widget.spec.dispersion * scale)
      ..setFloat(10, widget.spec.tint.r)
      ..setFloat(11, widget.spec.tint.g)
      ..setFloat(12, widget.spec.tint.b)
      ..setFloat(13, widget.spec.tint.a)
      ..setFloat(14, widget.spec.saturation)
      ..setFloat(15, widget.spec.highlightAngle)
      ..setFloat(16, widget.spec.highlightAlpha)
      ..setFloat(17, widget.spec.highlightWidth * scale)
      ..setFloat(18, widget.spec.innerShadowAlpha);

    return ui.ImageFilter.compose(
      outer: ui.ImageFilter.shader(shader),
      inner: blur,
    );
  }

  @override
  Widget build(BuildContext context) {
    final spec = widget.spec;
    final radius = spec.resolvedBorderRadius;
    final tint = spec.tint.withValues(
      alpha: widget.forceFallback || _shader == null ? spec.tint.a : 0,
    );
    return ClipRRect(
      borderRadius: radius,
      child: BackdropFilter(
        filter: _filter(MediaQuery.devicePixelRatioOf(context)),
        child: ColoredBox(color: tint, child: widget.child),
      ),
    );
  }
}
