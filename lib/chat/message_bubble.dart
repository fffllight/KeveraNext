import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/widgets/reasoning_drawer.dart';
import 'package:kevera_next/chat/widgets/tool_run_card.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';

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
    final tokens = context.keTokens;
    final isUser = message.role == MessageRoleView.user;

    showModalBottomSheet<void>(
      context: context,
      showDragHandle: true,
      backgroundColor: tokens.colors.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(
          top: Radius.circular(tokens.radii.sheet),
        ),
      ),
      builder: (bottomSheetContext) {
        final bsTokens = bottomSheetContext.keTokens;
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
                      color: bsTokens.colors.danger,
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
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isDark = colors.isDark;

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
        ReasoningDrawer(text: liveReasoning, isLive: true),
      if (isLive && liveToolName != null && liveToolState != null)
        ToolRunCard(name: liveToolName!, isLive: true),
      if (isLive && liveText.isNotEmpty)
        SelectableText(
          liveText,
          style: tokens.typography.body.copyWith(color: colors.textPrimary),
        ),
      if (isLive && liveError != null) _ErrorPart(text: liveError!),
      if (isLive &&
          liveReasoning.isEmpty &&
          liveText.isEmpty &&
          liveToolName == null)
        Padding(
          padding: EdgeInsets.symmetric(vertical: tokens.spacing.xs),
          child: SizedBox(
            width: 18,
            height: 18,
            child: CircularProgressIndicator(
              strokeWidth: 2,
              valueColor: AlwaysStoppedAnimation<Color>(colors.accent),
            ),
          ),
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

    final bubbleColor = isUser
        ? (isDark ? const Color(0xFF1E3A5F) : const Color(0xFFE3F0FC))
        : (isDark ? const Color(0xFF1E2227) : const Color(0xFFF1F3F5));

    final borderRadius = isUser
        ? BorderRadius.only(
            topLeft: Radius.circular(tokens.radii.card),
            topRight: Radius.circular(tokens.radii.card),
            bottomLeft: Radius.circular(tokens.radii.card),
            bottomRight: Radius.circular(tokens.radii.xs),
          )
        : BorderRadius.only(
            topLeft: Radius.circular(tokens.radii.card),
            topRight: Radius.circular(tokens.radii.card),
            bottomLeft: Radius.circular(tokens.radii.xs),
            bottomRight: Radius.circular(tokens.radii.card),
          );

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
          duration: tokens.motion.durationFast,
          constraints: const BoxConstraints(maxWidth: 560),
          margin: EdgeInsets.only(bottom: tokens.spacing.md),
          padding: EdgeInsets.symmetric(
            horizontal: tokens.spacing.lg,
            vertical: tokens.spacing.md,
          ),
          decoration: BoxDecoration(
            color: bubbleColor,
            borderRadius: borderRadius,
            border: isHighlighted
                ? Border.all(color: colors.accent, width: 2)
                : Border.all(
                    color: colors.separator.withValues(alpha: 0.25),
                    width: 0.5,
                  ),
            boxShadow: [
              BoxShadow(
                color: isDark
                    ? const Color(0x1F000000)
                    : const Color(0x08000000),
                blurRadius: 6,
                offset: const Offset(0, 2),
              ),
            ],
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
                    icon: Icon(Icons.more_horiz, color: colors.textTertiary),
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
    final tokens = context.keTokens;

    return switch (part.kind) {
      MessagePartKindView.text => SelectableText(
        part.text ?? '',
        style: tokens.typography.body.copyWith(
          color: tokens.colors.textPrimary,
        ),
      ),
      MessagePartKindView.nativeReasoning ||
      MessagePartKindView.taggedDraft => ReasoningDrawer(text: part.text ?? ''),
      MessagePartKindView.error => _ErrorPart(text: part.text ?? 'Error'),
      MessagePartKindView.image => _buildImagePart(context, part),
      MessagePartKindView.file || MessagePartKindView.reference => Container(
        padding: EdgeInsets.all(tokens.spacing.sm),
        margin: EdgeInsets.only(bottom: tokens.spacing.sm),
        decoration: BoxDecoration(
          color: tokens.colors.surface,
          borderRadius: BorderRadius.circular(tokens.radii.control),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(
              Icons.insert_drive_file_outlined,
              size: 16,
              color: tokens.colors.accent,
            ),
            SizedBox(width: tokens.spacing.xs),
            Text(
              part.name ?? part.reference ?? 'Attachment',
              style: tokens.typography.caption.copyWith(
                color: tokens.colors.textPrimary,
              ),
            ),
          ],
        ),
      ),
      MessagePartKindView.toolCall ||
      MessagePartKindView.toolResult => ToolRunCard(
        name: part.name ?? 'Tool',
        parameters: part.reference,
        result: part.text,
      ),
    };
  }

  Widget _buildImagePart(BuildContext context, MessagePartView part) {
    final ref = part.reference;
    final tokens = context.keTokens;

    if (ref != null && File(ref).existsSync()) {
      return Padding(
        padding: EdgeInsets.only(bottom: tokens.spacing.sm),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(tokens.radii.control),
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
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return Container(
      padding: EdgeInsets.symmetric(
        horizontal: tokens.spacing.md,
        vertical: tokens.spacing.sm,
      ),
      margin: EdgeInsets.only(bottom: tokens.spacing.sm),
      decoration: BoxDecoration(
        color: colors.danger.withValues(alpha: 0.1),
        borderRadius: BorderRadius.circular(tokens.radii.control),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(Icons.broken_image_outlined, size: 18, color: colors.danger),
          SizedBox(width: tokens.spacing.xs),
          Text(
            'Image unavailable',
            style: tokens.typography.caption.copyWith(color: colors.danger),
          ),
        ],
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
