import 'package:flutter/material.dart';

import '../../theme/kevera_theme.dart';
import 'ke_activity_indicator.dart';

/// Keeps Flutter's refresh gesture/async lifecycle without its Material spinner.
class KeRefresh extends StatefulWidget {
  const KeRefresh({
    super.key,
    required this.onRefresh,
    required this.child,
    this.topInset = 0,
  });
  final Future<void> Function() onRefresh;
  final Widget child;
  final double topInset;

  @override
  State<KeRefresh> createState() => _KeRefreshState();
}

class _KeRefreshState extends State<KeRefresh> {
  RefreshIndicatorStatus? _status;

  @override
  Widget build(BuildContext context) => Stack(
    children: [
      RefreshIndicator.noSpinner(
        onRefresh: widget.onRefresh,
        onStatusChange: (status) {
          if (mounted) setState(() => _status = status);
        },
        child: widget.child,
      ),
      if (_status != null &&
          _status != RefreshIndicatorStatus.done &&
          _status != RefreshIndicatorStatus.canceled)
        Positioned(
          top: widget.topInset + context.keTokens.spacing.md,
          left: 0,
          right: 0,
          child: IgnorePointer(
            child: Center(
              child: KeGlassSurface(
                role: KeGlassRole.shortInteractionControls,
                borderRadius: BorderRadius.circular(
                  context.keTokens.radii.full,
                ),
                child: Padding(
                  padding: EdgeInsets.all(context.keTokens.spacing.sm),
                  child: const KeActivityIndicator(),
                ),
              ),
            ),
          ),
        ),
    ],
  );
}
