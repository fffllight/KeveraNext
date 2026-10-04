import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/display_activity.dart';
import 'package:kevera_next/theme/ke_surface.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class RetainedAsset {
  const RetainedAsset({required this.assetId, required this.displayPath});

  final String assetId;
  final String displayPath;
}

class ChatComposer extends StatelessWidget {
  const ChatComposer({
    required this.composer,
    required this.composerFocus,
    required this.isEditing,
    required this.isGenerating,
    required this.isLoading,
    required this.retainedAssets,
    required this.pendingImagePaths,
    required this.onPickImages,
    required this.onCancelEdit,
    required this.onSaveEditOnly,
    required this.onSaveEditAndRegenerate,
    required this.onSendMessage,
    required this.onCancelGeneration,
    required this.onRemoveRetainedAsset,
    required this.onRemovePendingImage,
    this.onMenuVisibilityChanged,
    this.onImpersonate,
    super.key,
  });

  final TextEditingController composer;
  final FocusNode composerFocus;
  final bool isEditing;
  final bool isGenerating;
  final bool isLoading;
  final List<RetainedAsset> retainedAssets;
  final List<String> pendingImagePaths;
  final VoidCallback onPickImages;
  final VoidCallback onCancelEdit;
  final VoidCallback onSaveEditOnly;
  final VoidCallback onSaveEditAndRegenerate;
  final VoidCallback onSendMessage;
  final VoidCallback onCancelGeneration;
  final VoidCallback? onImpersonate;
  final ValueChanged<int> onRemoveRetainedAsset;
  final ValueChanged<int> onRemovePendingImage;

