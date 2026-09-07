import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/chat/swipe_variant_info.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/chat/widgets/chat_image_viewer.dart';
import 'package:kevera_next/chat/widgets/ke_markdown.dart';
import 'package:kevera_next/chat/widgets/reasoning_drawer.dart';
import 'package:kevera_next/chat/widgets/tool_run_card.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/scene_state/scene_state_diff_sheet.dart';
import 'package:kevera_next/settings/display_settings_scope.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

@visibleForTesting
class MessageBubbleForTesting extends StatefulWidget {
  const MessageBubbleForTesting({
    required this.message,
    this.actionsEnabled = true,
    this.isLastAssistantMessage = false,
    this.isSelected,
    this.onTap,
    this.onEdit,
    this.onRegenerate,
    this.onRetry,
    this.onDelete,
    this.onQuote,
    this.onContinue,
    this.variantInfo,
    this.onSelectVariant,
    this.core,
    this.sceneStateRefreshEpoch = 0,
    super.key,
  });

  final MessageView message;
  final bool actionsEnabled;
  final bool isLastAssistantMessage;
  final bool? isSelected;
  final VoidCallback? onTap;
  final VoidCallback? onEdit;
  final VoidCallback? onRegenerate;
  final VoidCallback? onRetry;
  final VoidCallback? onDelete;
  final ValueChanged<String>? onQuote;
  final VoidCallback? onContinue;
  final SwipeVariantInfo? variantInfo;
  final ValueChanged<String>? onSelectVariant;
  final KeveraCore? core;
  final int sceneStateRefreshEpoch;

  @override
  State<MessageBubbleForTesting> createState() =>
      _MessageBubbleForTestingState();
}

class _MessageBubbleForTestingState extends State<MessageBubbleForTesting> {
  bool _internalSelected = false;

