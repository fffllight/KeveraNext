import 'package:flutter/material.dart';
import 'package:kevera_next/src/rust/api/core.dart';

class PromptPreviewPage extends StatelessWidget {
  const PromptPreviewPage({
    required this.core,
    required this.conversationId,
    required this.currentUserInput,
    super.key,
  });

  final KeveraCore core;
  final String conversationId;
  final String currentUserInput;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Prompt preview')),
      body: FutureBuilder<PromptInspectionView>(
        future: core.previewPrompt(
          conversationId: conversationId,
          currentUserInput: currentUserInput,
        ),
        builder: (context, snapshot) {
          if (snapshot.connectionState != ConnectionState.done) {
            return const Center(child: CircularProgressIndicator());
          }
          if (snapshot.hasError) {
            return const Center(child: Text('Could not build prompt preview.'));
          }
          final entries = snapshot.data!.entries;
          return PromptPreviewEntriesView(entries: entries);
        },
      ),
    );
  }
}

class PromptPreviewEntriesView extends StatelessWidget {
  const PromptPreviewEntriesView({required this.entries, super.key});

  final List<PromptInspectionEntryView> entries;

  @override
  Widget build(BuildContext context) {
    if (entries.isEmpty) {
      return const Center(child: Text('The canonical prompt is empty.'));
    }
    return ListView.separated(
      padding: const EdgeInsets.all(16),
      itemCount: entries.length,
      separatorBuilder: (context, index) => const SizedBox(height: 12),
      itemBuilder: (context, index) {
        final entry = entries[index];
        return Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    Chip(label: Text(_roleLabel(entry.role))),
                    Chip(label: Text(_sourceLabel(entry))),
                  ],
                ),
                const SizedBox(height: 8),
                SelectableText(entry.content),
              ],
            ),
          ),
        );
      },
    );
  }

  static String _roleLabel(PromptMessageRoleView role) => switch (role) {
    PromptMessageRoleView.system => 'System',
    PromptMessageRoleView.user => 'User',
    PromptMessageRoleView.assistant => 'Assistant',
  };

  static String _sourceLabel(PromptInspectionEntryView entry) {
    final source = switch (entry.source) {
      'system' => 'System',
      'character' => 'Character',
      'persona' => 'Persona',
      'scenario' => 'Scenario',
      'custom' => 'Custom prompt',
      'example_dialogue' => 'Example dialogue',
      'conversation' => 'Conversation',
      'current_user' => 'Current user',
      _ => entry.source,
    };
    return entry.sourceName == null ? source : '$source · ${entry.sourceName}';
  }
}
