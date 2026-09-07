import 'package:flutter/widgets.dart';

import '../../theme/tokens/ke_tokens.dart';

/// A determinate meter; unknown-duration work uses KeActivityIndicator.
class KeProgressBar extends StatelessWidget {
  const KeProgressBar({
    super.key,
    required this.value,
    this.height = 6,
    this.color,
    this.trackColor,
  }) : assert(value >= 0 && value <= 1);
  final double value, height;
  final Color? color, trackColor;

  @override
  Widget build(BuildContext context) => Semantics(
    value: '${(value * 100).round()}%',
    child: ClipRRect(
      borderRadius: BorderRadius.circular(context.keTokens.radii.full),
      child: ColoredBox(
        color: trackColor ?? context.keTokens.colors.surfaceElevated,
        child: SizedBox(
          height: height,
          child: FractionallySizedBox(
            widthFactor: value,
            alignment: AlignmentDirectional.centerStart,
            child: ColoredBox(color: color ?? context.keTokens.colors.accent),
          ),
        ),
      ),
    ),
  );
}
