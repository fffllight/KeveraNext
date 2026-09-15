import 'package:kevera_next/platform/display_activity.dart';

import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/physics.dart';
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
  // HyperOS clock reference: 1200 px wide at the existing 24 dp side inset.
  static const double height = 56.0;
  static const double minimizedHeight = 44.8;
  static const double horizontalInset = 24.0;
  static const double contentInset = 8.0;
  static const double bottomGap = 6.0;
  static const double minBottomPadding = 24.0;
  static const double minTouchTargetHeight = 48.0;

  static const double iconSize = 24.0;
  static const double minimizedIconSize = 17.0;
  static const double labelFontSize = 11.0;
  static const double minimizedLabelFontSize = 9.5;
  static const double iconLabelGap = 2.5;
  static const double minimizedIconLabelGap = 1.5;

  static const double lensSlotOverlap = 10.0;
  static const double lensHeight = 48.0;
  static const double minimizedLensHeight = 38.4;
}

final SpringDescription _lensSpring = SpringDescription.withDampingRatio(
  mass: 1,
  stiffness: 1000,
  ratio: 1,
);

final SpringDescription _pressSpring = SpringDescription.withDampingRatio(
  mass: 1,
  stiffness: 1000,
  ratio: 1,
);

final SpringDescription _wobbleSpring = SpringDescription.withDampingRatio(
  mass: 1,
  stiffness: 700,
  ratio: 0.3,
);

const Tolerance _lensTolerance = Tolerance(distance: 0.001, velocity: 0.01);

/// Floating Liquid Glass navigation bar inspired by iOS 26 and Kyant's
/// AndroidLiquidGlass `LiquidBottomTabs` interaction/layer model.
class KeTabBar extends StatefulWidget {
  const KeTabBar({
    super.key,
    required this.items,
    required this.currentIndex,
    required this.onSelected,
    this.isMinimized = false,
    this.forceGlassFallback = false,
  }) : assert(items.length >= 2),
       assert(currentIndex >= 0 && currentIndex < items.length);

  final List<KeTabItem> items;
  final int currentIndex;
  final ValueChanged<int> onSelected;
  final bool isMinimized;

  /// Keeps interaction and selected-state behavior testable without a shader.
  final bool forceGlassFallback;

  @override
  State<KeTabBar> createState() => _KeTabBarState();
}

class _KeTabBarState extends State<KeTabBar> with TickerProviderStateMixin {
  late final AnimationController _lensController;
  late final AnimationController _pressController;
  late final AnimationController _wobbleController;

  double _lensTargetIndex = 0;
  VelocityTracker? _dragVelocityTracker;
  double _dragVelocity = 0;
  bool _isDragging = false;
  int? _previewIndex;
  Offset _interactionPosition = Offset.zero;
  int _interactionEpoch = 0;

  double get _lensIndex => _lensController.value;
  double get _pressProgress => _pressController.value.clamp(0.0, 1.0);

  @override
  void initState() {
    super.initState();
    _lensTargetIndex = widget.currentIndex.toDouble();
    _lensController = AnimationController.unbounded(
      vsync: this,
      value: _lensTargetIndex,
    )..addListener(_onAnimationTick);
    _pressController = AnimationController.unbounded(vsync: this)
      ..addListener(_onAnimationTick);
    _wobbleController = AnimationController.unbounded(vsync: this)
      ..addListener(_onAnimationTick);
  }

  @override
  void didUpdateWidget(KeTabBar oldWidget) {
    super.didUpdateWidget(oldWidget);
    final maxIndex = (widget.items.length - 1).toDouble();
    if (_lensController.value > maxIndex) {
      _lensController.value = maxIndex;
      _lensTargetIndex = maxIndex;
    }
    if (!_isDragging &&
        widget.currentIndex != oldWidget.currentIndex &&
        (_lensTargetIndex - widget.currentIndex).abs() > 0.001) {
      _startLensSpring(widget.currentIndex.toDouble());
    }
  }

