import '../buttons/ke_icon_button.dart';

import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../theme/kevera_theme.dart';

class KeMenuItem<T> {
  const KeMenuItem({required this.value, required this.child});
  final T value;
  final Widget child;
}

/// An anchored action menu using Flutter's focus, dismissal and positioning.
class KeMenuButton<T> extends StatelessWidget {
  const KeMenuButton({
    super.key,
    required this.itemBuilder,
    this.onSelected,
    this.tooltip,
    this.icon = const Icon(Icons.more_horiz),
    this.enabled = true,
  });

  final List<KeMenuItem<T>> Function(BuildContext) itemBuilder;
  final ValueChanged<T>? onSelected;
  final String? tooltip;
  final Widget icon;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final width = math.min(288.0, MediaQuery.sizeOf(context).width - 32);
    return MenuAnchor(
      style: MenuStyle(
        backgroundColor: const WidgetStatePropertyAll(Colors.transparent),
        surfaceTintColor: const WidgetStatePropertyAll(Colors.transparent),
        elevation: const WidgetStatePropertyAll(0),
        padding: const WidgetStatePropertyAll(EdgeInsets.zero),
        maximumSize: WidgetStatePropertyAll(
          Size(width, MediaQuery.sizeOf(context).height * 0.75),
        ),
      ),
      builder: (context, controller, _) => KeIconButton.content(
        tooltip: tooltip ?? MaterialLocalizations.of(context).showMenuTooltip,
        onPressed: !enabled
            ? null
            : () {
                controller.isOpen ? controller.close() : controller.open();
              },
        child: icon,
      ),
      menuChildren: [
        KeGlassSurface(
          role: KeGlassRole.contextMenu,
          child: SizedBox(
            width: width,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (final item in itemBuilder(context))
                  MenuItemButton(
                    onPressed: () => onSelected?.call(item.value),
                    child: SizedBox(
                      width: width - tokens.spacing.lg * 2,
                      child: item.child,
                    ),
                  ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}
