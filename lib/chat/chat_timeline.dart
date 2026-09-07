import 'package:kevera_next/ui_kit/ui_kit.dart';
import 'package:flutter/material.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/chat/swipe_variant_info.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/core.dart';

class ChatTimeline extends StatelessWidget {
  const ChatTimeline({
    required this.scrollController,
    this.contentPadding = const EdgeInsets.all(16),
    this.anchorMessageId,
    this.anchorKey,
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

  final EdgeInsets contentPadding;
  final ScrollController scrollController;
  final String? anchorMessageId;
  final Key? anchorKey;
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
    if (loading) {
      return const Center(child: KeActivityIndicator());
    }
    if (messages.isEmpty && !generating && liveError == null) {
      return Center(
        child: Padding(
          padding: contentPadding,
          child: Text(context.l10n.chatEmptyHint, textAlign: TextAlign.center),
        ),
      );
    }

    final actionsEnabled = !generating && !loading;
    final lastAssistantIndex = _findLastAssistantIndex();

    Widget buildMessage(BuildContext context, int index) {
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
    }

    final anchorIndex = anchorMessageId == null
        ? -1
        : messages.indexWhere((message) => message.id == anchorMessageId);
    if (anchorIndex < 0 || anchorKey == null) {
      return ListView.builder(
        // The newest message starts at offset zero even when older heights
        // are only estimates from the lazy sliver.
        reverse: true,
        controller: scrollController,
        padding: contentPadding,
        itemCount: messages.length,
        findChildIndexCallback: (key) {
          final index = messages.indexWhere(
            (message) => ValueKey(message.id) == key,
          );
          return index < 0 ? null : messages.length - index - 1;
        },
        itemBuilder: (context, index) =>
            buildMessage(context, messages.length - index - 1),
      );
    }
    // Slivers before the center grow upwards, so offset zero opens the target
    // without measuring or eagerly building the preceding conversation.
    return CustomScrollView(
      controller: scrollController,
      center: anchorKey,
      slivers: [
        SliverPadding(
          padding: contentPadding.copyWith(bottom: 0),
          sliver: SliverList.builder(
            itemCount: anchorIndex,
            itemBuilder: (context, index) =>
                buildMessage(context, anchorIndex - index - 1),
          ),
        ),
        SliverPadding(
          key: anchorKey,
          padding: contentPadding,
          sliver: SliverList.builder(
            itemCount: messages.length - anchorIndex,
            itemBuilder: (context, index) =>
                buildMessage(context, anchorIndex + index),
          ),
        ),
      ],
    );
  }
}
