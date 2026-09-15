import 'package:kevera_next/platform/display_activity.dart';
import 'package:flutter/material.dart';

import '../buttons/ke_pressable.dart';

import '../../theme/tokens/ke_tokens.dart';

class KeSegment<T> {
  const KeSegment({required this.value, required this.label, this.icon});
  final T value;
  final String label;
  final IconData? icon;
}

/// Spring-animated segmented control pill.
class KeSegmentedControl<T> extends StatelessWidget {
  const KeSegmentedControl({
    super.key,
    required this.segments,
    required this.selected,
    required this.onChanged,
  }) : assert(segments.length >= 2);

  final List<KeSegment<T>> segments;
  final T selected;
  final ValueChanged<T> onChanged;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isDark = colors.isDark;

    final selectedIndex = segments.indexWhere((s) => s.value == selected);

    return Container(
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(
        color: colors.surfaceElevated,
        borderRadius: BorderRadius.circular(tokens.radii.control),
      ),
      child: LayoutBuilder(
        builder: (context, constraints) {
          final count = segments.length;
          final itemWidth = constraints.maxWidth / count;

          return Stack(
            children: [
              AnimatedPositioned(
                duration: tokens.motion.durationFast,
                curve: Curves.easeOutCubic,
                left: (selectedIndex >= 0 ? selectedIndex : 0) * itemWidth,
                top: 0,
                bottom: 0,
                width: itemWidth,
                child: Container(
                  decoration: BoxDecoration(
                    color: colors.surface,
                    borderRadius: BorderRadius.circular(
                      tokens.radii.control - 3,
                    ),
                    boxShadow: [
                      BoxShadow(
                        color: isDark
                            ? const Color(0x33000000)
                            : const Color(0x14000000),
                        blurRadius: 4,
                        offset: const Offset(0, 1),
                      ),
                    ],
                  ),
                ),
              ).withDisplayTransition(
                value: (selectedIndex, itemWidth),
                duration: tokens.motion.durationFast,
              ),
              Row(
                children: [
                  for (final segment in segments)
                    Expanded(
                      child: Semantics(
                        selected: segment.value == selected,
                        inMutuallyExclusiveGroup: true,
                        child: KePressable(
                          onPressed: () {
                            if (segment.value != selected) {
                              onChanged(segment.value);
                            }
                          },
                          child: ConstrainedBox(
                            constraints: BoxConstraints(
                              minHeight: tokens.sizes.tapTarget,
                            ),
                            child: Padding(
                              padding: EdgeInsets.symmetric(
                                vertical: tokens.spacing.sm,
                              ),
                              child: Center(
                                heightFactor: 1,
                                child: Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    if (segment.icon != null) ...[
                                      Icon(
                                        segment.icon,
                                        size: 16,
                                        color: segment.value == selected
                                            ? colors.textPrimary
                                            : colors.textSecondary,
                                      ),
                                      SizedBox(width: tokens.spacing.xs),
                                    ],
                                    Flexible(
                                      child: Text(
                                        segment.label,
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: tokens.typography.subheadline
                                            .copyWith(
                                              color: segment.value == selected
                                                  ? colors.textPrimary
                                                  : colors.textSecondary,
                                              fontWeight:
                                                  segment.value == selected
                                                  ? FontWeight.w600
                                                  : FontWeight.w400,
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
                ],
              ),
            ],
          );
        },
      ),
    );
  }
}
