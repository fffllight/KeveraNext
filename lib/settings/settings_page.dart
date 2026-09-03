import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/conversations/archived_conversations_page.dart';
import 'package:kevera_next/conversations/backup_restore_dialogs.dart';
import 'package:kevera_next/settings/mcp_settings_dialog.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_settings_dialog.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class SettingsPage extends StatelessWidget {
  const SettingsPage({
    super.key,
    required this.core,
    required this.credentialStore,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;

  void _showSnackbar(BuildContext context, String message) {
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }

  Future<void> _showProviderSettings(BuildContext context) async {
    try {
      final current = await core.providerSummary();
      final storedOpenAi = await credentialStore.read(
        StoredProviderKind.openAiCompatible,
      );
      final storedGemini = await credentialStore.read(
        StoredProviderKind.gemini,
      );
      if (!context.mounted) return;
      final input = await showDialog<ProviderSettingsInput>(
        context: context,
        builder: (context) => ProviderSettingsDialog(
          current: current,
          storedOpenAi: storedOpenAi,
          storedGemini: storedGemini,
        ),
      );
      if (input == null || !context.mounted) return;

      final savedForKind = switch (input.kind) {
        ProviderKindView.openAiCompatible => storedOpenAi,
        ProviderKindView.gemini => storedGemini,
        ProviderKindView.mock => null,
      };
      final apiKey = input.apiKey.isNotEmpty
          ? input.apiKey
          : (savedForKind?.apiKey ?? '');

      switch (input.kind) {
        case ProviderKindView.mock:
          await core.useMockProvider();
        case ProviderKindView.openAiCompatible:
          await core.configureOpenAiCompatible(
            baseUrl: input.baseUrl,
            apiKey: apiKey,
            model: input.model,
            allowInsecureHttp: input.allowInsecureHttp,
          );
        case ProviderKindView.gemini:
          await core.configureGemini(apiKey: apiKey, model: input.model);
      }
      await core.configurePromptBudget(
        contextWindowTokens: input.contextWindowTokens != null
            ? BigInt.from(input.contextWindowTokens!)
            : null,
        responseReserveTokens: input.responseReserveTokens != null
            ? BigInt.from(input.responseReserveTokens!)
            : null,
      );

      if (input.kind == ProviderKindView.mock) {
        await credentialStore.select(StoredProviderKind.mock);
      } else {
        await credentialStore.write(
          StoredProviderConfig(
            kind: input.kind == ProviderKindView.gemini
                ? StoredProviderKind.gemini
                : StoredProviderKind.openAiCompatible,
            baseUrl: input.baseUrl,
            apiKey: apiKey,
            model: input.model,
            allowInsecureHttp: input.allowInsecureHttp,
            contextWindowTokens: input.contextWindowTokens,
            responseReserveTokens: input.responseReserveTokens,
          ),
        );
      }
      if (context.mounted) {
        _showSnackbar(context, 'Provider updated');
      }
    } on Object catch (e) {
      if (context.mounted) {
        _showSnackbar(context, 'Could not update provider: $e');
      }
    }
  }

  Future<void> _showMcpSettings(BuildContext context) async {
    try {
      final current = await core.mcpStatus();
      if (!context.mounted) return;
      final input = await showDialog<McpSettingsInput>(
        context: context,
        builder: (context) => McpSettingsDialog(current: current),
      );
      if (input == null || !context.mounted) return;

      if (input.disconnect) {
        await core.disconnectMcp();
      } else {
        await core.configureMcp(
          enabled: input.enabled,
          serverUrl: input.serverUrl,
          allowInsecureHttp: input.allowInsecureHttp,
        );
        if (input.enabled) {
          await core.connectMcp();
        }
      }
      if (context.mounted) {
        _showSnackbar(context, 'MCP settings updated');
      }
    } on Object catch (e) {
      if (context.mounted) {
        _showSnackbar(context, 'Could not update MCP settings: $e');
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: const KeAppBar(
        title: 'Settings',
        automaticallyImplyLeading: false,
      ),
      body: ListView(
        padding: EdgeInsets.fromLTRB(
          0,
          MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 12,
          0,
          tokens.sizes.tabHeight + 32,
        ),
        children: [
          KeListGroup(
            header: 'AI & Tools',
            children: [
              KeListRow(
                leading: Icon(
                  Icons.smart_toy_outlined,
                  color: tokens.colors.accent,
                ),
                title: 'Model Provider',
                subtitle: 'OpenAI-compatible, Gemini, or Mock',
                onTap: () => _showProviderSettings(context),
              ),
              KeListRow(
                leading: Icon(
                  Icons.extension_outlined,
                  color: tokens.colors.accent,
                ),
                title: 'MCP Tools',
                subtitle: 'Model Context Protocol connections',
                onTap: () => _showMcpSettings(context),
              ),
            ],
          ),
          KeListGroup(
            header: 'Data & Conversations',
            children: [
              KeListRow(
                leading: Icon(
                  Icons.archive_outlined,
                  color: tokens.colors.accent,
                ),
                title: 'Archived Chats',
                subtitle: 'View and restore archived conversations',
                onTap: () {
                  Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => ArchivedConversationsPage(
                        core: core,
                        credentialStore: credentialStore,
                      ),
                    ),
                  );
                },
              ),
              KeListRow(
                leading: Icon(
                  Icons.backup_outlined,
                  color: tokens.colors.accent,
                ),
                title: 'Backup Kevera',
                subtitle: 'Export conversations & RP library to local file',
                onTap: () => unawaited(
                  handleBackupDialog(
                    context: context,
                    core: core,
                    onMessage: (msg) => _showSnackbar(context, msg),
                  ),
                ),
              ),
              KeListRow(
                leading: Icon(
                  Icons.settings_backup_restore_outlined,
                  color: tokens.colors.accent,
                ),
                title: 'Restore Kevera',
                subtitle: 'Restore from a previous backup file',
                onTap: () => unawaited(
                  handleRestoreDialog(
                    context: context,
                    core: core,
                    onRestored: () async {},
                    onMessage: (msg) => _showSnackbar(context, msg),
                  ),
                ),
              ),
            ],
          ),
          KeListGroup(
            header: 'System',
            children: [
              KeListRow(
                leading: Icon(
                  Icons.info_outline,
                  color: tokens.colors.textSecondary,
                ),
                title: 'Kevera Next',
                subtitle: 'Android 17 / HyperOS 4 • Rust Core',
                trailing: Text(
                  'v1.0.0',
                  style: tokens.typography.subheadline.copyWith(
                    color: tokens.colors.textTertiary,
                  ),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
