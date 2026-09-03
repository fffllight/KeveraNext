import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../theme/glass/ke_glass_surface.dart';
import '../theme/tokens/ke_tokens.dart';

class KeTabItem {
  const KeTabItem({
    required this.label,
    required this.icon,
    this.selectedIcon,
    this.badgeCount = 0,
  });

  final String label;
  final IconData icon;
  final IconData? selectedIcon;
  final int badgeCount;
}

/// Floating Liquid Glass capsule navigation bar.
class KeTabBar extends StatelessWidget {
  const KeTabBar({
    super.key,
    required this.items,
    required this.currentIndex,
    required this.onSelected,
  }) : assert(items.length >= 2);

  final List<KeTabItem> items;
  final int currentIndex;
  final ValueChanged<int> onSelected;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isDark = colors.isDark;

    return Padding(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.xl,
        0,
        tokens.spacing.xl,
        MediaQuery.viewPaddingOf(context).bottom + tokens.spacing.sm,
      ),
      child: SizedBox(
        height: tokens.sizes.tabHeight,
        child: KeGlassSurface(
          role: KeGlassRole.tabBar,
          child: LayoutBuilder(
            builder: (context, constraints) {
              final count = items.length;
              final itemWidth = constraints.maxWidth / count;
              final thumbPadding = tokens.spacing.xs;

              return Stack(
                children: [
                  // Animated selected thumb
                  AnimatedPositioned(
                    duration: tokens.motion.durationFast,
                    curve: Curves.easeOutCubic,
                    left: currentIndex * itemWidth + thumbPadding,
                    top: thumbPadding,
                    bottom: thumbPadding,
                    width: itemWidth - (thumbPadding * 2),
                    child: Container(
                      decoration: BoxDecoration(
                        color: isDark
                            ? const Color(0x33FFFFFF)
                            : const Color(0x24000000),
                        borderRadius: BorderRadius.circular(
                          tokens.radii.navigation - thumbPadding,
                        ),
                      ),
                    ),
                  ),
                  // Tabs row
                  Row(
                    children: [
                      for (int i = 0; i < items.length; i++)
                        Expanded(child: _buildTabItem(context, items[i], i)),
                    ],
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );
  }

  Widget _buildTabItem(BuildContext context, KeTabItem item, int index) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isSelected = index == currentIndex;

    final iconColor = isSelected ? colors.accent : colors.textSecondary;
    final textColor = isSelected ? colors.textPrimary : colors.textTertiary;

    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: () {
        if (index != currentIndex) {
          HapticFeedback.selectionClick();
          onSelected(index);
        }
      },
      child: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Stack(
              clipBehavior: Clip.none,
              children: [
                Icon(
                  isSelected ? (item.selectedIcon ?? item.icon) : item.icon,
                  size: 22,
                  color: iconColor,
                ),
                if (item.badgeCount > 0)
                  Positioned(
                    top: -2,
                    right: -6,
                    child: Container(
                      padding: const EdgeInsets.all(3),
                      decoration: BoxDecoration(
                        color: colors.danger,
                        shape: BoxShape.circle,
                      ),
                      constraints: const BoxConstraints(
                        minWidth: 8,
                        minHeight: 8,
                      ),
                    ),
                  ),
              ],
            ),
            const SizedBox(height: 2),
            Text(
              item.label,
              style: tokens.typography.caption.copyWith(
                fontSize: 10,
                fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
                color: textColor,
              ),
              maxLines: 1,
            ),
          ],
        ),
      ),
    );
  }
}
