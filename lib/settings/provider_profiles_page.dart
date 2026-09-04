import 'package:flutter/material.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profile_edit_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class ProviderProfilesPage extends StatefulWidget {
  const ProviderProfilesPage({
    super.key,
    required this.core,
    required this.credentialStore,
  });

  final KeveraCore core;
  final ProviderProfileCredentialStore credentialStore;

  @override
  State<ProviderProfilesPage> createState() => _ProviderProfilesPageState();
}

class _ProviderProfilesPageState extends State<ProviderProfilesPage> {
  List<ProviderProfileView> _profiles = [];
  bool _isMockActive = false;
  bool _loading = true;
  String? _loadError;

  @override
  void initState() {
    super.initState();
    _refresh();
  }

  Future<void> _refresh() async {
    if (!mounted) return;
    setState(() {
      _loading = true;
      _loadError = null;
    });
    try {
      final list = await widget.core.listProviderProfiles();
      if (!mounted) return;
      setState(() {
        _profiles = list;
        _isMockActive = !list.any((p) => p.isActive);
        _loading = false;
      });
    } on Object {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _loadError = 'Could not load provider profiles.';
      });
    }
  }

  Future<void> _activateProfile(ProviderProfileView profile) async {
    if (profile.isActive) return;
    try {
      final key = await widget.credentialStore.readApiKey(
        profile.id,
        target: ProviderProfileCredentialStore.profileCredentialTarget(
          profile.kind,
          profile.baseUrl,
        ),
      );
      await widget.core.activateProviderProfile(
        id: profile.id,
        apiKey: key ?? '',
      );
      await _refresh();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Activated ${profile.displayName}')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Could not activate provider: $e')),
        );
      }
    }
  }

  Future<void> _switchToMock() async {
    if (_isMockActive) return;
    try {
      await widget.core.useMockProvider();
      await _refresh();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(content: Text('Switched to Mock Provider')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(SnackBar(content: Text('Could not switch to mock: $e')));
      }
    }
  }

  Future<void> _deleteProfile(ProviderProfileView profile) async {
    if (profile.isActive) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Activate another provider before deleting this one.'),
        ),
      );
      return;
    }

    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Delete Provider'),
        content: Text(
          'Are you sure you want to delete "${profile.displayName}"?',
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
      await widget.core.deleteProviderProfile(id: profile.id);
      await widget.credentialStore.deleteApiKey(profile.id);
      await _refresh();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Deleted "${profile.displayName}"')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Could not delete provider: $e')),
        );
      }
    }
  }

  Future<void> _openEditPage([ProviderProfileView? profile]) async {
    final changed = await Navigator.of(context).push<bool>(
      MaterialPageRoute(
        builder: (_) => ProviderProfileEditPage(
          core: widget.core,
          credentialStore: widget.credentialStore,
          profile: profile,
        ),
      ),
    );
    if (changed == true) {
      await _refresh();
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: 'Model Providers',
        actions: [
          KeIconButton(
            icon: Icons.add,
            tooltip: 'Add Provider',
            onPressed: () => _openEditPage(),
          ),
          const SizedBox(width: 8),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _loadError != null
          ? KeEmptyState(
              icon: Icons.error_outline,
              title: _loadError!,
              action: KeButton(label: 'Retry', onPressed: _refresh),
            )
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
                if (_profiles.isNotEmpty)
                  KeListGroup(
                    header: 'Configured Providers',
                    children: [
                      for (final p in _profiles)
                        KeListRow(
                          leading: Icon(
                            p.isActive
                                ? Icons.check_circle
                                : Icons.radio_button_unchecked,
                            color: p.isActive
                                ? tokens.colors.accent
                                : tokens.colors.textSecondary,
                          ),
                          title: p.displayName,
                          titleMaxLines: 1,
                          subtitle:
                              '${p.kind == ProviderKindView.gemini ? 'Gemini' : 'OpenAI'} · '
                              '${p.model.isNotEmpty ? p.model : 'No model set'}',
                          subtitleMaxLines: 1,
                          onTap: () => _activateProfile(p),
                          trailing: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              KeIconButton(
                                icon: Icons.edit_outlined,
                                onPressed: () => _openEditPage(p),
                                tooltip: 'Edit',
                              ),
                              KeIconButton(
                                icon: Icons.delete_outline,
                                color: p.isActive
                                    ? tokens.colors.textSecondary.withValues(
                                        alpha: 0.3,
                                      )
                                    : tokens.colors.danger,
                                onPressed: p.isActive
                                    ? null
                                    : () => _deleteProfile(p),
                                tooltip: 'Delete',
                              ),
                            ],
                          ),
                        ),
                    ],
                  ),
                if (_profiles.isEmpty)
                  Padding(
                    padding: const EdgeInsets.symmetric(vertical: 32),
                    child: KeEmptyState(
                      icon: Icons.dns_outlined,
                      title: 'No providers configured',
                      message: 'Add a provider to use remote models.',
                      action: KeButton(
                        label: 'Add First Provider',
                        icon: Icons.add,
                        role: KeButtonRole.secondary,
                        onPressed: () => _openEditPage(),
                      ),
                    ),
                  ),
                const SizedBox(height: 16),
                KeListGroup(
                  header: 'Local Testing',
                  children: [
                    KeListRow(
                      leading: Icon(
                        _isMockActive
                            ? Icons.check_circle
                            : Icons.radio_button_unchecked,
                        color: _isMockActive
                            ? tokens.colors.accent
                            : tokens.colors.textSecondary,
                      ),
                      title: 'Mock Provider',
                      subtitle: 'Simulates assistant streaming responses locally without network',
                      subtitleMaxLines: 2,
                      onTap: _switchToMock,
                    ),
                  ],
                ),
              ],
            ),
    );
  }
}
