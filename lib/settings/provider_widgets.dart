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
  Widget build(BuildContext context) => CircleAvatar(
    backgroundColor: Theme.of(context).colorScheme.secondaryContainer,
    foregroundColor: Theme.of(context).colorScheme.onSecondaryContainer,
    child: Icon(switch (kind) {
      'gemini' => Icons.auto_awesome_outlined,
      'claude' => Icons.psychology_outlined,
      _ => Icons.hub_outlined,
    }),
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
        child: Material(
          type: MaterialType.transparency,
          child: ExpansionTile(
            title: Text(title),
            subtitle: description == null ? null : Text(description!),
            initiallyExpanded: initiallyExpanded,
            maintainState: true,
            shape: const Border(),
            collapsedShape: const Border(),
            childrenPadding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
            children: children,
          ),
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
          child: Material(
            type: MaterialType.transparency,
            child: Column(children: children),
          ),
        ),
      ],
    );
  }
}