  @override
  void dispose() {
    for (final controller in [
      _lensController,
      _pressController,
      _wobbleController,
    ]) {
      DisplayActivity.instance.setActive(controller, false);
    }
    _lensController.dispose();
    _pressController.dispose();
    _wobbleController.dispose();
    super.dispose();
  }

  void _onAnimationTick() {
    for (final controller in [
      _lensController,
      _pressController,
      _wobbleController,
    ]) {
      DisplayActivity.instance.setActive(controller, controller.isAnimating);
    }
    if (mounted) {
      setState(() {});
    }
  }

  TickerFuture _startLensSpring(double target, {double? velocity}) {
    final clampedTarget = target.clamp(
      0.0,
      (widget.items.length - 1).toDouble(),
    );
    _lensTargetIndex = clampedTarget;
    final currentVelocity = velocity ?? _lensController.velocity;
    _lensController.stop();
    return _lensController.animateWith(
      SpringSimulation(
        _lensSpring,
        _lensController.value,
        clampedTarget,
        currentVelocity.clamp(-20.0, 20.0),
        tolerance: _lensTolerance,
      ),
    );
  }

  void _animatePressTo(double target) {
    final currentVelocity = _pressController.velocity;
    _pressController.stop();
    _pressController.animateWith(
      SpringSimulation(
        _pressSpring,
        _pressController.value,
        target,
        currentVelocity.clamp(-10.0, 10.0),
        tolerance: _lensTolerance,
      ),
    );
  }

  void _beginInteraction(Offset position) {
    _interactionEpoch++;
    _wobbleController.value = 0;
    setState(() {
      _interactionPosition = position;
    });
    _animatePressTo(1);
  }

  Future<void> _settleLensAndRelease(
    double targetIndex, {
    bool wobble = false,
  }) async {
    final epoch = ++_interactionEpoch;
    try {
      await _startLensSpring(targetIndex).orCancel;
    } on TickerCanceled {
      return;
    }
    if (mounted && !_isDragging && epoch == _interactionEpoch) {
      _animatePressTo(0);
      if (wobble && !MediaQuery.disableAnimationsOf(context)) {
        _wobbleController.animateWith(
          SpringSimulation(_wobbleSpring, 0, 0, 40, tolerance: _lensTolerance),
        );
      }
    }
  }

  double _tabWidthFor(double barWidth) =>
      (barWidth - _KeTabBarGeometry.contentInset * 2) / widget.items.length;

  int _logicalIndexAt(double localX, double barWidth, TextDirection direction) {
    final tabWidth = _tabWidthFor(barWidth);
    final visualIndex = ((localX - _KeTabBarGeometry.contentInset) / tabWidth)
        .floor()
        .clamp(0, widget.items.length - 1);
    return direction == TextDirection.rtl
        ? widget.items.length - 1 - visualIndex
        : visualIndex;
  }

  double _visualCenterFor(
    int logicalIndex,
    double barWidth,
    TextDirection direction,
  ) {
    final visualIndex = direction == TextDirection.rtl
        ? widget.items.length - 1 - logicalIndex
        : logicalIndex;
    return _KeTabBarGeometry.contentInset +
        (visualIndex + 0.5) * _tabWidthFor(barWidth);
  }

  void _commitSelection(int targetIndex) {
    if (targetIndex != widget.currentIndex || widget.isMinimized) {
      widget.onSelected(targetIndex);
    }
  }

  void _handleItemTap(
    int index,
    double barWidth,
    double touchHeight,
    TextDirection direction,
  ) {
    if (_pressProgress < 0.01) {
      _beginInteraction(
        Offset(_visualCenterFor(index, barWidth, direction), touchHeight / 2),
      );
    }
    if (index != widget.currentIndex || widget.isMinimized) {
      HapticFeedback.selectionClick();
    }
    _commitSelection(index);
    _previewIndex = null;
    _settleLensAndRelease(index.toDouble(), wobble: true);
  }

