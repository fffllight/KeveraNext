import 'package:flutter/material.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

String providerProtocolLabel(String protocol) => switch (protocol) {
  'openai_compatible' => 'OpenAI Chat Completions',
  'openai_responses' => 'OpenAI Responses',
  'gemini' => 'Google Gemini',
  'gemini_interactions' => 'Gemini Interactions',
  'gemini_generate_content' => 'Gemini Generate Content',
  'claude' || 'claude_messages' => 'Claude Messages',
  _ => protocol,
};

String providerErrorMessage(Object error) => switch (error) {
  CoreError() => error.userMessage,
  FormatException() => error.message,
  _ => '操作失败，请重试。',
};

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