  @override
  void didUpdateWidget(covariant MessageBubbleForTesting oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.message.id != widget.message.id) {
      _internalSelected = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final selected = widget.isSelected ?? _internalSelected;
    return MessageBubble(
      message: widget.message,
      liveAssistantId: null,
      liveReasoning: '',
      liveText: '',
      liveToolName: null,
      liveToolState: null,
      liveError: null,
      actionsEnabled: widget.actionsEnabled,
      isSelected: selected,
      onTap: () {
        widget.onTap?.call();
        if (widget.isSelected == null) {
          setState(() {
            _internalSelected = !_internalSelected;
          });
        }
      },
      isLastAssistantMessage: widget.isLastAssistantMessage,
      onEdit: widget.onEdit,
      onRegenerate: widget.onRegenerate,
      onRetry: widget.onRetry,
      onDelete: widget.onDelete,
      onQuote: widget.onQuote,
      onContinue: widget.onContinue,
      variantInfo: widget.variantInfo,
      onSelectVariant: widget.onSelectVariant,
      core: widget.core,
      sceneStateRefreshEpoch: widget.sceneStateRefreshEpoch,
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
    this.isSelected = false,
    this.onTap,
    this.isLastAssistantMessage = false,
    this.onEdit,
    this.onRegenerate,
    this.onRetry,
    this.onDelete,
    this.onQuote,
    this.onContinue,
    this.variantInfo,
    this.onSelectVariant,
    this.isHighlighted = false,
    this.core,
    this.characterName,
    this.characterAssetId,
    this.tokenUsageText,
    this.sceneStateRefreshEpoch = 0,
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
  final bool isSelected;
  final VoidCallback? onTap;
  final bool isLastAssistantMessage;
  final VoidCallback? onEdit;
  final VoidCallback? onRegenerate;
  final VoidCallback? onRetry;
  final VoidCallback? onDelete;
  final ValueChanged<String>? onQuote;
  final VoidCallback? onContinue;
  final SwipeVariantInfo? variantInfo;
  final ValueChanged<String>? onSelectVariant;
  final bool isHighlighted;
  final KeveraCore? core;
  final String? characterName;
  final String? characterAssetId;
  final String? tokenUsageText;
  final int sceneStateRefreshEpoch;

  String _extractText() {
    final buffer = StringBuffer();
    for (final part in message.parts) {
      if (part.kind == MessagePartKindView.text && part.text != null) {
        buffer.writeln(part.text);
      }
    }
    if (message.id == liveAssistantId && liveText.isNotEmpty) {
      buffer.writeln(liveText);
    }
    return buffer.toString().trim();
  }

  bool get _hasActions {
    if (!actionsEnabled) return false;
    final isUser = message.role == MessageRoleView.user;
    if (isUser) {
      return onEdit != null || onDelete != null || _extractText().isNotEmpty;
    } else {
      if (message.status == MessageStatusView.complete) {
        return onRegenerate != null ||
            onContinue != null ||
            onDelete != null ||
            _extractText().isNotEmpty;
      } else {
        return onRetry != null || onDelete != null || _extractText().isNotEmpty;
      }
    }
  }

  void _showMessageInfo(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    showModalBottomSheet<void>(
      context: context,
      showDragHandle: true,
      backgroundColor: colors.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(
          top: Radius.circular(tokens.radii.sheet),
        ),
      ),
      builder: (ctx) => SafeArea(
        child: Padding(
          padding: EdgeInsets.fromLTRB(
            tokens.spacing.lg,
            0,
            tokens.spacing.lg,
            tokens.spacing.lg,
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                context.l10n.messageInformation,
                style: tokens.typography.headline.copyWith(
                  color: colors.textPrimary,
                  fontWeight: FontWeight.bold,
                ),
              ),
              const SizedBox(height: 12),
              if (tokenUsageText != null && tokenUsageText!.isNotEmpty) ...[
                Text(
                  context.l10n.tokenUsage,
                  style: tokens.typography.caption.copyWith(
                    color: colors.textSecondary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const SizedBox(height: 4),
                Text(
                  tokenUsageText!,
                  style: tokens.typography.body.copyWith(
                    color: colors.textPrimary,
                  ),
                ),
                const SizedBox(height: 12),
              ],
              Text(
                context.l10n.messageStatus(switch (message.status) {
                  MessageStatusView.complete => context.l10n.statusComplete,
                  MessageStatusView.generating =>
                    context.l10n.generationGenerating,
                  MessageStatusView.cancelled => context.l10n.statusCancelled,
                  MessageStatusView.failed => context.l10n.statusFailed,
                  MessageStatusView.interrupted =>
                    context.l10n.statusInterrupted,
                }),
                style: tokens.typography.caption.copyWith(
                  color: colors.textSecondary,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  void _showActionMenu(BuildContext context) {
    if (!actionsEnabled) return;
    HapticFeedback.selectionClick();
    final tokens = context.keTokens;
    final isUser = message.role == MessageRoleView.user;
    final extracted = _extractText();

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
                if (!isUser &&
                    tokenUsageText != null &&
                    tokenUsageText!.isNotEmpty)
                  ListTile(
                    leading: const Icon(Icons.info_outline),
                    title: Text(context.l10n.messageDetails),
                    onTap: () {
                      Navigator.of(bottomSheetContext).pop();
                      _showMessageInfo(context);
                    },
                  ),
                if (extracted.isNotEmpty)
                  ListTile(
                    leading: const Icon(Icons.copy_outlined),
                    title: Text(context.l10n.copyText),
                    onTap: () {
                      Navigator.of(bottomSheetContext).pop();
                      Clipboard.setData(ClipboardData(text: extracted));
                      HapticFeedback.lightImpact();
                      ScaffoldMessenger.of(context).showSnackBar(
                        SnackBar(
                          content: Text(context.l10n.copiedToClipboard),
                          duration: const Duration(seconds: 2),
                        ),
                      );
                    },
                  ),
                if (extracted.isNotEmpty && onQuote != null)
                  ListTile(
                    leading: const Icon(Icons.reply_outlined),
                    title: Text(context.l10n.quoteReply),
                    onTap: () {
                      Navigator.of(bottomSheetContext).pop();
                      onQuote?.call(extracted);
                    },
                  ),
                if (isUser && onEdit != null)
                  ListTile(
                    leading: const Icon(Icons.edit_outlined),
                    title: Text(context.l10n.editMessage),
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
                    title: Text(context.l10n.regenerate),
                    onTap: () {
                      Navigator.of(bottomSheetContext).pop();
                      onRegenerate?.call();
                    },
                  ),
                if (!isUser &&
                    isLastAssistantMessage &&
                    message.status == MessageStatusView.complete &&
                    onContinue != null)
                  ListTile(
                    leading: const Icon(Icons.more_time_outlined),
                    title: Text(context.l10n.continueGeneration),
                    onTap: () {
                      Navigator.of(bottomSheetContext).pop();
                      onContinue?.call();
                    },
                  ),
                if (!isUser &&
                    (message.status == MessageStatusView.failed ||
                        message.status == MessageStatusView.interrupted ||
                        message.status == MessageStatusView.cancelled) &&
                    onRetry != null)
                  ListTile(
                    leading: const Icon(Icons.replay),
                    title: Text(context.l10n.retry),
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
                          ? context.l10n.deleteResponse
                          : context.l10n.deleteFromHere,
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
        _buildProse(context, liveText, isUser: false),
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
            label: Text(context.l10n.retry),
          ),
        ),
      if (!isUser &&
          ((variantInfo != null &&
                  variantInfo!.count > 1 &&
                  onSelectVariant != null) ||
              (isLastAssistantMessage &&
                  message.status == MessageStatusView.complete &&
                  onContinue != null)))
        Padding(
          padding: const EdgeInsets.only(top: 8),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (variantInfo != null &&
                  variantInfo!.count > 1 &&
                  onSelectVariant != null) ...[
                IconButton(
                  tooltip: context.l10n.previousVariant,
                  visualDensity: VisualDensity.compact,
                  onPressed: (actionsEnabled && variantInfo!.previous != null)
                      ? () => onSelectVariant!(variantInfo!.previous!)
                      : null,
                  icon: const Icon(Icons.chevron_left, size: 18),
                ),
                Text(
                  '${variantInfo!.index + 1}/${variantInfo!.count}',
                  style: tokens.typography.caption.copyWith(
                    color: colors.textSecondary,
                  ),
                ),
                IconButton(
                  tooltip: context.l10n.nextVariant,
                  visualDensity: VisualDensity.compact,
                  onPressed: (actionsEnabled && variantInfo!.next != null)
                      ? () => onSelectVariant!(variantInfo!.next!)
                      : null,
                  icon: const Icon(Icons.chevron_right, size: 18),
                ),
              ],
              if (variantInfo != null &&
                  variantInfo!.count > 1 &&
                  isLastAssistantMessage &&
                  message.status == MessageStatusView.complete &&
                  onContinue != null)
                const SizedBox(width: 8),
              if (isLastAssistantMessage &&
                  message.status == MessageStatusView.complete &&
                  onContinue != null)
                FilledButton.tonalIcon(
                  style: FilledButton.styleFrom(
                    visualDensity: VisualDensity.compact,
                    padding: const EdgeInsets.symmetric(
                      horizontal: 10,
                      vertical: 4,
                    ),
                    textStyle: const TextStyle(
                      fontSize: 12,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  onPressed: actionsEnabled ? onContinue : null,
                  icon: const Icon(Icons.more_time_outlined, size: 14),
                  label: Text(context.l10n.continueGeneration),
                ),
            ],
          ),
        ),
    ];

    final bubbleColor = isUser ? tokens.colors.userBubble : Colors.transparent;

    final borderRadius = isUser
        ? BorderRadius.only(
            topLeft: Radius.circular(tokens.radii.card),
            topRight: Radius.circular(tokens.radii.card),
            bottomLeft: Radius.circular(tokens.radii.card),
            bottomRight: Radius.circular(tokens.radii.xs),
          )
        : (isHighlighted
              ? BorderRadius.circular(tokens.radii.card)
              : BorderRadius.zero);

    return Align(
      alignment: isUser ? Alignment.centerRight : Alignment.centerLeft,
      child: Padding(
        padding: EdgeInsets.only(bottom: tokens.spacing.md),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 560),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: isUser
                ? CrossAxisAlignment.end
                : CrossAxisAlignment.start,
            children: [
              GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTap: (!isLive && _hasActions) ? onTap : null,
                onLongPress: !isLive && _hasActions
                    ? () => _showActionMenu(context)
                    : null,
                onSecondaryTap: !isLive && _hasActions
                    ? () => _showActionMenu(context)
                    : null,
                child: AnimatedContainer(
                  duration: tokens.motion.durationFast,
                  constraints: const BoxConstraints(maxWidth: 560),
                  padding: isUser
                      ? EdgeInsets.symmetric(
                          horizontal: tokens.spacing.lg,
                          vertical: tokens.spacing.md,
                        )
                      : EdgeInsets.symmetric(
                          horizontal: isHighlighted ? tokens.spacing.sm : 0,
                          vertical: tokens.spacing.xs,
                        ),
                  decoration: BoxDecoration(
                    color: bubbleColor,
                    borderRadius: borderRadius,
                    border: isHighlighted
                        ? Border.all(color: colors.accent, width: 2)
                        : (isUser
                              ? Border.all(
                                  color: colors.separator.withValues(
                                    alpha: 0.25,
                                  ),
                                  width: 0.5,
                                )
                              : null),
                    boxShadow: isUser
                        ? [
                            BoxShadow(
                              color: isDark
                                  ? const Color(0x1F000000)
                                  : const Color(0x08000000),
                              blurRadius: 6,
                              offset: const Offset(0, 2),
                            ),
                          ]
                        : null,
                  ),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      if (!isUser) ...[
                        Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            CharacterAvatar(
                              core: core,
                              assetId: characterAssetId,
                              name: characterName ?? context.l10n.assistant,
                              isAssistant: true,
                              size: 20,
                            ),
                            const SizedBox(width: 8),
                            Text(
                              characterName ?? context.l10n.assistant,
                              style: tokens.typography.caption.copyWith(
                                color: colors.textSecondary,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ],
                        ),
                        SizedBox(height: tokens.spacing.xs),
                      ],
                      ...parts,
                      if (!isUser &&
                          !isLive &&
                          core != null &&
                          message.status == MessageStatusView.complete) ...[
                        _SceneStateChangeBadge(
                          core: core!,
                          message: message,
                          actionsEnabled: actionsEnabled,
                          refreshEpoch: sceneStateRefreshEpoch,
                        ),
                      ],
                    ],
                  ),
                ),
              ),
              if (!isLive && _hasActions && isSelected)
                _buildActionBar(context),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildActionBar(BuildContext context) {
    final isUser = message.role == MessageRoleView.user;
    final text = _extractText();
    Widget action(String label, IconData icon, VoidCallback onPressed) {
      return IconButton(
        tooltip: label,
        constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
        visualDensity: VisualDensity.standard,
        icon: Icon(icon, size: 20),
        onPressed: onPressed,
      );
    }

    return Wrap(
      alignment: isUser ? WrapAlignment.end : WrapAlignment.start,
      children: [
        if (text.isNotEmpty)
          action(context.l10n.copyText, Icons.copy_outlined, () {
            Clipboard.setData(ClipboardData(text: text));
            HapticFeedback.selectionClick();
          }),
        if (isUser && onEdit != null)
          action(context.l10n.editMessage, Icons.edit_outlined, onEdit!),
        if (!isUser &&
            message.status == MessageStatusView.complete &&
            onRegenerate != null)
          action(context.l10n.regenerate, Icons.refresh, onRegenerate!),
        if (!isUser &&
            (message.status == MessageStatusView.failed ||
                message.status == MessageStatusView.interrupted ||
                message.status == MessageStatusView.cancelled) &&
            onRetry != null)
          action(context.l10n.retry, Icons.replay, onRetry!),
        if (text.isNotEmpty && onQuote != null)
          action(
            context.l10n.quoteReply,
            Icons.reply_outlined,
            () => onQuote!(text),
          ),
        action(
          context.l10n.messageActions,
          Icons.more_horiz,
          () => _showActionMenu(context),
        ),
      ],
    );
  }

  Widget _buildPart(BuildContext context, MessagePartView part) {
    final tokens = context.keTokens;

    return switch (part.kind) {
      MessagePartKindView.text => _buildTextPart(context, part.text ?? ''),
      MessagePartKindView.nativeReasoning ||
      MessagePartKindView.taggedDraft => ReasoningDrawer(text: part.text ?? ''),
      MessagePartKindView.error => _ErrorPart(
        text: coreErrorCodeMessage(context.l10n, part.text ?? ''),
      ),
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
              color: tokens.colors.textSecondary,
            ),
            SizedBox(width: tokens.spacing.xs),
            Text(
              part.name ?? part.reference ?? context.l10n.attachment,
              style: tokens.typography.caption.copyWith(
                color: tokens.colors.textPrimary,
              ),
            ),
          ],
        ),
      ),
      MessagePartKindView.toolCall => ToolRunCard(
        name: part.name ?? context.l10n.unknownTool,
        statusLabel: context.l10n.toolRequested,
      ),
      MessagePartKindView.toolResult => ToolRunCard(
        name: part.name ?? context.l10n.unknownTool,
        statusLabel: context.l10n.toolCompleted,
      ),
    };
  }

  Widget _buildTextPart(BuildContext context, String text) {
    return _buildProse(
      context,
      text,
      isUser: message.role == MessageRoleView.user,
    );
  }

  Widget _buildProse(
    BuildContext context,
    String text, {
    required bool isUser,
  }) {
    final display = DisplaySettingsScope.of(context);
    final useMarkdown = isUser
        ? display.markdownUser
        : display.markdownAssistant;
    // User uses Sans, Assistant uses Serif. CJK falls back to Noto Sans CJK SC.
    final proseFont = isUser ? kKeFontSans : kKeFontSerif;
    if (useMarkdown) {
      return KeMarkdown(
        data: text,
        fontFamily: proseFont,
        fontSize: 16,
        lineHeight: 1.6,
        pPadding: isUser ? EdgeInsets.zero : const EdgeInsets.only(bottom: 10),
        onTapText: message.id != liveAssistantId && _hasActions ? onTap : null,
      );
    }
    final tokens = context.keTokens;
    return SelectableText(
      text,
      onTap: message.id != liveAssistantId && _hasActions ? onTap : null,
      style: tokens.typography.body.copyWith(
        color: tokens.colors.textPrimary,
        fontSize: 16,
        height: 1.6,
        fontFamily: proseFont,
        fontFamilyFallback: kKeFontFallback,
      ),
    );
  }

  Widget _buildImagePart(BuildContext context, MessagePartView part) {
    final tokens = context.keTokens;
    final ref = part.reference;
    if (ref != null && File(ref).existsSync()) {
      return Padding(
        padding: EdgeInsets.only(bottom: tokens.spacing.sm),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: () => ChatImageViewer.show(context, ref),
          child: ClipRRect(
            borderRadius: BorderRadius.circular(tokens.radii.control),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 480),
              child: Image.file(
                File(ref),
                width: double.infinity,
                fit: BoxFit.contain,
                errorBuilder: (_, _, _) => const _ImageUnavailablePart(),
              ),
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
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      margin: EdgeInsets.only(bottom: tokens.spacing.sm),
      decoration: BoxDecoration(
        color: colors.danger.withValues(alpha: 0.1),
        borderRadius: BorderRadius.circular(tokens.radii.control),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(Icons.broken_image_outlined, size: 18, color: colors.danger),
          const SizedBox(width: 6),
          Text(
            context.l10n.imageUnavailable,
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
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return Container(
      margin: EdgeInsets.only(bottom: tokens.spacing.sm),
      padding: EdgeInsets.all(tokens.spacing.sm),
      decoration: BoxDecoration(
        color: colors.danger.withValues(alpha: 0.1),
        borderRadius: BorderRadius.circular(tokens.radii.control),
        border: Border.all(
          color: colors.danger.withValues(alpha: 0.3),
          width: 0.5,
        ),
      ),
      child: Row(
        children: [
          Icon(Icons.error_outline, size: 16, color: colors.danger),
          SizedBox(width: tokens.spacing.sm),
          Expanded(
            child: Text(
              text,
              style: tokens.typography.caption.copyWith(
                color: colors.danger,
                fontWeight: FontWeight.w500,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _SceneStateChangeBadge extends StatefulWidget {
  const _SceneStateChangeBadge({
    required this.core,
    required this.message,
    required this.actionsEnabled,
    required this.refreshEpoch,
  });

  final KeveraCore core;
  final MessageView message;
  final bool actionsEnabled;
  final int refreshEpoch;

  @override
  State<_SceneStateChangeBadge> createState() => _SceneStateChangeBadgeState();
}

class _SceneStateChangeBadgeState extends State<_SceneStateChangeBadge> {
  List<SceneStateChangeView>? _changes;
  int _requestEpoch = 0;

  @override
  void initState() {
    super.initState();
    _checkChanges();
  }

  @override
  void didUpdateWidget(covariant _SceneStateChangeBadge oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.message.id != widget.message.id ||
        oldWidget.core != widget.core ||
        oldWidget.refreshEpoch != widget.refreshEpoch) {
      _checkChanges();
    }
  }

  Future<void> _checkChanges() async {
    final requestEpoch = ++_requestEpoch;
    try {
      final settings = await widget.core.getSceneStateSettings();
      if (!settings.showStateChanges || !settings.enabled) {
        if (mounted && requestEpoch == _requestEpoch && _changes != null) {
          setState(() => _changes = null);
        }
        return;
      }
      final changes = await widget.core.listSceneStateChanges(
        conversationId: widget.message.conversationId,
        messageId: widget.message.id,
      );
      if (mounted && requestEpoch == _requestEpoch) {
        setState(() => _changes = changes);
      }
    } on Object {
      // Ignore background badge fetch error
    }
  }

  @override
  Widget build(BuildContext context) {
    final changes = _changes;
    if (changes == null || changes.isEmpty) {
      return const SizedBox.shrink();
    }

    final tokens = context.keTokens;
    final colors = tokens.colors;

    return Padding(
      padding: EdgeInsets.only(top: tokens.spacing.xs),
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: widget.actionsEnabled
            ? () => SceneStateDiffSheet.show(
                context: context,
                core: widget.core,
                conversationId: widget.message.conversationId,
                messageId: widget.message.id,
                initialChanges: changes,
              )
            : null,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
          decoration: BoxDecoration(
            color: colors.accent.withValues(alpha: 0.12),
            borderRadius: BorderRadius.circular(tokens.radii.full),
            border: Border.all(
              color: colors.accent.withValues(alpha: 0.25),
              width: 0.5,
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(Icons.auto_awesome_outlined, size: 13, color: colors.accent),
              const SizedBox(width: 4),
              Text(
                context.l10n.sceneChangeCount(changes.length),
                style: tokens.typography.caption.copyWith(
                  color: colors.accent,
                  fontWeight: FontWeight.w600,
                  fontSize: 11,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
