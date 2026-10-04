import 'package:flutter/material.dart';

import '../../theme/tokens/ke_tokens.dart';
import '../buttons/ke_icon_button.dart';

/// Edge-to-edge top app bar on the page color, matching the tab pages'
/// `KeLargeTitleHeader`. Content scrolled under it is simply hidden.
class KeAppBar extends StatelessWidget implements PreferredSizeWidget {
  const KeAppBar({
    super.key,
    required this.title,
    this.subtitle,
    this.leading,
    this.automaticallyImplyLeading = true,
    this.actions = const [],
    this.titleWidget,
    this.onTitleTap,
  });

  final String title;
  final String? subtitle;
  final Widget? leading;
  final bool automaticallyImplyLeading;
  final List<Widget> actions;
  final Widget? titleWidget;
  final VoidCallback? onTitleTap;

  @override
  Size get preferredSize => const Size.fromHeight(52.0);

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final topInset = MediaQuery.viewPaddingOf(context).top;
    final canPop = ModalRoute.of(context)?.canPop ?? false;

    Widget? resolvedLeading = leading;
    if (resolvedLeading == null && automaticallyImplyLeading && canPop) {
      resolvedLeading = KeIconButton(
        icon: Icons.chevron_left,
        size: 24,
        tooltip: MaterialLocalizations.of(context).backButtonTooltip,
        onPressed: () => Navigator.maybePop(context),
      );
    }

    Widget titleArea =
        titleWidget ??
        Column(
          mainAxisSize: MainAxisSize.min,
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Text(
              title,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: tokens.typography.headline.copyWith(
                color: tokens.colors.textPrimary,
              ),
            ),
            if (subtitle != null && subtitle!.isNotEmpty)
              Text(
                subtitle!,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: tokens.typography.caption.copyWith(
                  color: tokens.colors.textSecondary,
                ),
              ),
          ],
        );

    if (onTitleTap != null) {
      titleArea = GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onTitleTap,
        child: titleArea,
      );
    }

    return SizedBox(
      height: topInset + tokens.sizes.navHeight,
      child: ColoredBox(
        color: tokens.colors.page,
        child: Padding(
          padding: EdgeInsets.only(
            top: topInset,
            left: tokens.spacing.sm,
            right: tokens.spacing.sm,
          ),
          child: SizedBox(
            height: tokens.sizes.navHeight,
            child: NavigationToolbar(
              leading: resolvedLeading == null
                  ? null
                  : SizedBox(
                      width: tokens.sizes.tapTarget,
                      height: tokens.sizes.tapTarget,
                      child: Center(child: resolvedLeading),
                    ),
              middle: titleArea,
              trailing: Row(mainAxisSize: MainAxisSize.min, children: actions),
              centerMiddle: true,
            ),
          ),
        ),
      ),
    );
  }
}
