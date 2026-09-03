import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/theme/glass/ke_glass_surface.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';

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
    this.onImpersonate,
    this.onShowProfile,
    this.onShowPromptPreview,
    this.onExportConversation,
    this.onShowProviderSettings,
    this.onShowMcpSettings,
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
  final VoidCallback? onShowProfile;
  final VoidCallback? onShowPromptPreview;
  final VoidCallback? onExportConversation;
  final VoidCallback? onShowProviderSettings;
  final VoidCallback? onShowMcpSettings;
  final ValueChanged<int> onRemoveRetainedAsset;
  final ValueChanged<int> onRemovePendingImage;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return Padding(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.md,
        tokens.spacing.xs,
        tokens.spacing.md,
        MediaQuery.viewPaddingOf(context).bottom + tokens.spacing.xs,
      ),
      child: KeGlassSurface(
        role: KeGlassRole.composer,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (isEditing)
              Container(
                padding: EdgeInsets.symmetric(
                  horizontal: tokens.spacing.lg,
                  vertical: tokens.spacing.xs,
                ),
                color: colors.surfaceElevated,
                child: Row(
                  children: [
                    Icon(Icons.edit_outlined, size: 16, color: colors.accent),
                    SizedBox(width: tokens.spacing.sm),
                    Expanded(
                      child: Text(
                        'Editing message',
                        style: tokens.typography.caption.copyWith(
                          fontWeight: FontWeight.bold,
                          color: colors.textPrimary,
                        ),
                      ),
                    ),
                    TextButton(
                      style: TextButton.styleFrom(
                        visualDensity: VisualDensity.compact,
                        padding: EdgeInsets.symmetric(
                          horizontal: tokens.spacing.sm,
                        ),
                      ),
                      onPressed: isGenerating ? null : onCancelEdit,
                      child: Text(
                        'Cancel',
                        style: TextStyle(color: colors.textSecondary),
                      ),
                    ),
                    if (!isGenerating)
                      TextButton(
                        style: TextButton.styleFrom(
                          visualDensity: VisualDensity.compact,
                          padding: EdgeInsets.symmetric(
                            horizontal: tokens.spacing.sm,
                          ),
                        ),
                        onPressed: onSaveEditOnly,
                        child: Text(
                          'Save only',
                          style: TextStyle(color: colors.accent),
                        ),
                      ),
                  ],
                ),
              ),
            AnimatedSize(
              duration: tokens.motion.durationFast,
              curve: Curves.easeOutCubic,
              child: (retainedAssets.isNotEmpty || pendingImagePaths.isNotEmpty)
                  ? Container(
                      height: 76,
                      padding: EdgeInsets.symmetric(
                        horizontal: tokens.spacing.md,
                        vertical: tokens.spacing.xs,
                      ),
                      child: ListView(
                        scrollDirection: Axis.horizontal,
                        children: [
                          for (int i = 0; i < retainedAssets.length; i++) ...[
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
            ),
            Padding(
              padding: EdgeInsets.fromLTRB(
                tokens.spacing.md,
                tokens.spacing.xs,
                tokens.spacing.md,
                tokens.spacing.sm,
              ),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.end,
                children: [
                  PopupMenuButton<String>(
                    tooltip: 'More actions',
                    icon: Icon(
                      Icons.add,
                      color: (isGenerating || isLoading)
                          ? colors.textTertiary
                          : colors.accent,
                    ),
                    enabled: !isGenerating && !isLoading,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(tokens.radii.card),
                    ),
                    onSelected: (value) {
                      switch (value) {
                        case '__attach_images__':
                          onPickImages();
                        case '__impersonate__':
                          onImpersonate?.call();
                        case '__profile__':
                          onShowProfile?.call();
                        case '__prompt_preview__':
                          onShowPromptPreview?.call();
                        case '__export__':
                          onExportConversation?.call();
                        case '__provider__':
                          onShowProviderSettings?.call();
                        case '__mcp__':
                          onShowMcpSettings?.call();
                      }
                    },
                    itemBuilder: (context) => [
                      const PopupMenuItem(
                        value: '__attach_images__',
                        child: Row(
                          children: [
                            Icon(Icons.add_photo_alternate_outlined, size: 20),
                            SizedBox(width: 12),
                            Expanded(child: Text('Attach images')),
                          ],
                        ),
                      ),
                      if (!isEditing && onImpersonate != null)
                        const PopupMenuItem(
                          value: '__impersonate__',
                          child: Row(
                            children: [
                              Icon(Icons.auto_fix_high_outlined, size: 20),
                              SizedBox(width: 12),
                              Expanded(child: Text('Draft my next message')),
                            ],
                          ),
                        ),
                      if (onShowProfile != null ||
                          onShowPromptPreview != null ||
                          onExportConversation != null ||
                          onShowProviderSettings != null ||
                          onShowMcpSettings != null)
                        const PopupMenuDivider(),
                      if (onShowProfile != null)
                        const PopupMenuItem(
                          value: '__profile__',
                          child: Row(
                            children: [
                              Icon(Icons.manage_accounts_outlined, size: 20),
                              SizedBox(width: 12),
                              Expanded(child: Text('Conversation profile')),
                            ],
                          ),
                        ),
                      if (onShowPromptPreview != null)
                        const PopupMenuItem(
                          value: '__prompt_preview__',
                          child: Row(
                            children: [
                              Icon(Icons.preview_outlined, size: 20),
                              SizedBox(width: 12),
                              Expanded(child: Text('Prompt preview')),
                            ],
                          ),
                        ),
                      if (onExportConversation != null)
                        const PopupMenuItem(
                          value: '__export__',
                          child: Row(
                            children: [
                              Icon(Icons.ios_share, size: 20),
                              SizedBox(width: 12),
                              Expanded(child: Text('Export')),
                            ],
                          ),
                        ),
                      if (onShowProviderSettings != null)
                        const PopupMenuItem(
                          value: '__provider__',
                          child: Row(
                            children: [
                              Icon(Icons.tune_outlined, size: 20),
                              SizedBox(width: 12),
                              Expanded(child: Text('Provider settings')),
                            ],
                          ),
                        ),
                      if (onShowMcpSettings != null)
                        const PopupMenuItem(
                          value: '__mcp__',
                          child: Row(
                            children: [
                              Icon(Icons.hub_outlined, size: 20),
                              SizedBox(width: 12),
                              Expanded(child: Text('MCP tools')),
                            ],
                          ),
                        ),
                    ],
                  ),
                  SizedBox(width: tokens.spacing.xs),
                  Expanded(
                    child: Container(
                      decoration: BoxDecoration(
                        color: colors.surfaceElevated,
                        borderRadius: BorderRadius.circular(tokens.radii.sheet),
                        border: Border.all(
                          color: colors.separator.withValues(alpha: 0.3),
                          width: 0.5,
                        ),
                      ),
                      padding: EdgeInsets.symmetric(
                        horizontal: tokens.spacing.md,
                        vertical: 2,
                      ),
                      child: ListenableBuilder(
                        listenable: composer,
                        builder: (context, _) {
                          return TextField(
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
                              hintText: isEditing ? 'Edit message…' : 'Message',
                              hintStyle: tokens.typography.body.copyWith(
                                color: colors.textTertiary,
                              ),
                              border: InputBorder.none,
                              isDense: true,
                              contentPadding: const EdgeInsets.symmetric(
                                vertical: 8,
                              ),
                              suffixIcon: composer.text.isNotEmpty
                                  ? IconButton(
                                      icon: const Icon(Icons.cancel, size: 16),
                                      color: colors.textTertiary,
                                      visualDensity: VisualDensity.compact,
                                      padding: EdgeInsets.zero,
                                      tooltip: 'Clear input',
                                      onPressed: () {
                                        composer.clear();
                                        HapticFeedback.selectionClick();
                                      },
                                    )
                                  : null,
                            ),
                          );
                        },
                      ),
                    ),
                  ),
                  SizedBox(width: tokens.spacing.sm),
                  IconButton.filled(
                    tooltip: isGenerating
                        ? 'Stop'
                        : isEditing
                        ? 'Save & Regenerate'
                        : 'Send',
                    style: IconButton.styleFrom(
                      backgroundColor: isGenerating
                          ? colors.danger
                          : colors.accent,
                      foregroundColor: Colors.white,
                    ),
                    onPressed: isGenerating
                        ? () {
                            HapticFeedback.lightImpact();
                            onCancelGeneration();
                          }
                        : isEditing
                        ? () {
                            HapticFeedback.lightImpact();
                            onSaveEditAndRegenerate();
                          }
                        : () {
                            HapticFeedback.lightImpact();
                            onSendMessage();
                          },
                    icon: Icon(
                      isGenerating
                          ? Icons.stop
                          : isEditing
                          ? Icons.check
                          : Icons.arrow_upward,
                      size: 20,
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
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
