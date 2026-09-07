import 'package:flutter/cupertino.dart';

import '../../theme/glass/ke_glass_surface.dart';
import '../buttons/ke_button.dart';

export 'package:flutter/cupertino.dart'
    show cupertinoTextSelectionHandleControls;

/// Flutter supplies available editing actions; Cupertino positions and pages them.
class KeSelectionToolbar extends StatelessWidget {
  const KeSelectionToolbar({
    super.key,
    required this.anchors,
    required this.items,
  });

  final TextSelectionToolbarAnchors anchors;
  final List<ContextMenuButtonItem> items;

  // Material editors otherwise choose the Android loupe independently of handles.
  static final magnifierConfiguration = TextMagnifierConfiguration(
    shouldDisplayHandlesInMagnifier: true,
    magnifierBuilder: (context, controller, magnifierInfo) =>
        CupertinoTextMagnifier(
          controller: controller,
          magnifierInfo: magnifierInfo,
        ),
  );

  static Widget editable(BuildContext context, EditableTextState state) =>
      KeSelectionToolbar(
        anchors: state.contextMenuAnchors,
        items: state.contextMenuButtonItems,
      );

  static Widget region(BuildContext context, SelectableRegionState state) =>
      KeSelectionToolbar(
        anchors: state.contextMenuAnchors,
        items: state.contextMenuButtonItems,
      );

  @override
  Widget build(BuildContext context) {
    if (items.isEmpty) return const SizedBox.shrink();
    return CupertinoTextSelectionToolbar(
      anchorAbove: anchors.primaryAnchor,
      anchorBelow: anchors.secondaryAnchor ?? anchors.primaryAnchor,
      toolbarBuilder: (context, above, below, child) =>
          KeGlassSurface(role: KeGlassRole.contextMenu, child: child),
      children: [
        for (final item in items)
          KeButton(
            label: CupertinoTextSelectionToolbarButton.getButtonLabel(
              context,
              item,
            ),
            role: KeButtonRole.plain,
            onPressed: item.onPressed,
          ),
      ],
    );
  }
}
