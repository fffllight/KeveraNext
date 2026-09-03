import 'dart:io';

import 'package:flutter/material.dart';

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
  final ValueChanged<int> onRemoveRetainedAsset;
  final ValueChanged<int> onRemovePendingImage;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (isEditing)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
            color: theme.colorScheme.surfaceContainerHigh,
            child: Row(
              children: [
                const Icon(Icons.edit_outlined, size: 16),
                const SizedBox(width: 8),
                const Expanded(
                  child: Text(
                    'Editing message',
                    style: TextStyle(fontSize: 13, fontWeight: FontWeight.bold),
                  ),
                ),
                TextButton(
                  onPressed: isGenerating ? null : onCancelEdit,
                  child: const Text('Cancel'),
                ),
                if (!isGenerating)
                  TextButton(
                    onPressed: onSaveEditOnly,
                    child: const Text('Save only'),
                  ),
              ],
            ),
          ),
        if (retainedAssets.isNotEmpty || pendingImagePaths.isNotEmpty)
          Container(
            height: 76,
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
            child: ListView(
              scrollDirection: Axis.horizontal,
              children: [
                for (int i = 0; i < retainedAssets.length; i++) ...[
                  _buildThumbnail(
                    context: context,
                    file: File(retainedAssets[i].displayPath),
                    onRemove: () => onRemoveRetainedAsset(i),
                  ),
                  const SizedBox(width: 8),
                ],
                for (int i = 0; i < pendingImagePaths.length; i++) ...[
                  _buildThumbnail(
                    context: context,
                    file: File(pendingImagePaths[i]),
                    onRemove: () => onRemovePendingImage(i),
                  ),
                  const SizedBox(width: 8),
                ],
              ],
            ),
          ),
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 4, 12, 12),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              IconButton(
                tooltip: 'Attach images',
                onPressed: isGenerating || isLoading ? null : onPickImages,
                icon: const Icon(Icons.add_photo_alternate_outlined),
              ),
              const SizedBox(width: 4),
              Expanded(
                child: TextField(
                  controller: composer,
                  focusNode: composerFocus,
                  enabled: !isLoading,
                  minLines: 1,
                  maxLines: 5,
                  textInputAction: TextInputAction.newline,
                  decoration: InputDecoration(
                    hintText: isEditing ? 'Edit message…' : 'Message',
                    border: const OutlineInputBorder(),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              IconButton.filled(
                tooltip: isGenerating
                    ? 'Stop'
                    : isEditing
                    ? 'Save & Regenerate'
                    : 'Send',
                onPressed: isGenerating
                    ? onCancelGeneration
                    : isEditing
                    ? onSaveEditAndRegenerate
                    : onSendMessage,
                icon: Icon(
                  isGenerating
                      ? Icons.stop
                      : isEditing
                      ? Icons.check
                      : Icons.arrow_upward,
                ),
              ),
            ],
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
    final theme = Theme.of(context);

    return Stack(
      clipBehavior: Clip.none,
      children: [
        ClipRRect(
          borderRadius: BorderRadius.circular(8),
          child: Image.file(
            file,
            width: 64,
            height: 64,
            fit: BoxFit.cover,
            errorBuilder: (_, _, _) => Container(
              width: 64,
              height: 64,
              color: theme.colorScheme.surfaceContainerHighest,
              child: const Icon(Icons.broken_image, size: 24),
            ),
          ),
        ),
        Positioned(
          top: -6,
          right: -6,
          child: GestureDetector(
            onTap: onRemove,
            child: Container(
              decoration: BoxDecoration(
                color: theme.colorScheme.surface,
                shape: BoxShape.circle,
                border: Border.all(color: theme.colorScheme.outlineVariant),
              ),
              padding: const EdgeInsets.all(2),
              child: Icon(
                Icons.close,
                size: 14,
                color: theme.colorScheme.onSurface,
              ),
            ),
          ),
        ),
      ],
    );
  }
}
