import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/conversations/archived_conversations_page.dart';
import 'package:kevera_next/conversations/backup_restore_dialogs.dart';
import 'package:kevera_next/logging/log_viewer_page.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/display_settings_page.dart';
import 'package:kevera_next/settings/mcp_servers_page.dart';
import 'package:kevera_next/settings/model_tasks_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class SettingsPage extends StatefulWidget {
  const SettingsPage({
    super.key,
    required this.core,
    required this.credentialStore,
    this.displaySettings,
    this.documentBridge,
    this.onRestored,
  });

  final KeveraCore core;
  final ProviderProfileCredentialStore credentialStore;
  final DisplaySettingsController? displaySettings;
  final DocumentPlatformBridge? documentBridge;
  final VoidCallback? onRestored;

  @override
  State<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends State<SettingsPage> {
  String? _providerSubtitle;
  int _connectedMcpServers = 0;
  late final DisplaySettingsController _displaySettings =
      widget.displaySettings ?? DisplaySettingsController(widget.core);

  @override
  void initState() {
    super.initState();
    _refreshSubtitles();
  }

  Future<void> _refreshSubtitles() async {
    try {
      final profiles = await widget.core.listProviderProfiles();
      final active = profiles.where((p) => p.isActive).firstOrNull;
      if (mounted) {
        setState(() {
          _providerSubtitle = active == null
              ? null
              : '${active.displayName} (${active.model})';
        });
      }
    } catch (_) {}

    try {
      final servers = await widget.core.listMcpServers();
      final connected = servers
          .where((s) => s.state == McpConnectionStateView.connected)
          .length;
      if (mounted) {
        setState(() {
          _connectedMcpServers = connected;
        });
      }
    } catch (_) {}
  }

  void _showSnackbar(BuildContext context, String message) {
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final l10n = context.l10n;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(title: l10n.settings, automaticallyImplyLeading: false),
      body: ListView(
        padding: EdgeInsets.fromLTRB(
          0,
          MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 12,
          0,
          tokens.sizes.tabHeight + 32,
        ),
        children: [
          KeListGroup(
            header: l10n.aiAndTools,
            children: [
              KeListRow(
                title: l10n.modelSettings,
                subtitle: l10n.modelSettingsSubtitle,
                onTap: () async {
                  await Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => ModelTasksPage(
                        core: widget.core,
                        credentialStore: widget.credentialStore,
                      ),
                    ),
                  );
                  if (mounted) _refreshSubtitles();
                },
              ),
              KeListRow(
                leading: Icon(
                  Icons.smart_toy_outlined,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.modelProvider,
                subtitle: _providerSubtitle ?? l10n.noProviderSelected,
                onTap: () async {
                  await Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => ProviderProfilesPage(
                        core: widget.core,
                        credentialStore: widget.credentialStore,
                      ),
                    ),
                  );
                  if (mounted) _refreshSubtitles();
                },
              ),
              KeListRow(
                leading: Icon(
                  Icons.extension_outlined,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.mcpTools,
                subtitle: _connectedMcpServers > 0
                    ? l10n.connectedCount(_connectedMcpServers)
                    : l10n.mcpServersSubtitle,
                onTap: () async {
                  await Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => McpServersPage(core: widget.core),
                    ),
                  );
                  if (mounted) _refreshSubtitles();
                },
              ),
            ],
          ),
          KeListGroup(
            header: l10n.displayAndAppearance,
            children: [
              KeListRow(
                leading: Icon(
                  Icons.palette_outlined,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.display,
                subtitle: l10n.displaySubtitle,
                onTap: () => Navigator.push(
                  context,
                  MaterialPageRoute<void>(
                    builder: (_) =>
                        DisplaySettingsPage(controller: _displaySettings),
                  ),
                ),
              ),
            ],
          ),
          KeListGroup(
            header: l10n.roleplayAndPersonas,
            children: [
              KeListRow(
                leading: Icon(
                  Icons.person_outline,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.userPersonas,
                onTap: () {
                  Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => RpLibraryPage(
                        core: widget.core,
                        credentialStore: widget.credentialStore,
                        documentBridge: widget.documentBridge,
                        initialTab: 1,
                        title: l10n.personas,
                      ),
                    ),
                  );
                },
              ),
              KeListRow(
                leading: Icon(
                  Icons.tune_outlined,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.promptPresets,
                onTap: () {
                  Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => RpLibraryPage(
                        core: widget.core,
                        credentialStore: widget.credentialStore,
                        documentBridge: widget.documentBridge,
                        initialTab: 2,
                        title: l10n.promptPresets,
                      ),
                    ),
                  );
                },
              ),
            ],
          ),
          KeListGroup(
            header: l10n.dataAndConversations,
            children: [
              KeListRow(
                leading: Icon(
                  Icons.archive_outlined,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.archivedChats,
                onTap: () {
                  Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => ArchivedConversationsPage(
                        core: widget.core,
                        credentialStore: widget.credentialStore,
                      ),
                    ),
                  );
                },
              ),
              KeListRow(
                leading: Icon(
                  Icons.backup_outlined,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.backupKevera,
                onTap: () => unawaited(
                  handleBackupDialog(
                    context: context,
                    core: widget.core,
                    onMessage: (msg) => _showSnackbar(context, msg),
                  ),
                ),
              ),
              KeListRow(
                leading: Icon(
                  Icons.settings_backup_restore_outlined,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.restoreKevera,
                onTap: () => unawaited(
                  handleRestoreDialog(
                    context: context,
                    core: widget.core,
                    onRestored: () async {
                      await _displaySettings.load();
                      if (!mounted) return;
                      await _refreshSubtitles();
                      if (mounted) widget.onRestored?.call();
                    },
                    onMessage: (msg) => _showSnackbar(context, msg),
                    documentBridge: widget.documentBridge,
                  ),
                ),
              ),
            ],
          ),
          KeListGroup(
            header: l10n.diagnostics,
            children: [
              KeListRow(
                leading: Icon(
                  Icons.article_outlined,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.logs,
                onTap: () {
                  Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => LogViewerPage(
                        core: widget.core,
                        documentBridge: widget.documentBridge,
                      ),
                    ),
                  );
                },
              ),
            ],
          ),
          KeListGroup(
            header: l10n.system,
            children: [
              KeListRow(
                leading: Icon(
                  Icons.info_outline,
                  color: tokens.colors.textSecondary,
                ),
                title: l10n.appTitle,
                subtitle: l10n.platformSummary,
                trailing: Text(
                  l10n.appVersion('1.0.0'),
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
