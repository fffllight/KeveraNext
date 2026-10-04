import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/generation.dart';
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
      appBar: KeAppBar(title: context.l10n.promptPreview),
      body: FutureBuilder<PromptInspectionView>(
        future: core.previewPrompt(
          conversationId: conversationId,
          currentUserInput: currentUserInput,
        ),
        builder: (context, snapshot) {
          if (snapshot.connectionState != ConnectionState.done) {
            return const Center(child: KeActivityIndicator());
          }
          if (snapshot.hasError) {
            return Center(child: Text(context.l10n.buildPromptPreviewFailed));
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
          child: Text(context.l10n.canonicalPromptEmpty),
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
        if (entry.source == 'context_summary_pending') {
          return Text(context.l10n.contextSummaryPending);
        }
        if (entry.source == 'history_truncation') {
          return _buildTruncationBanner(context, entry);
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
                  KeChip(label: Text(_roleLabel(context.l10n, entry.role))),
                  KeChip(label: Text(_sourceLabel(context.l10n, entry))),
                  KeChip(
                    label: Text(
                      context.l10n.estimatedTokenCount(
                        entry.estimatedTokens.toString(),
                      ),
                    ),
                  ),
                ],
              ),
              SizedBox(height: tokens.spacing.sm),
              SelectableText(
                selectionControls: cupertinoTextSelectionHandleControls,
                contextMenuBuilder: KeSelectionToolbar.editable,
                magnifierConfiguration:
                    KeSelectionToolbar.magnifierConfiguration,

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

  Widget _buildTruncationBanner(
    BuildContext context,
    PromptInspectionEntryView entry,
  ) {
    final tokens = context.keTokens;
    return Container(
      key: const ValueKey('history_truncation_banner'),
      padding: EdgeInsets.symmetric(
        horizontal: tokens.spacing.lg,
        vertical: tokens.spacing.md,
      ),
      decoration: BoxDecoration(
        color: tokens.colors.warning.withValues(alpha: 0.14),
        borderRadius: BorderRadius.circular(tokens.radii.sm),
        border: Border.all(color: tokens.colors.warning),
      ),
      child: Row(
        children: [
          Icon(Icons.content_cut, size: 18, color: tokens.colors.warning),
          const SizedBox(width: 10),
          Expanded(
            child: SelectableText(
              selectionControls: cupertinoTextSelectionHandleControls,
              contextMenuBuilder: KeSelectionToolbar.editable,
              magnifierConfiguration: KeSelectionToolbar.magnifierConfiguration,

              context.l10n.historyTruncationMessage(
                entry.droppedMessageCount ?? 0,
                (entry.droppedEstimatedTokens ?? BigInt.zero).toString(),
              ),
              style: tokens.typography.body.copyWith(
                color: tokens.colors.warning,
                fontWeight: FontWeight.w500,
              ),
            ),
          ),
        ],
      ),
    );
  }

  static String _roleLabel(AppLocalizations l10n, PromptMessageRoleView role) =>
      switch (role) {
        PromptMessageRoleView.system => l10n.roleSystem,
        PromptMessageRoleView.user => l10n.roleUser,
        PromptMessageRoleView.assistant => l10n.roleAssistant,
      };

  static String _sourceLabel(
    AppLocalizations l10n,
    PromptInspectionEntryView entry,
  ) {
    final source = switch (entry.source) {
      'system' => l10n.roleSystem,
      'character' => l10n.character,
      'persona' => l10n.persona,
      'scenario' => l10n.sourceScenario,
      'scene_state' => l10n.sceneState,
      'custom' => l10n.sourceCustomPrompt,
      'example_dialogue' => l10n.sourceExampleDialogue,
      'conversation' => l10n.sourceConversation,
      'current_user' => l10n.sourceCurrentUser,
      'context_summary' => l10n.contextSummary,
      'history_truncation' => l10n.sourceHistoryTruncation,
      _ => entry.source,
    };
    final detail = switch ((
      entry.sceneSnapshotId,
      entry.sceneAnchorMessageId,
    )) {
      (final snapshotId?, final anchorMessageId?) => l10n.sceneSnapshotAnchor(
        snapshotId,
        anchorMessageId,
      ),
      (final snapshotId?, null) => l10n.sceneSnapshotRoot(snapshotId),
      _ => entry.sourceName,
    };
    return detail == null ? source : '$source · $detail';
  }
}