  /// Reports the actions menu state so the page can let the menu consume the
  /// back gesture instead of leaving the chat.
  final ValueChanged<bool>? onMenuVisibilityChanged;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return Row(
      crossAxisAlignment: CrossAxisAlignment.end,
      children: [
        KeSurface(
          role: KeSurfaceRole.shortInteractionControls,
          borderRadius: BorderRadius.circular(27),
          child: SizedBox(
            width: 54,
            height: 54,
            child: _ComposerMenu(
              enabled: !isGenerating && !isLoading,
              onPickImages: onPickImages,
              onImpersonate: isEditing ? null : onImpersonate,
              onVisibilityChanged: onMenuVisibilityChanged,
            ),
          ),
        ),
        const SizedBox(width: 10),
        Expanded(
          child: KeSurface(
            role: KeSurfaceRole.composer,
            borderRadius: BorderRadius.circular(28),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (isEditing)
                  Container(
                    padding: EdgeInsets.symmetric(
                      horizontal: tokens.spacing.md,
                      vertical: tokens.spacing.xs,
                    ),
                    child: Wrap(
                      alignment: WrapAlignment.spaceBetween,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      spacing: 8,
                      runSpacing: 6,
                      children: [
                        Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(
                              Icons.edit_outlined,
                              size: 16,
                              color: colors.accent,
                            ),
                            const SizedBox(width: 6),
                            Text(
                              context.l10n.editingMessage,
                              style: tokens.typography.caption.copyWith(
                                fontWeight: FontWeight.bold,
                                color: colors.textPrimary,
                              ),
                            ),
                          ],
                        ),
                        Wrap(
                          spacing: 8,
                          runSpacing: 6,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          children: [
                            KeButton(
                              onPressed: isGenerating ? null : onCancelEdit,
                              role: KeButtonRole.plain,
                              label: context.l10n.cancel,
                              foregroundColor: colors.textSecondary,
                              minWidth: 48,
                              minHeight: 48,
                            ),
                            KeButton(
                              onPressed: isGenerating ? null : onSaveEditOnly,
                              role: KeButtonRole.plain,
                              label: context.l10n.saveOnly,
                              foregroundColor: colors.accent,
                              minWidth: 48,
                              minHeight: 48,
                            ),
                            Tooltip(
                              message: context.l10n.saveAndRegenerate,
                              child: KeButton(
                                onPressed: isGenerating
                                    ? null
                                    : onSaveEditAndRegenerate,
                                role: KeButtonRole.primary,
                                label: context.l10n.saveAndRegenerate,
                                minWidth: 48,
                                minHeight: 48,
                                foregroundColor: colors.onAccent,
                              ),
                            ),
                          ],
                        ),
                      ],
                    ),
                  ),
                AnimatedSize(
                  duration: tokens.motion.durationFast,
                  curve: Curves.easeOutCubic,
                  child:
                      (retainedAssets.isNotEmpty ||
                          pendingImagePaths.isNotEmpty)
                      ? Container(
                          height: 76,
                          padding: EdgeInsets.symmetric(
                            horizontal: tokens.spacing.md,
                            vertical: tokens.spacing.xs,
                          ),
                          child: ListView(
                            scrollDirection: Axis.horizontal,
                            children: [
                              for (
                                int i = 0;
                                i < retainedAssets.length;
                                i++
                              ) ...[
                                _buildThumbnail(
                                  context: context,
                                  file: File(retainedAssets[i].displayPath),
                                  onRemove: () => onRemoveRetainedAsset(i),
                                ),
                                SizedBox(width: tokens.spacing.sm),
                              ],
                              for (
                                int i = 0;
                                i < pendingImagePaths.length;
                                i++
                              ) ...[
                                _buildThumbnail(
                                  context: context,
                                  file: File(pendingImagePaths[i]),
                                  onRemove: () => onRemovePendingImage(i),
                                ),
                                SizedBox(width: tokens.spacing.sm),
                              ],
                            ],
                          ),
                        )
                      : const SizedBox.shrink(),
                ).withDisplayTransition(
                  value:
                      (retainedAssets.isNotEmpty ||
                      pendingImagePaths.isNotEmpty),
                  duration: tokens.motion.durationFast,
                ),
                Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 7,
                    vertical: 3,
                  ),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.end,
                    children: [
                      Expanded(
                        child: Padding(
                          padding: EdgeInsets.symmetric(
                            horizontal: tokens.spacing.xs,
                            vertical: 2,
                          ),
                          child: TextField(
                            selectionControls:
                                cupertinoTextSelectionHandleControls,
                            contextMenuBuilder: KeSelectionToolbar.editable,
                            magnifierConfiguration:
                                KeSelectionToolbar.magnifierConfiguration,

                            controller: composer,
                            focusNode: composerFocus,
                            enabled: !isLoading,
                            minLines: 1,
                            maxLines: 5,
                            textInputAction: TextInputAction.newline,
                            style: tokens.typography.body.copyWith(
                              color: colors.textPrimary,
                            ),
                            decoration: InputDecoration(
                              hintText: isEditing
                                  ? context.l10n.editMessageHint
                                  : context.l10n.messageHint,
                              hintStyle: tokens.typography.body.copyWith(
                                color: colors.textTertiary,
                              ),
                              border: InputBorder.none,
                              filled: false,
                              enabledBorder: InputBorder.none,
                              focusedBorder: InputBorder.none,
                              disabledBorder: InputBorder.none,
                              isDense: true,
                              contentPadding: const EdgeInsets.symmetric(
                                vertical: 10,
                              ),
                            ),
                          ),
                        ),
                      ),
                      if (!isEditing || isGenerating) ...[
                        KeIconButton(
                          tooltip: isGenerating
                              ? context.l10n.stop
                              : context.l10n.send,
                          onPressed: isGenerating
                              ? () {
                                  onCancelGeneration();
                                }
                              : () {
                                  onSendMessage();
                                },
                          icon: isGenerating ? Icons.stop : Icons.arrow_upward,
                          size: 20,
                          backgroundColor: isGenerating
                              ? colors.danger
                              : colors.accent,
                          color: isGenerating
                              ? colors.onDanger
                              : colors.onAccent,
                          extent: 48,
                        ),
                      ],
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildThumbnail({
    required BuildContext context,
    required File file,
    required VoidCallback onRemove,
  }) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return Stack(
      clipBehavior: Clip.none,
      children: [
        ClipRRect(
          borderRadius: BorderRadius.circular(tokens.radii.control),
          child: Image.file(
            file,
            width: 64,
            height: 64,
            // A thumbnail, not a full-resolution camera decode. The 2x width
            // keeps the cover crop sharp for landscape photos.
            cacheWidth: (64 * 2 * MediaQuery.devicePixelRatioOf(context))
                .round(),
            fit: BoxFit.cover,
            errorBuilder: (_, _, _) => Container(
              width: 64,
              height: 64,
              color: colors.surfaceElevated,
              child: Icon(
                Icons.broken_image,
                size: 24,
                color: colors.textTertiary,
              ),
            ),
          ),
        ),
        Positioned(
          top: -4,
          right: -4,
          child: GestureDetector(
            onTap: onRemove,
            child: Container(
              decoration: BoxDecoration(
                color: colors.surface,
                shape: BoxShape.circle,
                border: Border.all(color: colors.separator, width: 0.5),
              ),
              padding: const EdgeInsets.all(2),
              child: Icon(Icons.close, size: 14, color: colors.textPrimary),
            ),
          ),
        ),
      ],
    );
  }
}

class _ComposerMenu extends StatefulWidget {
  const _ComposerMenu({
    required this.enabled,
    required this.onPickImages,
    required this.onImpersonate,
    this.onVisibilityChanged,
  });

