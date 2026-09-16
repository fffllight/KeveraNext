import 'package:flutter/widgets.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';

class SettingsIcon extends StatelessWidget {
  const SettingsIcon(this.icon, {super.key, this.enabled = true});

  final IconData icon;
  final bool enabled;

  @override
  Widget build(BuildContext context) => Icon(
    icon,
    size: 22,
    color: enabled
        ? context.keTokens.colors.textSecondary
        : context.keTokens.colors.textTertiary,
  );
}
