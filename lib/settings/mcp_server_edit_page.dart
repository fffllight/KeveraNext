import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class McpServerEditPage extends StatefulWidget {
  const McpServerEditPage({super.key, required this.core, this.server});

  final KeveraCore core;
  final McpServerView? server;

  @override
  State<McpServerEditPage> createState() => _McpServerEditPageState();
}

class _McpServerEditPageState extends State<McpServerEditPage> {
  late final TextEditingController _displayNameController;
  late final TextEditingController _serverUrlController;
  bool _allowInsecureHttp = false;
  bool _enabled = true;
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    final s = widget.server;
    _displayNameController = TextEditingController(text: s?.displayName ?? '');
    _serverUrlController = TextEditingController(text: s?.serverUrl ?? '');
    _allowInsecureHttp = s?.allowInsecureHttp ?? false;
    _enabled = s?.enabled ?? true;
  }

  @override
  void dispose() {
    _displayNameController.dispose();
    _serverUrlController.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final displayName = _displayNameController.text.trim();
    final serverUrl = _serverUrlController.text.trim();

    if (displayName.isEmpty) {
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(SnackBar(content: Text(context.l10n.serverNameRequired)));
      return;
    }
    if (serverUrl.isEmpty) {
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(SnackBar(content: Text(context.l10n.serverUrlRequired)));
      return;
    }

    setState(() {
      _saving = true;
    });

    final input = McpServerInput(
      displayName: displayName,
      serverUrl: serverUrl,
      allowInsecureHttp: _allowInsecureHttp,
      enabled: _enabled,
    );

    try {
      if (widget.server == null) {
        await widget.core.createMcpServer(input: input);
      } else {
        await widget.core.updateMcpServer(id: widget.server!.id, input: input);
      }
      if (mounted) {
        Navigator.of(context).pop(true);
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _saving = false;
        });
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(coreErrorMessage(context.l10n, e))),
        );
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final isEditing = widget.server != null;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: isEditing
            ? context.l10n.editMcpServer
            : context.l10n.newMcpServer,
        actions: [
          KeButton(
            label: _saving ? context.l10n.saving : context.l10n.save,
            role: KeButtonRole.primary,
            onPressed: _saving ? null : _save,
          ),
          const SizedBox(width: 8),
        ],
      ),
      body: ListView(
        padding: EdgeInsets.fromLTRB(
          16,
          MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 12,
          16,
          32,
        ),
        children: [
          KeListGroup(
            header: context.l10n.serverSettings,
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: TextField(
                  controller: _displayNameController,
                  decoration: InputDecoration(
                    labelText: context.l10n.serverName,
                    hintText: context.l10n.serverNameHint,
                    border: InputBorder.none,
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: TextField(
                  controller: _serverUrlController,
                  decoration: InputDecoration(
                    labelText: context.l10n.serverEndpoint,
                    hintText: context.l10n.serverEndpointHint,
                    border: InputBorder.none,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),
          KeListGroup(
            header: context.l10n.options,
            children: [
              SwitchListTile(
                title: Text(context.l10n.enabled),
                subtitle: Text(context.l10n.mcpEnabledSubtitle),
                value: _enabled,
                onChanged: (val) {
                  setState(() {
                    _enabled = val;
                  });
                },
              ),
              SwitchListTile(
                title: Text(context.l10n.allowInsecureHttp),
                subtitle: Text(context.l10n.allowInsecureHttpSubtitle),
                value: _allowInsecureHttp,
                onChanged: (val) {
                  setState(() {
                    _allowInsecureHttp = val;
                  });
                },
              ),
            ],
          ),
        ],
      ),
    );
  }
}
