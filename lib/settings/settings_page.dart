import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/conversations/archived_conversations_page.dart';
import 'package:kevera_next/conversations/backup_restore_dialogs.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/logging/log_viewer_page.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/settings/about_page.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/display_settings_page.dart';
import 'package:kevera_next/settings/mcp_servers_page.dart';
import 'package:kevera_next/settings/model_tasks_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/settings/settings_icon.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/mcp.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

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
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled('Settings provider', error, stack);
    }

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
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled('Settings MCP', error, stack);
    }
  }

  void _showSnackbar(BuildContext context, String message) {
    showKeNotice(context, message);
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final l10n = context.l10n;

    return Scaffold(
      body: CustomScrollView(
        slivers: [
          KeLargeTitleHeader(title: l10n.settings),
          SliverPadding(
            padding: EdgeInsets.only(bottom: tokens.sizes.tabHeight + 32),
            sliver: SliverList.list(
              children: [
                KeListGroup(
                  header: l10n.aiAndTools,
                  children: [
                    KeListRow(
                      leading: const SettingsIcon(
                        LucideIcons.slidersHorizontal,
                      ),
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
                      leading: const SettingsIcon(LucideIcons.network),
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
                      leading: const SettingsIcon(LucideIcons.plug),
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
                      leading: const SettingsIcon(LucideIcons.palette),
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
                      leading: const SettingsIcon(LucideIcons.user),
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
                      leading: const SettingsIcon(LucideIcons.fileSliders),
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
                      leading: const SettingsIcon(LucideIcons.archive),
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
                      leading: const SettingsIcon(LucideIcons.upload),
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
                      leading: const SettingsIcon(LucideIcons.download),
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
                      leading: const SettingsIcon(LucideIcons.fileText),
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
                      leading: const SettingsIcon(LucideIcons.info),
                      title: l10n.about,
                      subtitle: l10n.appTitle,
                      onTap: () => Navigator.of(context).push(
                        MaterialPageRoute<void>(
                          builder: (_) => const AboutPage(),
                        ),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
