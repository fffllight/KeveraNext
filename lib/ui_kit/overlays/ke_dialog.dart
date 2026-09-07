import 'package:flutter/material.dart';

import '../../theme/kevera_theme.dart';

/// Scrolls the body above the keyboard while keeping actions reachable.
class KeDialog extends StatelessWidget {
  const KeDialog({super.key, this.title, this.content, this.actions});

  final Widget? title, content;
  final List<Widget>? actions;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    return Dialog(
      backgroundColor: Colors.transparent,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      insetPadding: EdgeInsets.symmetric(
        horizontal: tokens.spacing.lg,
        vertical: tokens.spacing.xxl,
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: KeGlassSurface(
          role: KeGlassRole.popover,
          borderRadius: BorderRadius.circular(tokens.radii.sheet),
          child: Padding(
            padding: EdgeInsets.all(tokens.spacing.xl),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (title != null) ...[
                  Semantics(
                    namesRoute: true,
                    header: true,
                    child: DefaultTextStyle.merge(
                      style: tokens.typography.headline.copyWith(
                        color: tokens.colors.textPrimary,
                      ),
                      child: title!,
                    ),
                  ),
                  SizedBox(height: tokens.spacing.lg),
                ],
                if (content != null)
                  Flexible(
                    child: SingleChildScrollView(
                      child: DefaultTextStyle.merge(
                        style: tokens.typography.body.copyWith(
                          color: tokens.colors.textPrimary,
                        ),
                        child: content!,
                      ),
                    ),
                  ),
                if (actions != null && actions!.isNotEmpty) ...[
                  SizedBox(height: tokens.spacing.lg),
                  OverflowBar(
                    alignment: MainAxisAlignment.end,
                    spacing: tokens.spacing.sm,
                    overflowSpacing: tokens.spacing.sm,
                    children: actions!,
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
