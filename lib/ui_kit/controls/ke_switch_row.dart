import 'package:flutter/material.dart';

import '../cards/ke_list_row.dart';
import 'ke_switch.dart';

class KeSwitchRow extends StatelessWidget {
  const KeSwitchRow({
    super.key,
    required this.title,
    required this.value,
    required this.onChanged,
    this.subtitle,
    this.leading,
  });

  final Widget title;
  final Widget? subtitle;
  final Widget? leading;
  final bool value;
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: KeListRow(
      leading: leading,
      titleWidget: title,
      subtitleWidget: subtitle,
      enabled: onChanged != null,
      onTap: onChanged == null ? null : () => onChanged!(!value),
      trailing: KeSwitch(value: value, onChanged: onChanged),
    ),
  );
}
