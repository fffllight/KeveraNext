import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

String providerProtocolLabel(AppLocalizations l10n, String protocol) =>
    switch (protocol) {
      'openai_compatible' => l10n.openAiChatCompletions,
      'openai_responses' => l10n.openAiResponses,
      'gemini' => l10n.googleGemini,
      'gemini_interactions' => l10n.geminiInteractions,
      'gemini_generate_content' => l10n.geminiGenerateContent,
      'claude' || 'claude_messages' => l10n.claudeMessages,
      _ => protocol,
    };

String providerErrorMessage(AppLocalizations l10n, Object error) =>
    error is FormatException ? error.message : coreErrorMessage(l10n, error);

class ProviderAvatar extends StatelessWidget {
  const ProviderAvatar({super.key, required this.kind});
  final String kind;
  @override
  Widget build(BuildContext context) => Container(
    width: context.keTokens.sizes.tapTarget,
    height: context.keTokens.sizes.tapTarget,
    alignment: Alignment.center,
    decoration: BoxDecoration(
      shape: BoxShape.circle,
      color: context.keTokens.colors.secondaryAccent.withValues(alpha: 0.14),
    ),
    child: IconTheme(
      data: IconThemeData(color: context.keTokens.colors.secondaryAccent),
      child: Icon(switch (kind) {
        'gemini' => Icons.auto_awesome_outlined,
        'claude' => Icons.psychology_outlined,
        _ => Icons.hub_outlined,
      }),
    ),
  );
}

class ProviderSection extends StatelessWidget {
  const ProviderSection({
    super.key,
    required this.title,
    required this.children,
    this.description,
    this.collapsible = false,
    this.initiallyExpanded = false,
  });
  final String title;
  final String? description;
  final List<Widget> children;
  final bool collapsible, initiallyExpanded;
  @override
  Widget build(BuildContext context) {
    if (collapsible) {
      return KeCard(
        margin: const EdgeInsets.symmetric(vertical: 8),
        padding: EdgeInsets.zero,
        child: KeDisclosure(
          title: Text(title, style: Theme.of(context).textTheme.titleMedium),
          subtitle: description == null
              ? null
              : Text(
                  description!,
                  style: Theme.of(context).textTheme.bodySmall,
                ),
          initiallyExpanded: initiallyExpanded,
          maintainState: true,
          childrenPadding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
          children: children,
        ),
      );
    }
    return KeListGroup(
      header: title,
      footer: description,
      margin: const EdgeInsets.symmetric(vertical: 8),
      children: [
        Padding(
          padding: const EdgeInsets.all(16),
          child: Column(children: children),
        ),
      ],
    );
  }
}
