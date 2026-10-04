import 'package:flutter/material.dart';
import 'package:kevera_next/chat/live_message_projection.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/chat/swipe_variant_info.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class ChatTimeline extends StatelessWidget {
  static final _noLiveUpdates = Listenable.merge(const []);

  const ChatTimeline({
    required this.scrollController,
    this.contentPadding = const EdgeInsets.all(16),
    this.anchorMessageId,
    this.anchorKey,
    required this.messages,
    required this.loading,
    required this.generating,
    required this.liveAssistantId,
    required this.live,
    required this.onEdit,
    required this.onRegenerate,
    required this.onRetry,
    required this.onDelete,
    this.onQuote,
    this.onBranch,
    this.core,
    this.characterName,
    this.characterAssetId,
    this.onContinue,
    this.variantInfoByMessage = const {},
    this.onSelectVariant,
    this.highlightedMessageId,
    this.selectedMessageId,
    this.onSelectMessage,
    this.showSceneStateChanges = false,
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
  final LiveMessageProjection live;
  final String? highlightedMessageId;
  final String? selectedMessageId;
  final ValueChanged<String>? onSelectMessage;
  final ValueChanged<MessageView> onEdit;
  final ValueChanged<MessageView> onRegenerate;
  final ValueChanged<MessageView> onRetry;
  final ValueChanged<MessageView> onDelete;
  final ValueChanged<String>? onQuote;
  final ValueChanged<MessageView>? onBranch;
  final KeveraCore? core;
  final String? characterName;
  final String? characterAssetId;
  final ValueChanged<MessageView>? onContinue;
  final Map<String, SwipeVariantInfo> variantInfoByMessage;
  final ValueChanged<String>? onSelectVariant;
  final bool showSceneStateChanges;
  final int sceneStateRefreshEpoch;

  String? _tokenUsageText(BuildContext context) {
    if (live.totalTokens != null) {
      if (live.inputTokens != null && live.outputTokens != null) {
        return context.l10n.tokenUsageBreakdown(
          live.totalTokens.toString(),
          live.inputTokens.toString(),
          live.outputTokens.toString(),
        );
      }
      return context.l10n.tokenCount(live.totalTokens.toString());
    }
    return null;
  }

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
    if (messages.isEmpty && !generating && live.error == null) {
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
      Widget bubble(BuildContext context) => MessageBubble(
        key: ValueKey(message.id),
        message: message,
        isSelected: isSelected,
        onTap: () => onSelectMessage?.call(message.id),
        liveAssistantId: liveAssistantId,
        liveReasoning: message.id == liveAssistantId ? live.reasoning : '',
        liveText: message.id == liveAssistantId ? live.text : '',
        liveToolName: message.id == liveAssistantId ? live.toolName : null,
        liveToolState: message.id == liveAssistantId ? live.toolState : null,
        liveError: message.id == liveAssistantId ? live.error : null,
        actionsEnabled: actionsEnabled,
        isLastAssistantMessage: isLastAssistant,
        isHighlighted: message.id == highlightedMessageId,
        core: core,
        characterName: characterName,
        characterAssetId: characterAssetId,
        tokenUsageText: (isLastAssistant || message.id == liveAssistantId)
            ? _tokenUsageText(context)
            : null,
        showSceneStateChanges: showSceneStateChanges,
        sceneStateRefreshEpoch: sceneStateRefreshEpoch,
        onEdit: () => onEdit(message),
        onRegenerate: message.role == MessageRoleView.assistant
            ? () => onRegenerate(message)
            : null,
        onRetry: message.role == MessageRoleView.assistant
            ? () => onRetry(message)
            : null,
        onDelete: () => onDelete(message),
        onBranch: onBranch == null ? null : () => onBranch!(message),
        onQuote: onQuote,
        onContinue:
            message.role == MessageRoleView.assistant && onContinue != null
            ? () => onContinue!(message)
            : null,
        variantInfo: variantInfoByMessage[message.id],
        onSelectVariant: onSelectVariant,
      );
      // Keep code-block/selection state when the live row becomes persisted.
      return ListenableBuilder(
        key: ValueKey(message.id),
        listenable: message.id == liveAssistantId ? live : _noLiveUpdates,
        builder: (context, _) => bubble(context),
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
