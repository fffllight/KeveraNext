import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../theme/glass/ke_glass_surface.dart';
import '../theme/glass/ke_liquid_glass_filter.dart';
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
  static const double minimizedHeight = 43.2;
  static const double horizontalInset = 24.0;
  static const double bottomGap = 6.0;
  static const double minBottomPadding = 12.0;
  static const double minTouchTargetHeight = 48.0;

  static const double iconSize = 20.5;
  static const double minimizedIconSize = 17.0;
  static const double labelFontSize = 10.5;
  static const double minimizedLabelFontSize = 9.5;
  static const double iconLabelGap = 2.5;
  static const double minimizedIconLabelGap = 1.5;

  static const double pressScale = 0.98;
  static const double pressOpacity = 0.85;

  static const double lensWidth = 60.0;
  static const double minimizedLensWidth = 48.0;
  static const double lensHeight = 40.0;
  static const double minimizedLensHeight = 32.0;
}

/// Floating Liquid Glass navigation bar inspired by iOS 26.
///
/// Features dynamic scroll-driven geometry compacting (~80% scale),
/// a moving refractive selection lens with subtle edge highlights,
/// and smooth horizontal drag interaction across destinations.
class KeTabBar extends StatefulWidget {
  const KeTabBar({
    super.key,
    required this.items,
    required this.currentIndex,
    required this.onSelected,
    this.isMinimized = false,
  }) : assert(items.length >= 2);

  final List<KeTabItem> items;
  final int currentIndex;
  final ValueChanged<int> onSelected;
  final bool isMinimized;

  @override
  State<KeTabBar> createState() => _KeTabBarState();
}

