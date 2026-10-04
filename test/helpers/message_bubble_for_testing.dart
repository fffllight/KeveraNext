import 'package:flutter/material.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/chat/swipe_variant_info.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';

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
    this.showSceneStateChanges = false,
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
  final bool showSceneStateChanges;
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
      showSceneStateChanges: widget.showSceneStateChanges,
      sceneStateRefreshEpoch: widget.sceneStateRefreshEpoch,
    );
  }
}