  void _onTapUp(
    TapUpDetails details,
    double barWidth,
    double touchHeight,
    TextDirection direction,
  ) {
    setState(() {
      _interactionPosition = details.localPosition;
    });
    _handleItemTap(
      _logicalIndexAt(details.localPosition.dx, barWidth, direction),
      barWidth,
      touchHeight,
      direction,
    );
  }

  void _onTapCancel() {
    if (!_isDragging) {
      _animatePressTo(0);
    }
  }

  void _onHorizontalDragStart(
    DragStartDetails details,
    double barWidth,
    TextDirection direction,
  ) {
    _interactionEpoch++;
    _lensController.stop();
    DisplayActivity.instance.setActive(_lensController, false);
    setState(() {
      _isDragging = true;
      _dragVelocityTracker = VelocityTracker.withKind(
        details.kind ?? PointerDeviceKind.touch,
      );
      _dragVelocity = 0;
      _previewIndex = widget.currentIndex;
      _interactionPosition = details.localPosition;
    });
    _updateDragPosition(
      details.localPosition,
      details.sourceTimeStamp,
      barWidth,
      direction,
    );
    _animatePressTo(1);
  }

  void _updateDragPosition(
    Offset position,
    Duration? timeStamp,
    double barWidth,
    TextDirection direction,
  ) {
    final tabWidth = _tabWidthFor(barWidth);
    final directionSign = direction == TextDirection.rtl ? -1.0 : 1.0;
    if (timeStamp != null) {
      _dragVelocityTracker!.addPosition(timeStamp, position);
      _dragVelocity =
          _dragVelocityTracker!.getVelocity().pixelsPerSecond.dx /
          tabWidth *
          directionSign;
    }
    final visualIndex =
        (position.dx - _KeTabBarGeometry.contentInset) / tabWidth - 0.5;
    final targetIndex =
        (direction == TextDirection.rtl
                ? widget.items.length - 1 - visualIndex
                : visualIndex)
            .clamp(0.0, (widget.items.length - 1).toDouble());
    final nextPreview = targetIndex.round();
    if (nextPreview != _previewIndex) {
      HapticFeedback.selectionClick();
    }
    setState(() {
      _previewIndex = nextPreview;
      _interactionPosition = position;
      _lensTargetIndex = targetIndex;
      _lensController.value = targetIndex;
    });
  }

  void _onHorizontalDragEnd(DragEndDetails details) {
    if (!_isDragging) {
      return;
    }
    final targetIndex = _lensIndex.round().clamp(0, widget.items.length - 1);
    setState(() {
      _isDragging = false;
      _previewIndex = null;
    });
    _commitSelection(targetIndex);
    _settleLensAndRelease(targetIndex.toDouble());
  }

