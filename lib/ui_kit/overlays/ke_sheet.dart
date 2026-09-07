import 'package:flutter/material.dart';

import '../../theme/kevera_theme.dart';

Future<T?> showKeSheet<T>({
  required BuildContext context,
  required WidgetBuilder builder,
}) => showModalBottomSheet<T>(
  context: context,
  isScrollControlled: true,
  useSafeArea: true,
  showDragHandle: false,
  backgroundColor: Colors.transparent,
  builder: (context) {
    final tokens = context.keTokens;
    return Padding(
      padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
      child: ConstrainedBox(
        constraints: BoxConstraints(
          maxHeight:
              (MediaQuery.sizeOf(context).height -
                  MediaQuery.viewInsetsOf(context).bottom) *
              0.9,
        ),
        child: KeGlassSurface(
          role: KeGlassRole.sheet,
          child: ClipRRect(
            borderRadius: BorderRadius.vertical(
              top: Radius.circular(tokens.radii.sheet),
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Padding(
                  padding: EdgeInsets.all(tokens.spacing.md),
                  child: Container(
                    width: tokens.sizes.sheetHandleWidth,
                    height: tokens.sizes.sheetHandleHeight,
                    decoration: BoxDecoration(
                      color: tokens.colors.textTertiary,
                      borderRadius: BorderRadius.circular(tokens.radii.full),
                    ),
                  ),
                ),
                Flexible(
                  child: MediaQuery.removeViewInsets(
                    context: context,
                    removeBottom: true,
                    child: SafeArea(
                      top: false,
                      child: Builder(builder: builder),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  },
);