class _KeTabBarState extends State<KeTabBar>
    with SingleTickerProviderStateMixin {
  late AnimationController _lensController;
  Animation<double>? _lensAnimation;
  double _lensIndex = 0.0;

  bool _isDragging = false;
  int? _previewIndex;
  int? _dragStartIndex;

  @override
  void initState() {
    super.initState();
    _lensIndex = widget.currentIndex.toDouble();
    _lensController = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 260),
    );
  }

  @override
  void didUpdateWidget(KeTabBar oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!_isDragging && widget.currentIndex != oldWidget.currentIndex) {
      _animateLensTo(widget.currentIndex.toDouble());
    }
  }

  @override
  void dispose() {
    _lensController.dispose();
    super.dispose();
  }

  void _animateLensTo(double targetIndex) {
    _lensAnimation =
        Tween<double>(begin: _lensIndex, end: targetIndex).animate(
          CurvedAnimation(parent: _lensController, curve: Curves.easeOutCubic),
        )..addListener(() {
          setState(() {
            _lensIndex = _lensAnimation!.value;
          });
        });
    _lensController.forward(from: 0.0);
  }

  void _onHorizontalDragStart(DragStartDetails details, double barWidth) {
    _isDragging = true;
    _dragStartIndex = widget.currentIndex;
    _previewIndex = widget.currentIndex;
    _lensController.stop();
  }

  void _onHorizontalDragUpdate(DragUpdateDetails details, double barWidth) {
    final localX = details.localPosition.dx;
    final tabWidth = barWidth / widget.items.length;
    final fractionalIndex = (localX / tabWidth - 0.5).clamp(
      0.0,
      (widget.items.length - 1).toDouble(),
    );
    final nearestIndex = (localX / tabWidth).floor().clamp(
      0,
      widget.items.length - 1,
    );

    setState(() {
      _lensIndex = fractionalIndex;
      if (nearestIndex != _previewIndex) {
        _previewIndex = nearestIndex;
        HapticFeedback.selectionClick();
      }
    });
  }

  void _onHorizontalDragEnd(DragEndDetails details) {
    _isDragging = false;
    final targetIndex = _previewIndex ?? widget.currentIndex;
    _animateLensTo(targetIndex.toDouble());
    if (targetIndex != _dragStartIndex) {
      HapticFeedback.selectionClick();
    }
    if (targetIndex != widget.currentIndex || widget.isMinimized) {
      widget.onSelected(targetIndex);
    }
    _previewIndex = null;
    _dragStartIndex = null;
  }

  void _onHorizontalDragCancel() {
    _isDragging = false;
    _animateLensTo(widget.currentIndex.toDouble());
    _previewIndex = null;
    _dragStartIndex = null;
  }

  void _handleItemTap(int index) {
    if (widget.isMinimized) {
      HapticFeedback.selectionClick();
      _animateLensTo(index.toDouble());
      widget.onSelected(index);
      return;
    }
    if (index != widget.currentIndex) {
      HapticFeedback.selectionClick();
      _animateLensTo(index.toDouble());
      widget.onSelected(index);
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final isDark = tokens.colors.isDark;

    final screenWidth = MediaQuery.sizeOf(context).width;
    final bottomInset = MediaQuery.viewPaddingOf(context).bottom;
    final bottomPadding = bottomInset > 0
        ? bottomInset + _KeTabBarGeometry.bottomGap
        : _KeTabBarGeometry.minBottomPadding;

    final expandedWidth = (screenWidth - _KeTabBarGeometry.horizontalInset * 2)
        .clamp(200.0, 600.0);
    final minimizedWidth = expandedWidth * 0.80;

    final activeDisplayIndex = _previewIndex ?? widget.currentIndex;

    return TweenAnimationBuilder<double>(
      tween: Tween<double>(end: widget.isMinimized ? 1.0 : 0.0),
      duration: const Duration(milliseconds: 280),
      curve: Curves.easeOutCubic,
      builder: (context, minimizeProgress, _) {
        final currentWidth = ui.lerpDouble(
          expandedWidth,
          minimizedWidth,
          minimizeProgress,
        )!;
        final currentHeight = ui.lerpDouble(
          _KeTabBarGeometry.height,
          _KeTabBarGeometry.minimizedHeight,
          minimizeProgress,
        )!;
        final currentRadius = currentHeight / 2;

        final lensWidth = ui.lerpDouble(
          _KeTabBarGeometry.lensWidth,
          _KeTabBarGeometry.minimizedLensWidth,
          minimizeProgress,
        )!;
        final lensHeight = ui.lerpDouble(
          _KeTabBarGeometry.lensHeight,
          _KeTabBarGeometry.minimizedLensHeight,
          minimizeProgress,
        )!;
        final iconSize = ui.lerpDouble(
          _KeTabBarGeometry.iconSize,
          _KeTabBarGeometry.minimizedIconSize,
          minimizeProgress,
        )!;
        final labelFontSize = ui.lerpDouble(
          _KeTabBarGeometry.labelFontSize,
          _KeTabBarGeometry.minimizedLabelFontSize,
          minimizeProgress,
        )!;
        final iconLabelGap = ui.lerpDouble(
          _KeTabBarGeometry.iconLabelGap,
          _KeTabBarGeometry.minimizedIconLabelGap,
          minimizeProgress,
        )!;

        final tabWidth = currentWidth / widget.items.length;
        final lensCenterX = (_lensIndex + 0.5) * tabWidth;
        final lensLeft = (lensCenterX - lensWidth / 2).clamp(
          0.0,
          currentWidth - lensWidth,
        );
        final lensTop = (currentHeight - lensHeight) / 2;

        final touchHeight = math.max(
          currentHeight,
          _KeTabBarGeometry.minTouchTargetHeight,
        );

        return Align(
          alignment: Alignment.bottomCenter,
          child: Padding(
            padding: EdgeInsets.only(bottom: bottomPadding),
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onHorizontalDragStart: (d) =>
                  _onHorizontalDragStart(d, currentWidth),
              onHorizontalDragUpdate: (d) =>
                  _onHorizontalDragUpdate(d, currentWidth),
              onHorizontalDragEnd: _onHorizontalDragEnd,
              onHorizontalDragCancel: _onHorizontalDragCancel,
              child: SizedBox(
                width: currentWidth,
                height: touchHeight,
                child: Center(
                  child: SizedBox(
                    width: currentWidth,
                    height: currentHeight,
                    child: KeGlassSurface(
                      role: KeGlassRole.tabBar,
                      borderRadius: BorderRadius.circular(currentRadius),
                      child: Stack(
                        clipBehavior: Clip.none,
                        children: [
                          Positioned(
                            left: lensLeft,
                            top: lensTop,
                            width: lensWidth,
                            height: lensHeight,
                            child: _KeTabSelectionLens(
                              width: lensWidth,
                              height: lensHeight,
                              isDark: isDark,
                            ),
                          ),
                          Row(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              for (int i = 0; i < widget.items.length; i++)
                                Expanded(
                                  child: _KeTabItemWidget(
                                    item: widget.items[i],
                                    isSelected: i == activeDisplayIndex,
                                    iconSize: iconSize,
                                    labelFontSize: labelFontSize,
                                    iconLabelGap: iconLabelGap,
                                    onTap: () => _handleItemTap(i),
                                  ),
                                ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

class _KeTabSelectionLens extends StatelessWidget {
  const _KeTabSelectionLens({
    required this.width,
    required this.height,
    required this.isDark,
  });

  final double width;
  final double height;
  final bool isDark;

  @override
  Widget build(BuildContext context) {
    final radius = height / 2;
    final lensSpec = KeveraLiquidGlassSpec(
      blurSigma: 6.0,
      radius: radius,
      refractionHeight: 12.0,
      refractionAmount: 10.0,
      depthEffect: 0.12,
      dispersion: 0.8,
      tint: isDark ? const Color(0x12FFFFFF) : const Color(0x0AFFFFFF),
      saturation: 1.08,
      highlightAngle: -0.85,
      highlightAlpha: isDark ? 0.38 : 0.48,
      highlightWidth: 1.1,
    );

    return IgnorePointer(
      child: DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(radius),
          border: Border.all(
            color: isDark ? const Color(0x24FFFFFF) : const Color(0x14000000),
            width: 0.5,
          ),
          boxShadow: [
            BoxShadow(
              color: isDark ? const Color(0x28000000) : const Color(0x0A000000),
              blurRadius: 8,
              offset: const Offset(0, 1.5),
              spreadRadius: -0.5,
            ),
          ],
        ),
        child: KeveraLiquidGlassFilter(
          spec: lensSpec,
          child: const SizedBox.expand(),
        ),
      ),
    );
  }
}

class _KeTabItemWidget extends StatefulWidget {
  const _KeTabItemWidget({
    required this.item,
    required this.isSelected,
    required this.iconSize,
    required this.labelFontSize,
    required this.iconLabelGap,
    required this.onTap,
  });

  final KeTabItem item;
  final bool isSelected;
  final double iconSize;
  final double labelFontSize;
  final double iconLabelGap;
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

    final selectedColor = colors.accent;
    final unselectedColor = Color.lerp(
      colors.textTertiary,
      colors.textSecondary,
      0.35,
    )!;

    final targetColor = isSelected ? selectedColor : unselectedColor;
    final activeIcon = widget.item.selectedIcon ?? widget.item.icon;
    final currentIcon = isSelected ? activeIcon : widget.item.icon;

    return Semantics(
      label: widget.item.label,
      selected: isSelected,
      button: true,
      child: GestureDetector(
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
                          size: widget.iconSize,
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
                  SizedBox(height: widget.iconLabelGap),
                  AnimatedDefaultTextStyle(
                    duration: tokens.motion.durationFast,
                    curve: Curves.easeOutCubic,
                    style: tokens.typography.caption.copyWith(
                      fontSize: widget.labelFontSize,
                      height: 1.15,
                      fontWeight: isSelected
                          ? FontWeight.w600
                          : FontWeight.w400,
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
      ),
    );
  }
}
