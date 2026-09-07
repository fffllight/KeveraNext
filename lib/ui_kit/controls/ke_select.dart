import '../buttons/ke_button.dart';
import '../cards/ke_list_row.dart';

import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../l10n/l10n.dart';
import '../../theme/kevera_theme.dart';
import '../forms/ke_text_field.dart';
import '../overlays/ke_sheet.dart';

class KeSelectItem<T> {
  const KeSelectItem({required this.value, required this.label});
  final T? value;
  final String label;
}

/// Controlled selection: small sets open at the control; larger sets are
/// searchable. Returning an item keeps a null selection distinct from dismissal.
class KeSelect<T> extends StatelessWidget {
  const KeSelect({
    super.key,
    required this.value,
    required this.items,
    required this.onChanged,
    this.label,
    this.isExpanded = false,
  });

  final T? value;
  final List<KeSelectItem<T>> items;
  final ValueChanged<T?>? onChanged;
  final String? label;
  final bool isExpanded;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final selected = items.where((item) => item.value == value).firstOrNull;
    final enabled = onChanged != null && items.isNotEmpty;
    return MenuAnchor(
      style: MenuStyle(
        backgroundColor: const WidgetStatePropertyAll(Colors.transparent),
        surfaceTintColor: const WidgetStatePropertyAll(Colors.transparent),
        elevation: const WidgetStatePropertyAll(0),
        padding: const WidgetStatePropertyAll(EdgeInsets.zero),
        maximumSize: WidgetStatePropertyAll(
          Size(
            math.min(320, MediaQuery.sizeOf(context).width - 32),
            MediaQuery.sizeOf(context).height * 0.6,
          ),
        ),
      ),
      menuChildren: items.length > 6
          ? const []
          : [
              KeGlassSurface(
                role: KeGlassRole.contextMenu,
                child: SizedBox(
                  width: math.min(320, MediaQuery.sizeOf(context).width - 32),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      for (final item in items)
                        MenuItemButton(
                          onPressed: () => onChanged?.call(item.value),
                          trailingIcon: item.value == value
                              ? Icon(
                                  Icons.check,
                                  color: tokens.colors.accent,
                                  size: 20,
                                )
                              : null,
                          child: Text(item.label, softWrap: true),
                        ),
                    ],
                  ),
                ),
              ),
            ],
      builder: (context, controller, _) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (label != null)
            Padding(
              padding: EdgeInsets.only(
                left: tokens.spacing.xs,
                bottom: tokens.spacing.sm,
              ),
              child: Text(
                label!,
                style: tokens.typography.subheadline.copyWith(
                  color: tokens.colors.textSecondary,
                ),
              ),
            ),
          ConstrainedBox(
            constraints: BoxConstraints(
              maxWidth: isExpanded
                  ? double.infinity
                  : math.min(240, MediaQuery.sizeOf(context).width * 0.45),
            ),
            child: Semantics(
              label: label,
              child: KeButton.content(
                onPressed: !enabled
                    ? null
                    : () async {
                        if (items.length <= 6) {
                          controller.isOpen
                              ? controller.close()
                              : controller.open();
                          return;
                        }
                        final picked = await showKeSheet<KeSelectItem<T>>(
                          context: context,
                          builder: (_) => _SelectSheet<T>(
                            items: items,
                            value: value,
                            label: label,
                          ),
                        );
                        if (picked != null && context.mounted) {
                          onChanged?.call(picked.value);
                        }
                      },
                role: KeButtonRole.plain,
                minWidth: 0,
                minHeight: tokens.sizes.tapTarget,
                foregroundColor: tokens.colors.textPrimary,
                backgroundColor: tokens.colors.surfaceElevated,
                padding: EdgeInsets.symmetric(
                  horizontal: tokens.spacing.md,
                  vertical: tokens.spacing.sm,
                ),
                child: Row(
                  mainAxisSize: isExpanded
                      ? MainAxisSize.max
                      : MainAxisSize.min,
                  children: [
                    Flexible(
                      fit: isExpanded ? FlexFit.tight : FlexFit.loose,
                      child: Text(
                        selected?.label ?? label ?? context.l10n.unspecified,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: tokens.typography.body,
                      ),
                    ),
                    SizedBox(width: tokens.spacing.sm),
                    const Icon(Icons.unfold_more, size: 18),
                  ],
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _SelectSheet<T> extends StatefulWidget {
  const _SelectSheet({required this.items, required this.value, this.label});
  final List<KeSelectItem<T>> items;
  final T? value;
  final String? label;

  @override
  State<_SelectSheet<T>> createState() => _SelectSheetState<T>();
}

class _SelectSheetState<T> extends State<_SelectSheet<T>> {
  String _query = '';

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final filtered = widget.items
        .where(
          (item) => item.label.toLowerCase().contains(_query.toLowerCase()),
        )
        .toList();
    return Padding(
      padding: EdgeInsets.symmetric(horizontal: tokens.spacing.lg),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (widget.label != null) ...[
            Text(
              widget.label!,
              style: tokens.typography.headline.copyWith(
                color: tokens.colors.textPrimary,
              ),
            ),
            SizedBox(height: tokens.spacing.md),
          ],
          KeTextField(
            hintText: context.l10n.search,
            prefixIcon: const Icon(Icons.search),
            onChanged: (value) => setState(() => _query = value),
          ),
          SizedBox(height: tokens.spacing.sm),
          Flexible(
            child: ClipRRect(
              borderRadius: BorderRadius.circular(tokens.radii.group),
              child: ColoredBox(
                color: tokens.colors.surface,
                child: filtered.isEmpty
                    ? Padding(
                        padding: EdgeInsets.all(tokens.spacing.xl),
                        child: Text(context.l10n.noMatchingOptions),
                      )
                    : ListView.builder(
                        shrinkWrap: true,
                        itemCount: filtered.length,
                        itemBuilder: (context, index) {
                          final item = filtered[index];
                          return KeListRow(
                            trailing: item.value == widget.value
                                ? Icon(Icons.check, color: tokens.colors.accent)
                                : null,
                            onTap: () => Navigator.pop(context, item),
                            titleWidget: Text(item.label),
                            showChevron: false,
                          );
                        },
                      ),
              ),
            ),
          ),
          SizedBox(height: tokens.spacing.lg),
        ],
      ),
    );
  }
}
