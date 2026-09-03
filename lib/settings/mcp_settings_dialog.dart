import 'package:flutter/material.dart';
import 'package:kevera_next/src/rust/api/core.dart';

class McpSettingsInput {
  const McpSettingsInput({
    required this.enabled,
    required this.serverUrl,
    required this.disconnect,
    this.allowInsecureHttp = false,
  });

  final bool enabled;
  final String serverUrl;
  final bool disconnect;
  final bool allowInsecureHttp;
}

class McpSettingsDialog extends StatefulWidget {
  const McpSettingsDialog({required this.current, super.key});

  final McpStatusView current;

  @override
  State<McpSettingsDialog> createState() => _McpSettingsDialogState();
}

class _McpSettingsDialogState extends State<McpSettingsDialog> {
  late bool _enabled;
  late final TextEditingController _serverUrl;
  late bool _allowInsecureHttp;

  @override
  void initState() {
    super.initState();
    _enabled = widget.current.enabled;
    _serverUrl = TextEditingController(text: widget.current.serverUrl);
    _allowInsecureHttp = widget.current.allowInsecureHttp;
  }

  @override
  void dispose() {
    _serverUrl.dispose();
    super.dispose();
  }

  String get _statusText => switch (widget.current.state) {
    McpConnectionStateView.disabled => 'Disabled',
    McpConnectionStateView.disconnected => 'Disconnected',
    McpConnectionStateView.connecting => 'Connecting…',
    McpConnectionStateView.connected =>
      'Connected — ${widget.current.toolCount} tools${widget.current.protocolVersion == null ? '' : ' — MCP ${widget.current.protocolVersion}'}',
    McpConnectionStateView.error => widget.current.error ?? 'Connection failed',
  };

  @override
  Widget build(BuildContext context) {
    final canSave = !_enabled || _serverUrl.text.trim().isNotEmpty;
    return AlertDialog(
      title: const Text('MCP'),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: const Text('Enabled'),
              value: _enabled,
              onChanged: (value) => setState(() => _enabled = value),
            ),
            const SizedBox(height: 8),
            TextField(
              controller: _serverUrl,
              enabled: _enabled,
              keyboardType: TextInputType.url,
              autocorrect: false,
              onChanged: (_) => setState(() {}),
              decoration: const InputDecoration(
                labelText: 'Streamable HTTP server URL',
                hintText: 'http://10.0.2.2:8000/mcp',
                border: OutlineInputBorder(),
              ),
            ),
            if (_enabled)
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                dense: true,
                title: const Text('Allow insecure HTTP'),
                subtitle: _allowInsecureHttp
                    ? Text(
                        'MCP traffic will not be encrypted.',
                        style: TextStyle(
                          color: Theme.of(context).colorScheme.error,
                        ),
                      )
                    : null,
                value: _allowInsecureHttp,
                onChanged: (v) =>
                    setState(() => _allowInsecureHttp = v ?? false),
              ),
            const SizedBox(height: 12),
            Text(_statusText, style: Theme.of(context).textTheme.bodySmall),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
        if (widget.current.state == McpConnectionStateView.connected)
          TextButton(
            onPressed: () => Navigator.pop(
              context,
              McpSettingsInput(
                enabled: widget.current.enabled,
                serverUrl: widget.current.serverUrl,
                disconnect: true,
              ),
            ),
            child: const Text('Disconnect'),
          ),
        FilledButton(
          onPressed: canSave
              ? () => Navigator.pop(
                  context,
                  McpSettingsInput(
                    enabled: _enabled,
                    serverUrl: _serverUrl.text.trim(),
                    disconnect: false,
                    allowInsecureHttp: _allowInsecureHttp,
                  ),
                )
              : null,
          child: Text(_enabled ? 'Save & connect' : 'Save'),
        ),
      ],
    );
  }
}
