import 'package:flutter/material.dart';
import 'package:kevera_next/settings/mcp_server_edit_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class McpServersPage extends StatefulWidget {
  const McpServersPage({super.key, required this.core});

  final KeveraCore core;

  @override
  State<McpServersPage> createState() => _McpServersPageState();
}

class _McpServersPageState extends State<McpServersPage> {
  List<McpServerView> _servers = [];
  bool _loading = true;
  String? _connectingServerId;

  @override
  void initState() {
    super.initState();
    _refresh();
  }

  Future<void> _refresh() async {
    try {
      final list = await widget.core.listMcpServers();
      if (mounted) {
        setState(() {
          _servers = list;
          _loading = false;
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _loading = false;
        });
      }
    }
  }

  Future<void> _connect(McpServerView server) async {
    setState(() {
      _connectingServerId = server.id;
    });
    try {
      final res = await widget.core.connectMcpServer(id: server.id);
      await _refresh();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              'Connected to ${server.displayName} (${res.toolCount} tools)',
            ),
          ),
        );
      }
    } catch (e) {
      await _refresh();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Failed to connect to ${server.displayName}: $e'),
          ),
        );
      }
    } finally {
      if (mounted) {
        setState(() {
          _connectingServerId = null;
        });
      }
    }
  }

  Future<void> _disconnect(McpServerView server) async {
    try {
      await widget.core.disconnectMcpServer(id: server.id);
      await _refresh();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Disconnected from ${server.displayName}')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              'Failed to disconnect from ${server.displayName}: $e',
            ),
          ),
        );
      }
    }
  }

  Future<void> _toggleEnabled(McpServerView server) async {
    try {
      await widget.core.updateMcpServer(
        id: server.id,
        input: McpServerInput(
          displayName: server.displayName,
          serverUrl: server.serverUrl,
          allowInsecureHttp: server.allowInsecureHttp,
          enabled: !server.enabled,
        ),
      );
      await _refresh();
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(SnackBar(content: Text('Could not update server: $e')));
      }
    }
  }

  Future<void> _delete(McpServerView server) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Delete MCP Server'),
        content: Text(
          'Are you sure you want to delete "${server.displayName}"?',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text('Cancel'),
          ),
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(true),
            child: const Text('Delete', style: TextStyle(color: Colors.red)),
          ),
        ],
      ),
    );

    if (confirmed != true) return;

    try {
      await widget.core.deleteMcpServer(id: server.id);
      await _refresh();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Deleted "${server.displayName}"')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(SnackBar(content: Text('Could not delete server: $e')));
      }
    }
  }

  Future<void> _openEdit([McpServerView? server]) async {
    final changed = await Navigator.of(context).push<bool>(
      MaterialPageRoute(
        builder: (_) => McpServerEditPage(core: widget.core, server: server),
      ),
    );
    if (changed == true) {
      await _refresh();
    }
  }

  Widget _buildStateBadge(McpServerView server, KeTokens tokens) {
    Color dotColor;
    String label;

    switch (server.state) {
      case McpConnectionStateView.connected:
        dotColor = Colors.green;
        label = '${server.toolCount} tools';
      case McpConnectionStateView.connecting:
        dotColor = Colors.amber;
        label = 'Connecting';
      case McpConnectionStateView.error:
        dotColor = tokens.colors.danger;
        label = 'Error';
      case McpConnectionStateView.disconnected:
        dotColor = tokens.colors.textSecondary;
        label = 'Disconnected';
      case McpConnectionStateView.disabled:
        dotColor = tokens.colors.textSecondary.withValues(alpha: 0.4);
        label = 'Disabled';
    }

    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Container(
          width: 8,
          height: 8,
          decoration: BoxDecoration(color: dotColor, shape: BoxShape.circle),
        ),
        const SizedBox(width: 6),
        Text(
          label,
          style: tokens.typography.caption.copyWith(
            color: server.state == McpConnectionStateView.error
                ? tokens.colors.danger
                : tokens.colors.textSecondary,
          ),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: 'MCP Servers',
        actions: [
          KeIconButton(
            icon: Icons.add,
            tooltip: 'Add Server',
            onPressed: () => _openEdit(),
          ),
          const SizedBox(width: 8),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              padding: EdgeInsets.fromLTRB(
                0,
                MediaQuery.viewPaddingOf(context).top +
                    tokens.sizes.navHeight +
                    12,
                0,
                32,
              ),
              children: [
                if (_servers.isNotEmpty)
                  KeListGroup(
                    header: 'Servers',
                    children: [
                      for (final s in _servers)
                        KeListRow(
                          leading: Container(
                            width: 36,
                            height: 36,
                            decoration: BoxDecoration(
                              color: tokens.colors.surfaceElevated,
                              borderRadius: BorderRadius.circular(
                                tokens.radii.control,
                              ),
                            ),
                            child: Center(
                              child: Container(
                                width: 9,
                                height: 9,
                                decoration: BoxDecoration(
                                  color: switch (s.state) {
                                    McpConnectionStateView.connected =>
                                      tokens.colors.success,
                                    McpConnectionStateView.connecting =>
                                      tokens.colors.accent,
                                    McpConnectionStateView.error =>
                                      tokens.colors.danger,
                                    _ => tokens.colors.textTertiary,
                                  },
                                  shape: BoxShape.circle,
                                ),
                              ),
                            ),
                          ),
                          titleWidget: Row(
                            children: [
                              Expanded(
                                child: Text(
                                  s.displayName,
                                  style: tokens.typography.body.copyWith(
                                    fontWeight: FontWeight.w600,
                                    color: s.enabled
                                        ? tokens.colors.textPrimary
                                        : tokens.colors.textSecondary,
                                  ),
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ),
                              const SizedBox(width: 8),
                              _buildStateBadge(s, tokens),
                            ],
                          ),
                          subtitleWidget: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                s.serverUrl,
                                style: tokens.typography.caption,
                                overflow: TextOverflow.ellipsis,
                              ),
                              if (s.error != null &&
                                  s.state == McpConnectionStateView.error) ...[
                                const SizedBox(height: 2),
                                Text(
                                  s.error!,
                                  style: tokens.typography.caption.copyWith(
                                    color: tokens.colors.danger,
                                  ),
                                  maxLines: 2,
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ],
                            ],
                          ),
                          trailing: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              if (s.enabled)
                                if (s.state == McpConnectionStateView.connected)
                                  KeIconButton(
                                    icon: Icons.link_off_outlined,
                                    tooltip: 'Disconnect',
                                    onPressed: () => _disconnect(s),
                                  )
                                else if (_connectingServerId == s.id)
                                  const SizedBox(
                                    width: 44,
                                    height: 44,
                                    child: Center(
                                      child: SizedBox(
                                        width: 18,
                                        height: 18,
                                        child: CircularProgressIndicator(
                                          strokeWidth: 2,
                                        ),
                                      ),
                                    ),
                                  )
                                else
                                  KeIconButton(
                                    icon: Icons.link_outlined,
                                    tooltip: 'Connect',
                                    onPressed: _connectingServerId != null
                                        ? null
                                        : () => _connect(s),
                                  ),
                              KeSwitch(
                                value: s.enabled,
                                semanticLabel: '${s.displayName} enabled',
                                onChanged: (val) => _toggleEnabled(s),
                              ),
                              PopupMenuButton<String>(
                                onSelected: (val) {
                                  if (val == 'edit') {
                                    _openEdit(s);
                                  } else if (val == 'delete') {
                                    _delete(s);
                                  }
                                },
                                itemBuilder: (ctx) => [
                                  const PopupMenuItem(
                                    value: 'edit',
                                    child: Text('Edit'),
                                  ),
                                  PopupMenuItem(
                                    value: 'delete',
                                    child: Text(
                                      'Delete',
                                      style: TextStyle(
                                        color: tokens.colors.danger,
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
                if (_servers.isEmpty)
                  Padding(
                    padding: const EdgeInsets.symmetric(vertical: 32),
                    child: KeEmptyState(
                      icon: Icons.extension_outlined,
                      title: 'No MCP servers configured',
                      message:
                          'Add a server to make tools available to models.',
                      action: KeButton(
                        label: 'Add MCP Server',
                        icon: Icons.add,
                        role: KeButtonRole.secondary,
                        onPressed: () => _openEdit(),
                      ),
                    ),
                  ),
              ],
            ),
    );
  }
}
