import 'package:flutter/cupertino.dart';

import '../../theme/tokens/ke_tokens.dart';

class KeSlider extends StatelessWidget {
  const KeSlider({
    super.key,
    required this.value,
    required this.onChanged,
    this.min = 0,
    this.max = 1,
    this.divisions,
    this.label,
  });
  final double value, min, max;
  final int? divisions;
  final String? label;
  final ValueChanged<double>? onChanged;

  @override
  Widget build(BuildContext context) => Semantics(
    value: label,
    child: SizedBox(
      height: context.keTokens.sizes.tapTarget,
      width: double.infinity,
      child: CupertinoSlider(
        value: value,
        min: min,
        max: max,
        divisions: divisions,
        onChanged: onChanged,
        activeColor: context.keTokens.colors.accent,
      ),
    ),
  );
}
