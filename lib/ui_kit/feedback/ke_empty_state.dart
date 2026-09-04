import 'package:flutter/material.dart';

import '../../theme/tokens/ke_tokens.dart';

/// Shared empty/error presentation for secondary content pages.
class KeEmptyState extends StatelessWidget {
  const KeEmptyState({
    super.key,
    required this.icon,
    required this.title,
    this.message,
    this.action,
    this.iconColor,
  });

  final IconData icon;
  final String title;
  final String? message;
  final Widget? action;
  final Color? iconColor;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final resolvedIconColor = iconColor ?? tokens.colors.textSecondary;

    return Center(
      child: Padding(
        padding: EdgeInsets.symmetric(horizontal: tokens.spacing.xxxl),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              width: 56,
              height: 56,
              decoration: BoxDecoration(
                color: resolvedIconColor.withValues(
                  alpha: tokens.colors.isDark ? 0.16 : 0.09,
                ),
                shape: BoxShape.circle,
              ),
              child: Icon(icon, size: 28, color: resolvedIconColor),
            ),
            SizedBox(height: tokens.spacing.md),
            Text(
              title,
              textAlign: TextAlign.center,
              style: tokens.typography.headline.copyWith(
                color: tokens.colors.textPrimary,
              ),
            ),
            if (message != null && message!.isNotEmpty) ...[
              SizedBox(height: tokens.spacing.xs),
              Text(
                message!,
                textAlign: TextAlign.center,
                style: tokens.typography.subheadline.copyWith(
                  color: tokens.colors.textSecondary,
                ),
              ),
            ],
            if (action != null) ...[
              SizedBox(height: tokens.spacing.lg),
              action!,
            ],
          ],
        ),
      ),
    );
  }
}
