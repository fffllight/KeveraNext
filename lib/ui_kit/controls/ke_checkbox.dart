import 'package:flutter/cupertino.dart';

import '../../theme/tokens/ke_tokens.dart';
import '../cards/ke_list_row.dart';

class KeCheckbox extends StatelessWidget {
  const KeCheckbox({super.key, required this.value, required this.onChanged});
  final bool value;
  final ValueChanged<bool?>? onChanged;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    return SizedBox.square(
      dimension: tokens.sizes.tapTarget,
      child: CupertinoCheckbox(
        value: value,
        onChanged: onChanged,
        shape: const CircleBorder(),
        activeColor: tokens.colors.accent,
        checkColor: tokens.colors.onAccent,
        side: BorderSide(color: tokens.colors.textTertiary, width: 1.5),
      ),
    );
  }
}

class KeCheckboxRow extends StatelessWidget {
  const KeCheckboxRow({
    super.key,
    required this.title,
    required this.value,
    required this.onChanged,
    this.subtitle,
  });
  final Widget title;
  final Widget? subtitle;
  final bool value;
  final ValueChanged<bool?>? onChanged;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: KeListRow(
      titleWidget: title,
      subtitleWidget: subtitle,
      enabled: onChanged != null,
      onTap: onChanged == null ? null : () => onChanged!(!value),
      trailing: KeCheckbox(value: value, onChanged: onChanged),
    ),
  );
}
