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

const double _kTabBarHeight = 60.0;

/// Floating Liquid Glass navigation bar inspired by iOS 26.
///
/// Presents a compact, floating translucent glass capsule above application content.
/// Destination selection is expressed through adaptive monochromatic emphasis
/// (filled vs outline icon, high-emphasis vs muted text) without large sliding
/// tiles or segmented control thumbs.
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
    final bottomInset = MediaQuery.viewPaddingOf(context).bottom;

    return Padding(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.xl,
        0,
        tokens.spacing.xl,
        bottomInset + tokens.spacing.sm,
      ),
      child: SizedBox(
        height: _kTabBarHeight,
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

    // Adaptive monochromatic hierarchy:
    // Selected: high-emphasis primary text color, filled icon, semi-bold label.
    // Unselected: muted tertiary/secondary foreground, outline icon, regular label.
    final selectedColor = colors.textPrimary;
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
      child: AnimatedOpacity(
        duration: tokens.motion.durationFast,
        curve: Curves.easeOutCubic,
        opacity: _isPressed ? 0.72 : 1.0,
        child: Center(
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
                      size: 21,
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
              const SizedBox(height: 2.5),
              AnimatedDefaultTextStyle(
                duration: tokens.motion.durationFast,
                curve: Curves.easeOutCubic,
                style: tokens.typography.caption.copyWith(
                  fontSize: 10.5,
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
    );
  }
}
