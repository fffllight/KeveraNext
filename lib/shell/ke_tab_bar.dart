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

abstract final class _KeTabBarGeometry {
  static const double height = 54.0;
  static const double horizontalInset = 24.0;
  static const double bottomGap = 6.0;
  static const double minBottomPadding = 12.0;
  static const double iconSize = 20.5;
  static const double labelFontSize = 10.5;
  static const double iconLabelGap = 2.5;
  static const double pressScale = 0.98;
  static const double pressOpacity = 0.85;
}

/// Floating Liquid Glass navigation bar inspired by iOS 26.
///
/// Presents a compact, floating translucent glass capsule above application content.
/// Destination selection is expressed through canonical Paper & Wine hierarchy:
/// Wine accent tint with filled icon and semibold label for active tab,
/// neutral muted secondary/tertiary foreground for inactive tabs.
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
    final bottomInset = MediaQuery.viewPaddingOf(context).bottom;
    final bottomPadding = bottomInset > 0
        ? bottomInset + _KeTabBarGeometry.bottomGap
        : _KeTabBarGeometry.minBottomPadding;

    return Padding(
      padding: EdgeInsets.fromLTRB(
        _KeTabBarGeometry.horizontalInset,
        0,
        _KeTabBarGeometry.horizontalInset,
        bottomPadding,
      ),
      child: SizedBox(
        height: _KeTabBarGeometry.height,
        child: KeGlassSurface(
          role: KeGlassRole.tabBar,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (int i = 0; i < items.length; i++)
                Expanded(
                  child: _KeTabItemWidget(
                    item: items[i],
                    isSelected: i == currentIndex,
                    onTap: () {
                      if (i != currentIndex) {
                        HapticFeedback.selectionClick();
                        onSelected(i);
                      }
                    },
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _KeTabItemWidget extends StatefulWidget {
  const _KeTabItemWidget({
    required this.item,
    required this.isSelected,
    required this.onTap,
  });

  final KeTabItem item;
  final bool isSelected;
  final VoidCallback onTap;

  @override
  State<_KeTabItemWidget> createState() => _KeTabItemWidgetState();
}

class _KeTabItemWidgetState extends State<_KeTabItemWidget> {
  bool _isPressed = false;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isSelected = widget.isSelected;

    // Paper & Wine hierarchy:
    // Selected: Wine accent (colors.accent), filled/stronger icon, semibold label.
    // Unselected: neutral muted secondary/tertiary, outline icon, regular label.
    final selectedColor = colors.accent;
    final unselectedColor = Color.lerp(
      colors.textTertiary,
      colors.textSecondary,
      0.35,
    )!;

    final targetColor = isSelected ? selectedColor : unselectedColor;
    final activeIcon = widget.item.selectedIcon ?? widget.item.icon;
    final currentIcon = isSelected ? activeIcon : widget.item.icon;

    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTapDown: (_) => setState(() => _isPressed = true),
      onTapUp: (_) => setState(() => _isPressed = false),
      onTapCancel: () => setState(() => _isPressed = false),
      onTap: widget.onTap,
      child: Center(
        child: AnimatedScale(
          duration: tokens.motion.durationFast,
          curve: Curves.easeOutCubic,
          scale: _isPressed ? _KeTabBarGeometry.pressScale : 1.0,
          child: AnimatedOpacity(
            duration: tokens.motion.durationFast,
            curve: Curves.easeOutCubic,
            opacity: _isPressed ? _KeTabBarGeometry.pressOpacity : 1.0,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Stack(
                  clipBehavior: Clip.none,
                  children: [
                    AnimatedSwitcher(
                      duration: tokens.motion.durationFast,
                      switchInCurve: Curves.easeOutCubic,
                      switchOutCurve: Curves.easeOutCubic,
                      transitionBuilder: (child, animation) =>
                          FadeTransition(opacity: animation, child: child),
                      child: Icon(
                        currentIcon,
                        key: ValueKey<IconData>(currentIcon),
                        size: _KeTabBarGeometry.iconSize,
                        color: targetColor,
                      ),
                    ),
                    if (widget.item.badgeCount > 0)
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
                const SizedBox(height: _KeTabBarGeometry.iconLabelGap),
                AnimatedDefaultTextStyle(
                  duration: tokens.motion.durationFast,
                  curve: Curves.easeOutCubic,
                  style: tokens.typography.caption.copyWith(
                    fontSize: _KeTabBarGeometry.labelFontSize,
                    height: 1.15,
                    fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
                    color: targetColor,
                    letterSpacing: -0.1,
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  child: Text(widget.item.label),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
