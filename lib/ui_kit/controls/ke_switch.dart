import 'package:flutter/cupertino.dart';
import 'package:flutter/services.dart';

import '../../theme/tokens/ke_tokens.dart';

/// A token-colored toggle with native drag, keyboard and disabled semantics.
class KeSwitch extends StatelessWidget {
  const KeSwitch({
    super.key,
    required this.value,
    required this.onChanged,
    this.enabled = true,
    this.semanticLabel,
  });

  final bool value;
  final ValueChanged<bool>? onChanged;
  final bool enabled;
  final String? semanticLabel;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final interactive = enabled && onChanged != null;
    return MergeSemantics(
      child: Semantics(
        label: semanticLabel,
        child: ConstrainedBox(
          constraints: BoxConstraints(minHeight: tokens.sizes.tapTarget),
          child: CupertinoSwitch(
            value: value,
            applyTheme: false,
            activeTrackColor: tokens.colors.accent,
            inactiveTrackColor: tokens.colors.surfaceElevated,
            thumbColor: CupertinoColors.white,
            onChanged: !interactive
                ? null
                : (next) {
                    HapticFeedback.selectionClick();
                    onChanged!(next);
                  },
          ),
        ),
      ),
    );
  }
}
