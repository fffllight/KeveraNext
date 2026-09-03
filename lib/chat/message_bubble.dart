import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/src/rust/api/core.dart';

@visibleForTesting
class MessageBubbleForTesting extends StatelessWidget {
  const MessageBubbleForTesting({
    required this.message,
    this.actionsEnabled = true,
    this.isLastAssistantMessage = false,
    this.onEdit,
    this.onRegenerate,
    this.onRetry,
    this.onDelete,
    super.key,
  });

  final MessageView message;
  final bool actionsEnabled;
  final bool isLastAssistantMessage;
  final VoidCallback? onEdit;
  final VoidCallback? onRegenerate;
  final VoidCallback? onRetry;
  final VoidCallback? onDelete;

  @override
  Widget build(BuildContext context) {
    return MessageBubble(
      message: message,
      liveAssistantId: null,
      liveReasoning: '',
      liveText: '',
      liveToolName: null,
      liveToolState: null,
      liveError: null,
      actionsEnabled: actionsEnabled,
      isLastAssistantMessage: isLastAssistantMessage,
      onEdit: onEdit,
      onRegenerate: onRegenerate,
      onRetry: onRetry,
      onDelete: onDelete,
    );
  }
}

class MessageBubble extends StatelessWidget {
  const MessageBubble({
    required this.message,
    required this.liveAssistantId,
    required this.liveReasoning,
    required this.liveText,
    required this.liveToolName,
    required this.liveToolState,
    required this.liveError,
    required this.actionsEnabled,
    this.isLastAssistantMessage = false,
    this.onEdit,
    this.onRegenerate,
    this.onRetry,
    this.onDelete,
    this.isHighlighted = false,
    super.key,
  });

  final MessageView message;
  final String? liveAssistantId;
  final String liveReasoning;
  final String liveText;
  final String? liveToolName;
  final ToolStateView? liveToolState;
  final String? liveError;
  final bool actionsEnabled;
  final bool isLastAssistantMessage;
  final VoidCallback? onEdit;
  final VoidCallback? onRegenerate;
  final VoidCallback? onRetry;
  final VoidCallback? onDelete;
  final bool isHighlighted;

  bool get _hasActions {
    if (!actionsEnabled) return false;
    final isUser = message.role == MessageRoleView.user;
    if (isUser) {
      return onEdit != null || onDelete != null;
    } else {
      if (message.status == MessageStatusView.complete) {
        return onRegenerate != null || onDelete != null;
      } else {
        return onRetry != null || onDelete != null;
      }
    }
  }

