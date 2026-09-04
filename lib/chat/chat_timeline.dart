import 'package:flutter/material.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/chat/swipe_variant_info.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

class ChatTimeline extends StatelessWidget {
  const ChatTimeline({
    required this.scrollController,
    required this.messages,
    required this.loading,
    required this.generating,
    required this.liveAssistantId,
    required this.liveReasoning,
    required this.liveText,
    required this.liveToolName,
    required this.liveToolState,
    required this.liveError,
    required this.onEdit,
    required this.onRegenerate,
    required this.onRetry,
    required this.onDelete,
    this.onQuote,
    this.core,
    this.characterName,
    this.characterAssetId,
    this.tokenUsageText,
    this.onContinue,
    this.variantInfoByMessage = const {},
    this.onSelectVariant,
    this.highlightedMessageId,
    this.selectedMessageId,
    this.onSelectMessage,
    this.sceneStateRefreshEpoch = 0,
    super.key,
  });

  final ScrollController scrollController;
  final List<MessageView> messages;
  final bool loading;
  final bool generating;
  final String? liveAssistantId;
  final String liveReasoning;
  final String liveText;
  final String? liveToolName;
  final ToolStateView? liveToolState;
  final String? liveError;
  final String? highlightedMessageId;
  final String? selectedMessageId;
  final ValueChanged<String>? onSelectMessage;
  final ValueChanged<MessageView> onEdit;
  final ValueChanged<MessageView> onRegenerate;
  final ValueChanged<MessageView> onRetry;
  final ValueChanged<MessageView> onDelete;
  final ValueChanged<String>? onQuote;
  final KeveraCore? core;
  final String? characterName;
  final String? characterAssetId;
  final String? tokenUsageText;
  final ValueChanged<MessageView>? onContinue;
  final Map<String, SwipeVariantInfo> variantInfoByMessage;
  final ValueChanged<String>? onSelectVariant;
  final int sceneStateRefreshEpoch;

  int? _findLastAssistantIndex() {
    for (int i = messages.length - 1; i >= 0; i--) {
      if (messages[i].role == MessageRoleView.assistant) {
        return i;
      }
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final topPadding =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 8;

    if (loading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (messages.isEmpty && !generating && liveError == null) {
      return Center(
        child: Padding(
          padding: EdgeInsets.fromLTRB(24, topPadding, 24, 24),
          child: const Text(
            'Send a message to exercise the Rust generation and persistence loop.',
            textAlign: TextAlign.center,
          ),
        ),
      );
    }

    final actionsEnabled = !generating && !loading;
    final lastAssistantIndex = _findLastAssistantIndex();

    return ListView.builder(
      controller: scrollController,
      padding: EdgeInsets.fromLTRB(12, topPadding, 12, 16),
      itemCount: messages.length,
      itemBuilder: (context, index) {
        final message = messages[index];
        final isLastAssistant = index == lastAssistantIndex;
        final isSelected = message.id == selectedMessageId;
        return MessageBubble(
          key: ValueKey(message.id),
          message: message,
          isSelected: isSelected,
          onTap: () => onSelectMessage?.call(message.id),
          liveAssistantId: liveAssistantId,
          liveReasoning: liveReasoning,
          liveText: liveText,
          liveToolName: liveToolName,
          liveToolState: liveToolState,
          liveError: liveError,
          actionsEnabled: actionsEnabled,
          isLastAssistantMessage: isLastAssistant,
          isHighlighted: message.id == highlightedMessageId,
          core: core,
          characterName: characterName,
          characterAssetId: characterAssetId,
          tokenUsageText: (isLastAssistant || message.id == liveAssistantId)
              ? tokenUsageText
              : null,
          sceneStateRefreshEpoch: sceneStateRefreshEpoch,
          onEdit: message.role == MessageRoleView.user
              ? () => onEdit(message)
              : null,
          onRegenerate: message.role == MessageRoleView.assistant
              ? () => onRegenerate(message)
              : null,
          onRetry: message.role == MessageRoleView.assistant
              ? () => onRetry(message)
              : null,
          onDelete: () => onDelete(message),
          onQuote: onQuote,
          onContinue:
              message.role == MessageRoleView.assistant && onContinue != null
              ? () => onContinue!(message)
              : null,
          variantInfo: variantInfoByMessage[message.id],
          onSelectVariant: onSelectVariant,
        );
      },
    );
  }
}