  void _onHorizontalDragCancel() {
    if (!_isDragging) {
      return;
    }
    setState(() {
      _isDragging = false;
      _previewIndex = null;
    });
    _settleLensAndRelease(widget.currentIndex.toDouble());
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final isDark = tokens.colors.isDark;
    final textDirection = Directionality.of(context);

    final screenWidth = MediaQuery.sizeOf(context).width;
    final bottomInset = MediaQuery.viewPaddingOf(context).bottom;
    final bottomPadding = math.max(
      bottomInset + _KeTabBarGeometry.bottomGap,
      _KeTabBarGeometry.minBottomPadding,
    );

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

        final tabWidth = _tabWidthFor(currentWidth);
        final lensWidth = tabWidth + _KeTabBarGeometry.lensSlotOverlap;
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

        final visualLensIndex = textDirection == TextDirection.rtl
            ? widget.items.length - 1 - _lensIndex
            : _lensIndex;
        final lensCenterX =
            _KeTabBarGeometry.contentInset + (visualLensIndex + 0.5) * tabWidth;
        final lensLeft = (lensCenterX - lensWidth / 2).clamp(
          0.0,
          currentWidth - lensWidth,
        );
        final lensTop = (currentHeight - lensHeight) / 2;
        final touchHeight = math.max(
          currentHeight,
          _KeTabBarGeometry.minTouchTargetHeight,
        );

        final normalizedVelocity =
            _dragVelocity / math.max(1, widget.items.length - 1);
        final velocityDeformation = _isDragging
            ? (normalizedVelocity.abs() / 10).clamp(0.0, 0.10) * _pressProgress
            : 0.0;
        final lensScaleX = 1 + velocityDeformation * 0.75;
        final lensScaleY = 1 - velocityDeformation * 0.25;

        final panelTop = (touchHeight - currentHeight) / 2;
        final localInteractionY =
            _interactionPosition.dy - panelTop.clamp(0.0, touchHeight);
        final highlightAlignment = Alignment(
          (_interactionPosition.dx / currentWidth * 2 - 1).clamp(-1.0, 1.0),
          (localInteractionY / currentHeight * 2 - 1).clamp(-1.0, 1.0),
        );
        final lightOffset = Offset(
          _interactionPosition.dx - lensCenterX,
          _interactionPosition.dy - touchHeight / 2,
        );
        final highlightAngle = lightOffset.distanceSquared < 1
            ? -0.85
            : math.atan2(lightOffset.dy, lightOffset.dx);

        Widget buildTabRow({required bool selectedReplica}) {
          return _KeTabContentRow(
            key: ValueKey(
              selectedReplica ? 'ke-tab-wine-layer' : 'ke-tab-neutral-layer',
            ),
            items: widget.items,
            semanticSelectedIndex: widget.currentIndex,
            activeDisplayIndex: activeDisplayIndex,
            selectedReplica: selectedReplica,
            iconSize: iconSize,
            labelFontSize: labelFontSize,
            iconLabelGap: iconLabelGap,
            onTap: (index) =>
                _handleItemTap(index, currentWidth, touchHeight, textDirection),
          );
        }

        return Align(
          heightFactor: 1,
          alignment: Alignment.bottomCenter,
          child: Padding(
            padding: EdgeInsets.only(bottom: bottomPadding),
            child: Listener(
              onPointerDown: (event) => _beginInteraction(event.localPosition),
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                dragStartBehavior: DragStartBehavior.down,
                onTapUp: (details) =>
                    _onTapUp(details, currentWidth, touchHeight, textDirection),
                onTapCancel: _onTapCancel,
                onHorizontalDragStart: (details) => _onHorizontalDragStart(
                  details,
                  currentWidth,
                  textDirection,
                ),
                onHorizontalDragUpdate: (details) => _updateDragPosition(
                  details.localPosition,
                  details.sourceTimeStamp,
                  currentWidth,
                  textDirection,
                ),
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
                        forceFallback: widget.forceGlassFallback,
                        child: Stack(
                          clipBehavior: Clip.none,
                          children: [
                            buildTabRow(selectedReplica: false),
                            if (_pressProgress > 0.001)
                              Positioned.fill(
                                child: _KeTabInteractiveHighlight(
                                  alignment: highlightAlignment,
                                  progress: _pressProgress,
                                  radius: currentRadius,
                                  isDark: isDark,
                                ),
                              ),
                            Positioned(
                              left: lensLeft,
                              top: lensTop,
                              width: lensWidth,
                              height: lensHeight,
                              child: Transform(
                                key: const ValueKey('ke-tab-selection-lens'),
                                alignment: Alignment.center,
                                transform:
                                    Matrix4.diagonal3Values(
                                      lensScaleX,
                                      lensScaleY,
                                      1,
                                    )..setTranslationRaw(
                                      _wobbleController.value,
                                      0,
                                      0,
                                    ),
                                child: _KeTabSelectionLens(
                                  width: lensWidth,
                                  height: lensHeight,
                                  barWidth: currentWidth,
                                  barHeight: currentHeight,
                                  lensLeft: lensLeft,
                                  lensTop: lensTop,
                                  pressProgress: _pressProgress,
                                  highlightAngle: highlightAngle,
                                  isDark: isDark,
                                  forceFallback: widget.forceGlassFallback,
                                  selectedContent: buildTabRow(
                                    selectedReplica: true,
                                  ),
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
      },
    ).withDisplayTransition(
      value: widget.isMinimized,
      duration: const Duration(milliseconds: 280),
    );
  }
}

class _KeTabInteractiveHighlight extends StatelessWidget {
  const _KeTabInteractiveHighlight({
    required this.alignment,
    required this.progress,
    required this.radius,
    required this.isDark,
  });

  final Alignment alignment;
  final double progress;
  final double radius;
  final bool isDark;

  @override
  Widget build(BuildContext context) {
    final peakAlpha = (isDark ? 0.14 : 0.10) * progress;
    return IgnorePointer(
      child: DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(radius),
          gradient: RadialGradient(
            center: alignment,
            radius: 0.9,
            colors: [
              Colors.white.withValues(alpha: peakAlpha),
              Colors.white.withValues(alpha: peakAlpha * 0.35),
              Colors.transparent,
            ],
            stops: const [0, 0.45, 1],
          ),
        ),
      ),
    );
  }
}

class _KeTabSelectionLens extends StatelessWidget {
  const _KeTabSelectionLens({
    required this.width,
    required this.height,
    required this.barWidth,
    required this.barHeight,
    required this.lensLeft,
    required this.lensTop,
    required this.pressProgress,
    required this.highlightAngle,
    required this.isDark,
    required this.forceFallback,
    required this.selectedContent,
  });

  final double width;
  final double height;
  final double barWidth;
  final double barHeight;
  final double lensLeft;
  final double lensTop;
  final double pressProgress;
  final double highlightAngle;
  final bool isDark;
  final bool forceFallback;
  final Widget selectedContent;

  @override
  Widget build(BuildContext context) {
    final radius = height / 2;
    final lensSpec = KeveraLiquidGlassSpec(
      blurSigma: ui.lerpDouble(4, 6, pressProgress)!,
      radius: radius,
      refractionHeight: ui.lerpDouble(4, 10, pressProgress)!,
      refractionAmount: ui.lerpDouble(3, 14, pressProgress)!,
      depthEffect: ui.lerpDouble(0.04, 0.12, pressProgress)!,
      dispersion: ui.lerpDouble(0.04, 0.75, pressProgress)!,
      tint: isDark
          ? Color.lerp(
              const Color(0x1FFFFFFF),
              const Color(0x08000000),
              pressProgress,
            )!
          : Color.lerp(
              const Color(0x1A000000),
              const Color(0x08000000),
              pressProgress,
            )!,
      saturation: ui.lerpDouble(1.06, 1.12, pressProgress)!,
      highlightAngle: highlightAngle,
      highlightAlpha: ui.lerpDouble(
        isDark ? 0.14 : 0.18,
        isDark ? 0.42 : 0.50,
        pressProgress,
      )!,
      highlightWidth: ui.lerpDouble(0.8, 1.1, pressProgress)!,
      innerShadowAlpha: ui.lerpDouble(0, 0.18, pressProgress)!,
    );

    return IgnorePointer(
      child: DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(radius),
          border: Border.all(
            color: isDark
                ? Color.lerp(
                    const Color(0x24FFFFFF),
                    const Color(0x2AFFFFFF),
                    pressProgress,
                  )!
                : Color.lerp(
                    const Color(0x20000000),
                    const Color(0x1C000000),
                    pressProgress,
                  )!,
            width: 0.5,
          ),
          boxShadow: [
            BoxShadow(
              color: isDark
                  ? Color.lerp(
                      const Color(0x18000000),
                      const Color(0x30000000),
                      pressProgress,
                    )!
                  : Color.lerp(
                      const Color(0x08000000),
                      const Color(0x16000000),
                      pressProgress,
                    )!,
              blurRadius: ui.lerpDouble(8, 12, pressProgress)!,
              offset: Offset(0, ui.lerpDouble(1.5, 2.5, pressProgress)!),
              spreadRadius: -0.5,
            ),
          ],
        ),
        child: KeveraLiquidGlassFilter(
          key: const ValueKey('ke-tab-selection-lens-filter'),
          spec: lensSpec,
          forceFallback: forceFallback,
          child: Stack(
            clipBehavior: Clip.hardEdge,
            children: [
              Positioned(
                left: -lensLeft,
                top: -lensTop,
                width: barWidth,
                height: barHeight,
                child: IgnorePointer(
                  child: ExcludeSemantics(child: selectedContent),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _KeTabContentRow extends StatelessWidget {
  const _KeTabContentRow({
    super.key,
    required this.items,
    required this.semanticSelectedIndex,
    required this.activeDisplayIndex,
    required this.selectedReplica,
    required this.iconSize,
    required this.labelFontSize,
    required this.iconLabelGap,
    required this.onTap,
  });

  final List<KeTabItem> items;
  final int semanticSelectedIndex;
  final int activeDisplayIndex;
  final bool selectedReplica;
  final double iconSize;
  final double labelFontSize;
  final double iconLabelGap;
  final ValueChanged<int> onTap;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: _KeTabBarGeometry.contentInset,
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (int i = 0; i < items.length; i++)
            Expanded(
              child: _KeTabItemWidget(
                key: ValueKey(
                  selectedReplica ? 'ke-tab-wine-item-$i' : 'ke-tab-item-$i',
                ),
                item: items[i],
                isSemanticallySelected: i == semanticSelectedIndex,
                useSelectedIcon: selectedReplica && i == activeDisplayIndex,
                selectedReplica: selectedReplica,
                iconSize: iconSize,
                labelFontSize: labelFontSize,
                iconLabelGap: iconLabelGap,
                onTap: () => onTap(i),
              ),
            ),
        ],
      ),
    );
  }
}

class _KeTabItemWidget extends StatelessWidget {
  const _KeTabItemWidget({
    super.key,
    required this.item,
    required this.isSemanticallySelected,
    required this.useSelectedIcon,
    required this.selectedReplica,
    required this.iconSize,
    required this.labelFontSize,
    required this.iconLabelGap,
    required this.onTap,
  });

  final KeTabItem item;
  final bool isSemanticallySelected;
  final bool useSelectedIcon;
  final bool selectedReplica;
  final double iconSize;
  final double labelFontSize;
  final double iconLabelGap;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = context.keTokens.colors;
    final selectedColor = colors.accent;
    final unselectedColor = Color.lerp(
      colors.textTertiary,
      colors.textSecondary,
      0.35,
    )!;
    final color = selectedReplica ? selectedColor : unselectedColor;
    final icon = useSelectedIcon ? item.selectedIcon ?? item.icon : item.icon;

    final content = Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          Stack(
            clipBehavior: Clip.none,
            children: [
              Icon(icon, size: iconSize, color: color),
              if (!selectedReplica && item.badgeCount > 0)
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
          SizedBox(height: iconLabelGap),
          Text(
            item.label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: context.keTokens.typography.caption.copyWith(
              fontSize: labelFontSize,
              height: 1.15,
              fontWeight: useSelectedIcon ? FontWeight.w600 : FontWeight.w400,
              color: color,
              letterSpacing: -0.1,
            ),
          ),
        ],
      ),
    );

    if (selectedReplica) {
      return content;
    }
    return Semantics(
      label: item.label,
      selected: isSemanticallySelected,
      button: true,
      onTap: onTap,
      child: content,
    );
  }
}
