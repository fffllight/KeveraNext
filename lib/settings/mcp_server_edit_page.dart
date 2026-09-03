import 'package:flutter/material.dart';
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
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Server name cannot be empty.')),
      );
      return;
    }
    if (serverUrl.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Server URL cannot be empty.')),
      );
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
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('Failed to save server: $e')));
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
        title: isEditing ? 'Edit MCP Server' : 'New MCP Server',
        actions: [
          KeButton(
            label: _saving ? 'Saving...' : 'Save',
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
            header: 'Server Settings',
            children: [
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                child: TextField(
                  controller: _displayNameController,
                  decoration: const InputDecoration(
                    labelText: 'Server Name',
                    hintText: 'e.g. Local MCP, Weather Tools',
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
                  decoration: const InputDecoration(
                    labelText: 'Streamable HTTP Endpoint',
                    hintText: 'https://example.com/mcp',
                    border: InputBorder.none,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),
          KeListGroup(
            header: 'Options',
            children: [
              SwitchListTile(
                title: const Text('Enabled'),
                subtitle: const Text(
                  'Allow connecting and using tools from this server',
                ),
                value: _enabled,
                onChanged: (val) {
                  setState(() {
                    _enabled = val;
                  });
                },
              ),
              SwitchListTile(
                title: const Text('Allow Insecure HTTP'),
                subtitle: const Text('Permit unencrypted http:// connections'),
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
