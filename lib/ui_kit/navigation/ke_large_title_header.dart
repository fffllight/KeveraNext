import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../theme/ke_surface.dart';
import '../../theme/tokens/ke_tokens.dart';
import '../buttons/ke_icon_button.dart';

/// Pinned large-title header for top-level tab pages. Sits on the page color
/// and collapses the title as content scrolls underneath.
class KeLargeTitleHeader extends StatelessWidget {
  const KeLargeTitleHeader({
    super.key,
    required this.title,
    this.subtitle,
    this.actions = const [],
  });

  final String title;

  /// Reserves a caption line under the title whenever non-null, so an empty
  /// string keeps the header height stable while the real value loads.
  final String? subtitle;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final media = MediaQuery.of(context);
    return SliverPersistentHeader(
      pinned: true,
      delegate: _LargeTitleDelegate(
        title: title,
        subtitle: subtitle,
        actions: actions,
        topInset: media.viewPadding.top,
        textScaler: media.textScaler,
      ),
    );
  }
}

/// Round floating action button for [KeLargeTitleHeader.actions].
class KeLargeTitleAction extends StatelessWidget {
  KeLargeTitleAction({
    super.key,
    required IconData icon,
    required String tooltip,
    required VoidCallback onPressed,
  }) : child = KeIconButton(
         tooltip: tooltip,
         onPressed: onPressed,
         extent: 48,
         icon: icon,
         size: 20,
       );

  /// Wraps an arbitrary control, e.g. a `KeMenuButton`, in the same surface.
  const KeLargeTitleAction.custom({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return KeSurface(
      role: KeSurfaceRole.shortInteractionControls,
      borderRadius: BorderRadius.circular(24),
      child: SizedBox.square(dimension: 48, child: Center(child: child)),
    );
  }
}

class _LargeTitleDelegate extends SliverPersistentHeaderDelegate {
  _LargeTitleDelegate({
    required this.title,
    required this.subtitle,
    required this.actions,
    required this.topInset,
    required this.textScaler,
  });

  final String title;
  final String? subtitle;
  final List<Widget> actions;
  final double topInset;
  final TextScaler textScaler;

  @override
  double get minExtent =>
      topInset + math.max(64, textScaler.scale(18) * 1.3 + 16);

  @override
  double get maxExtent =>
      minExtent +
      textScaler.scale(31) * 1.2 +
      (subtitle == null ? 0 : textScaler.scale(11) * 1.3);

  @override
  Widget build(
    BuildContext context,
    double shrinkOffset,
    bool overlapsContent,
  ) {
    final tokens = context.keTokens;
    final progress = (shrinkOffset / (maxExtent - minExtent)).clamp(0.0, 1.0);
    return ColoredBox(
      color: tokens.colors.page,
      child: Padding(
        padding: EdgeInsets.fromLTRB(20, topInset + 8, 16, 8),
        child: Row(
          children: [
            Expanded(
              child: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: tokens.typography.title.copyWith(
                      fontSize: 31 - 13 * progress,
                      height: 1.2,
                      fontWeight: FontWeight.w700,
                      color: tokens.colors.textPrimary,
                    ),
                  ),
                  if (subtitle != null)
                    ClipRect(
                      child: Align(
                        alignment: Alignment.centerLeft,
                        heightFactor: 1 - progress,
                        child: Opacity(
                          opacity: 1 - progress,
                          child: Padding(
                            padding: const EdgeInsets.only(top: 7),
                            child: Text(
                              subtitle!,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: tokens.typography.caption.copyWith(
                                fontSize: 11,
                                height: 1.3,
                                color: tokens.colors.textTertiary,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ),
            for (final (i, action) in actions.indexed) ...[
              SizedBox(width: i == 0 ? 12 : 8),
              action,
            ],
          ],
        ),
      ),
    );
  }

  @override
  bool shouldRebuild(covariant _LargeTitleDelegate oldDelegate) =>
      title != oldDelegate.title ||
      subtitle != oldDelegate.subtitle ||
      topInset != oldDelegate.topInset ||
      textScaler != oldDelegate.textScaler ||
      !identical(actions, oldDelegate.actions);
}