  void _showActionMenu(BuildContext context) {
    if (!actionsEnabled) return;
    final isUser = message.role == MessageRoleView.user;
    showModalBottomSheet<void>(
      context: context,
      showDragHandle: true,
      builder: (bottomSheetContext) {
        final theme = Theme.of(bottomSheetContext);
        return SafeArea(
          child: Padding(
            padding: const EdgeInsets.only(bottom: 12),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (isUser && onEdit != null)
                  ListTile(
                    leading: const Icon(Icons.edit_outlined),
                    title: const Text('Edit message'),
                    onTap: () {
                      Navigator.of(bottomSheetContext).pop();
                      onEdit?.call();
                    },
                  ),
                if (!isUser &&
                    message.status == MessageStatusView.complete &&
                    onRegenerate != null)
                  ListTile(
                    leading: const Icon(Icons.refresh),
                    title: const Text('Regenerate'),
                    onTap: () {
                      Navigator.of(bottomSheetContext).pop();
                      onRegenerate?.call();
                    },
                  ),
                if (!isUser &&
                    (message.status == MessageStatusView.failed ||
                        message.status == MessageStatusView.interrupted ||
                        message.status == MessageStatusView.cancelled) &&
                    onRetry != null)
                  ListTile(
                    leading: const Icon(Icons.replay),
                    title: const Text('Retry'),
                    onTap: () {
                      Navigator.of(bottomSheetContext).pop();
                      onRetry?.call();
                    },
                  ),
                if (onDelete != null)
                  ListTile(
                    leading: Icon(
                      Icons.delete_outline,
                      color: theme.colorScheme.error,
                    ),
                    title: Text(
                      !isUser && isLastAssistantMessage
                          ? 'Delete response'
                          : 'Delete from here',
                      style: TextStyle(color: theme.colorScheme.error),
                    ),
                    onTap: () {
                      Navigator.of(bottomSheetContext).pop();
                      onDelete?.call();
                    },
                  ),
              ],
            ),
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final isUser = message.role == MessageRoleView.user;
    final isLive = message.id == liveAssistantId;
    final isRetryable =
        !isUser &&
        !isLive &&
        (message.status == MessageStatusView.failed ||
            message.status == MessageStatusView.interrupted ||
            message.status == MessageStatusView.cancelled);

    final parts = <Widget>[
      for (final part in message.parts) _buildPart(context, part),
      if (isLive && liveReasoning.isNotEmpty)
        _ReasoningPart(text: liveReasoning),
      if (isLive && liveToolName != null && liveToolState != null)
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Text(
            'Using $liveToolName…',
            style: Theme.of(context).textTheme.bodySmall
                ?.copyWith(fontStyle: FontStyle.italic),
          ),
        ),
      if (isLive && liveText.isNotEmpty) SelectableText(liveText),
      if (isLive && liveError != null) _ErrorPart(text: liveError!),
      if (isLive &&
          liveReasoning.isEmpty &&
          liveText.isEmpty &&
          liveToolName == null)
        const SizedBox(
          width: 18,
          height: 18,
          child: CircularProgressIndicator(strokeWidth: 2),
        ),
      if (isRetryable && onRetry != null)
        Padding(
          padding: const EdgeInsets.only(top: 8),
          child: FilledButton.tonalIcon(
            style: FilledButton.styleFrom(
              visualDensity: VisualDensity.compact,
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
              textStyle: const TextStyle(fontSize: 12),
            ),
            onPressed: actionsEnabled ? onRetry : null,
            icon: const Icon(Icons.replay, size: 14),
            label: const Text('Retry'),
          ),
        ),
    ];

    final theme = Theme.of(context);
    final bubbleColor = isUser
        ? theme.colorScheme.primaryContainer
        : theme.colorScheme.surfaceContainerHighest;

    return Align(
      alignment: isUser ? Alignment.centerRight : Alignment.centerLeft,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onLongPress: !isLive && _hasActions
            ? () => _showActionMenu(context)
            : null,
        onSecondaryTap: !isLive && _hasActions
            ? () => _showActionMenu(context)
            : null,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 300),
          constraints: const BoxConstraints(maxWidth: 560),
          margin: const EdgeInsets.only(bottom: 10),
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
          decoration: BoxDecoration(
            color: bubbleColor,
            borderRadius: BorderRadius.circular(18),
            border: isHighlighted
                ? Border.all(color: theme.colorScheme.primary, width: 2)
                : null,
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              ...parts,
              if (!isLive && _hasActions)
                Align(
                  alignment: Alignment.centerRight,
                  child: IconButton(
                    visualDensity: VisualDensity.compact,
                    padding: EdgeInsets.zero,
                    constraints: const BoxConstraints(
                      minWidth: 24,
                      minHeight: 20,
                    ),
                    iconSize: 16,
                    icon: Icon(
                      Icons.more_horiz,
                      color: theme.colorScheme.onSurfaceVariant.withValues(
                        alpha: 0.6,
                      ),
                    ),
                    tooltip: 'Message actions',
                    onPressed: actionsEnabled
                        ? () => _showActionMenu(context)
                        : null,
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildPart(BuildContext context, MessagePartView part) {
    return switch (part.kind) {
      MessagePartKindView.text => SelectableText(part.text ?? ''),
      MessagePartKindView.nativeReasoning ||
      MessagePartKindView.taggedDraft => _ReasoningPart(text: part.text ?? ''),
      MessagePartKindView.error => _ErrorPart(text: part.text ?? 'Error'),
      MessagePartKindView.image => _buildImagePart(context, part),
      MessagePartKindView.file || MessagePartKindView.reference => Text(
        part.name ?? part.reference ?? 'Attachment',
        style: Theme.of(context).textTheme.bodySmall,
      ),
      MessagePartKindView.toolCall || MessagePartKindView.toolResult => Text(
        part.name ?? 'Tool',
        style: Theme.of(context).textTheme.bodySmall,
      ),
    };
  }

  Widget _buildImagePart(BuildContext context, MessagePartView part) {
    final ref = part.reference;
    if (ref != null && File(ref).existsSync()) {
      return Padding(
        padding: const EdgeInsets.only(bottom: 8),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(12),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 320, maxHeight: 320),
            child: Image.file(
              File(ref),
              fit: BoxFit.cover,
              errorBuilder: (_, _, _) => const _ImageUnavailablePart(),
            ),
          ),
        ),
      );
    }
    return const _ImageUnavailablePart();
  }
}

class _ImageUnavailablePart extends StatelessWidget {
  const _ImageUnavailablePart();

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      margin: const EdgeInsets.only(bottom: 8),
      decoration: BoxDecoration(
        color: Theme.of(context).colorScheme.errorContainer
            .withValues(alpha: 0.4),
        borderRadius: BorderRadius.circular(8),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            Icons.broken_image_outlined,
            size: 18,
            color: Theme.of(context).colorScheme.error,
          ),
          const SizedBox(width: 6),
          Text(
            'Image unavailable',
            style: Theme.of(context).textTheme.bodySmall
                ?.copyWith(color: Theme.of(context).colorScheme.error),
          ),
        ],
      ),
    );
  }
}

class _ReasoningPart extends StatelessWidget {
  const _ReasoningPart({required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: Text(
        text,
        style: Theme.of(context).textTheme.bodySmall?.copyWith(
          color: Theme.of(context).colorScheme.onSurfaceVariant,
          fontStyle: FontStyle.italic,
        ),
      ),
    );
  }
}

class _ErrorPart extends StatelessWidget {
  const _ErrorPart({required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    return Text(
      text,
      style: TextStyle(color: Theme.of(context).colorScheme.error),
    );
  }
}
