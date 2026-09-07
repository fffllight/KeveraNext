import 'package:flutter/material.dart';

import '../../theme/kevera_theme.dart';

/// Glass notice; ScaffoldMessenger only owns queuing, dismissal and safe insets.
void showKeNotice(
  BuildContext context,
  String message, {
  Duration duration = const Duration(seconds: 4),
}) {
  ScaffoldMessenger.of(context).showSnackBar(
    SnackBar(
      duration: duration,
      behavior: SnackBarBehavior.floating,
      backgroundColor: Colors.transparent,
      elevation: 0,
      padding: EdgeInsets.zero,
      content: Builder(
        builder: (context) {
          final tokens = context.keTokens;
          return KeGlassSurface(
            role: KeGlassRole.popover,
            child: Padding(
              padding: EdgeInsets.all(tokens.spacing.lg),
              child: Text(
                message,
                style: tokens.typography.body.copyWith(
                  color: tokens.colors.textPrimary,
                ),
              ),
            ),
          );
        },
      ),
    ),
  );
}
