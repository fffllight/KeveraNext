import 'package:flutter/material.dart';

import '../../theme/tokens/ke_tokens.dart';

/// Grouped section container with optional header, footer, and automatic hairline dividers.
class KeListGroup extends StatelessWidget {
  const KeListGroup({
    super.key,
    required this.children,
    this.header,
    this.footer,
    this.margin,
    this.backgroundColor,
  });

  final List<Widget> children;
  final String? header;
  final String? footer;
  final EdgeInsetsGeometry? margin;
  final Color? backgroundColor;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final isDark = tokens.colors.isDark;

    if (children.isEmpty) return const SizedBox.shrink();

    final dividedChildren = <Widget>[];
    for (int i = 0; i < children.length; i++) {
      dividedChildren.add(children[i]);
      if (i < children.length - 1) {
        dividedChildren.add(
          Divider(
            height: 0.5,
            thickness: 0.5,
            indent: tokens.spacing.lg,
            color: tokens.colors.separator,
          ),
        );
      }
    }

    return Padding(
      padding:
          margin ??
          EdgeInsets.symmetric(
            horizontal: tokens.spacing.lg,
            vertical: tokens.spacing.sm,
          ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          if (header != null && header!.isNotEmpty) ...[
            Padding(
              padding: EdgeInsets.only(
                left: tokens.spacing.sm,
                bottom: tokens.spacing.xs,
              ),
              child: Text(
                header!.toUpperCase(),
                style: tokens.typography.caption.copyWith(
                  color: tokens.colors.textSecondary,
                  fontWeight: FontWeight.w600,
                  letterSpacing: 0.5,
                ),
              ),
            ),
          ],
          Container(
            decoration: BoxDecoration(
              color: backgroundColor ?? tokens.colors.surface,
              borderRadius: BorderRadius.circular(tokens.radii.group),
              border: Border.all(color: tokens.colors.separator, width: 0.5),
              boxShadow: [
                BoxShadow(
                  color: isDark
                      ? const Color(0x29000000)
                      : const Color(0x08000000),
                  blurRadius: 8,
                  offset: const Offset(0, 2),
                ),
              ],
            ),
            clipBehavior: Clip.antiAlias,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: dividedChildren,
            ),
          ),
          if (footer != null && footer!.isNotEmpty) ...[
            Padding(
              padding: EdgeInsets.only(
                left: tokens.spacing.sm,
                top: tokens.spacing.xs,
              ),
              child: Text(
                footer!,
                style: tokens.typography.caption.copyWith(
                  color: tokens.colors.textTertiary,
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}
