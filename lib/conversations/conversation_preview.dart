import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';

String? localizedConversationPreview(
  AppLocalizations l10n,
  ConversationSummaryView summary,
) {
  final text = summary.lastMessagePreview?.trim();
  if (text != null && text.isNotEmpty) return text;

  return switch (summary.lastMessagePreviewCode) {
    'generation_failed' => l10n.generationFailed,
    'generation_interrupted' => l10n.conversationPreviewGenerationInterrupted,
    'generation_cancelled' => l10n.conversationPreviewGenerationCancelled,
    'image_count' => l10n.conversationPreviewImageCount(
      summary.lastMessagePreviewImageCount ?? 0,
    ),
    _ => null,
  };
}
