import 'package:flutter/material.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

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
      extendBodyBehindAppBar: true,
      appBar: const KeAppBar(title: 'Prompt preview'),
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
    final tokens = context.keTokens;
    final topPadding =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 8;
    final bottomPadding = MediaQuery.viewPaddingOf(context).bottom + 24;

    if (entries.isEmpty) {
      return Center(
        child: Padding(
          padding: EdgeInsets.fromLTRB(24, topPadding, 24, 24),
          child: const Text('The canonical prompt is empty.'),
        ),
      );
    }
    return ListView.separated(
      padding: EdgeInsets.fromLTRB(
        tokens.spacing.md,
        topPadding,
        tokens.spacing.md,
        bottomPadding,
      ),
      itemCount: entries.length,
      separatorBuilder: (context, index) => SizedBox(height: tokens.spacing.sm),
      itemBuilder: (context, index) {
        final entry = entries[index];
        if (entry.source == 'history_truncation') {
          return _buildTruncationBanner(entry);
        }
        return KeCard(
          padding: EdgeInsets.all(tokens.spacing.md),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  Chip(label: Text(_roleLabel(entry.role))),
                  Chip(label: Text(_sourceLabel(entry))),
                  Chip(label: Text('~${entry.estimatedTokens} tokens')),
                ],
              ),
              SizedBox(height: tokens.spacing.sm),
              SelectableText(
                entry.content,
                style: tokens.typography.body.copyWith(
                  color: tokens.colors.textPrimary,
                ),
              ),
            ],
          ),
        );
      },
    );
  }

  Widget _buildTruncationBanner(PromptInspectionEntryView entry) {
    return Container(
      key: const ValueKey('history_truncation_banner'),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      decoration: BoxDecoration(
        color: const Color(0xFFFFF8E1),
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: const Color(0xFFE6A817)),
      ),
      child: Row(
        children: [
          const Icon(Icons.content_cut, size: 18, color: Color(0xFF8A6D3B)),
          const SizedBox(width: 10),
          Expanded(
            child: SelectableText(
              entry.content,
              style: const TextStyle(
                color: Color(0xFF5D4A1F),
                fontWeight: FontWeight.w500,
              ),
            ),
          ),
        ],
      ),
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
      'scene_state' => 'Scene State',
      'custom' => 'Custom prompt',
      'example_dialogue' => 'Example dialogue',
      'conversation' => 'Conversation',
      'current_user' => 'Current user',
      'history_truncation' => 'History truncation',
      _ => entry.source,
    };
    return entry.sourceName == null ? source : '$source · ${entry.sourceName}';
  }
}