  final bool enabled;
  final VoidCallback onPickImages;
  final VoidCallback? onImpersonate;
  final ValueChanged<bool>? onVisibilityChanged;

  @override
  State<_ComposerMenu> createState() => _ComposerMenuState();
}

class _ComposerMenuState extends State<_ComposerMenu> {
  final _menu = MenuController();

  @override
  void didUpdateWidget(_ComposerMenu oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!widget.enabled && _menu.isOpen) _menu.close();
  }

  @override
  void dispose() {
    widget.onVisibilityChanged?.call(false);
    super.dispose();
  }

  void _run(VoidCallback action) {
    _menu.close();
    action();
  }

  @override
  Widget build(BuildContext context) {
    final colors = context.keTokens.colors;
    return PopScope(
      canPop: !_menu.isOpen,
      onPopInvokedWithResult: (didPop, result) {
        if (!didPop) _menu.close();
      },
      child: RawMenuAnchor(
        onOpen: () {
          widget.onVisibilityChanged?.call(true);
          setState(() {});
        },
        onClose: () {
          widget.onVisibilityChanged?.call(false);
          setState(() {});
        },
        controller: _menu,
        consumeOutsideTaps: true,
        overlayBuilder: (context, info) => Positioned(
          left: info.anchorRect.left,
          bottom: info.overlaySize.height - info.anchorRect.top + 8,
          child: TapRegion(
            groupId: info.tapRegionGroupId,
            onTapOutside: (_) => _menu.close(),
            child: ConstrainedBox(
              constraints: BoxConstraints(
                maxWidth: (info.overlaySize.width - info.anchorRect.left - 14)
                    .clamp(0, 280),
                maxHeight:
                    (info.anchorRect.top -
                            MediaQuery.paddingOf(context).top -
                            16)
                        .clamp(0, double.infinity),
              ),
              child: KeSurface(
                role: KeSurfaceRole.popover,
                child: SingleChildScrollView(
                  padding: const EdgeInsets.all(8),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      KeButton.content(
                        onPressed: () => _run(widget.onPickImages),
                        role: KeButtonRole.plain,
                        child: Row(
                          children: [
                            Icon(Icons.add_photo_alternate_outlined, size: 20),
                            SizedBox(width: 12),
                            Expanded(child: Text(context.l10n.attachImages)),
                          ],
                        ),
                      ),
                      if (widget.onImpersonate case final action?)
                        KeButton.content(
                          onPressed: () => _run(action),
                          role: KeButtonRole.plain,
                          child: Row(
                            children: [
                              Icon(Icons.auto_fix_high_outlined, size: 20),
                              SizedBox(width: 12),
                              Expanded(
                                child: Text(context.l10n.draftNextMessage),
                              ),
                            ],
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
        builder: (context, controller, child) => KeIconButton(
          tooltip: context.l10n.moreActions,
          onPressed: !widget.enabled
              ? null
              : () {
                  controller.isOpen ? controller.close() : controller.open();
                },
          icon: Icons.add,
          color: widget.enabled ? colors.accent : colors.textTertiary,
        ),
      ),
    );
  }
}
