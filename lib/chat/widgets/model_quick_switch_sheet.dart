import 'package:flutter/material.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

/// Lightweight runtime bottom sheet for switching active model provider profile in 1 tap.
class ModelQuickSwitchSheet extends StatelessWidget {
  const ModelQuickSwitchSheet({
    required this.profiles,
    required this.activeProfile,
    required this.onSelectProfile,
    required this.onSelectMock,
    required this.core,
    required this.credentialStore,
    super.key,
  });

  final List<ProviderProfileView> profiles;
  final ProviderProfileView? activeProfile;
  final ValueChanged<ProviderProfileView> onSelectProfile;
  final VoidCallback onSelectMock;
  final KeveraCore core;
  final ProviderProfileCredentialStore credentialStore;

  static Future<void> show({
    required BuildContext context,
    required List<ProviderProfileView> profiles,
    required ProviderProfileView? activeProfile,
    required ValueChanged<ProviderProfileView> onSelectProfile,
    required VoidCallback onSelectMock,
    required KeveraCore core,
    required ProviderProfileCredentialStore credentialStore,
  }) {
    final tokens = context.keTokens;
    return showModalBottomSheet<void>(
      context: context,
      showDragHandle: true,
      backgroundColor: tokens.colors.surface,
      isScrollControlled: true,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(
          top: Radius.circular(tokens.radii.sheet),
        ),
      ),
      builder: (_) => ModelQuickSwitchSheet(
        profiles: profiles,
        activeProfile: activeProfile,
        onSelectProfile: onSelectProfile,
        onSelectMock: onSelectMock,
        core: core,
        credentialStore: credentialStore,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isMock = activeProfile == null;

    return Material(
      color: colors.surface,
      child: SafeArea(
        child: ConstrainedBox(
          constraints: BoxConstraints(
            maxHeight: MediaQuery.sizeOf(context).height * 0.65,
          ),
          child: Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Padding(
                  padding: EdgeInsets.symmetric(horizontal: tokens.spacing.lg),
                  child: Row(
                    children: [
                      Icon(
                        Icons.smart_toy_outlined,
                        color: colors.accent,
                        size: 20,
                      ),
                      SizedBox(width: tokens.spacing.sm),
                      Text(
                        'Quick Switch Model',
                        style: tokens.typography.headline.copyWith(
                          color: colors.textPrimary,
                          fontWeight: FontWeight.bold,
                        ),
                      ),
                    ],
                  ),
                ),
                SizedBox(height: tokens.spacing.xs),
                Padding(
                  padding: EdgeInsets.symmetric(horizontal: tokens.spacing.lg),
                  child: Text(
                    'Tap to immediately switch the active provider for generations',
                    style: tokens.typography.caption.copyWith(
                      color: colors.textTertiary,
                    ),
                  ),
                ),
                SizedBox(height: tokens.spacing.sm),
                const Divider(height: 1),
                Flexible(
                  child: ListView(
                    shrinkWrap: true,
                    children: [
                      for (final profile in profiles) ...[
                        ListTile(
                          leading: Icon(
                            activeProfile?.id == profile.id
                                ? Icons.radio_button_checked
                                : Icons.radio_button_unchecked,
                            color: activeProfile?.id == profile.id
                                ? colors.accent
                                : colors.textSecondary,
                          ),
                          title: Text(
                            profile.displayName,
                            style: tokens.typography.bodyMedium.copyWith(
                              color: colors.textPrimary,
                              fontWeight: profile.isActive
                                  ? FontWeight.bold
                                  : FontWeight.normal,
                            ),
                          ),
                          subtitle: Text(
                            '${profile.model}${profile.reasoningEffort != null ? ' · ${profile.reasoningEffort}' : ''}',
                            style: tokens.typography.caption.copyWith(
                              color: colors.textSecondary,
                            ),
                          ),
                          onTap: () {
                            Navigator.pop(context);
                            onSelectProfile(profile);
                          },
                        ),
                      ],
                      ListTile(
                        leading: Icon(
                          isMock
                              ? Icons.radio_button_checked
                              : Icons.radio_button_unchecked,
                          color: isMock ? colors.accent : colors.textSecondary,
                        ),
                        title: Text(
                          'Mock Provider',
                          style: tokens.typography.bodyMedium.copyWith(
                            color: colors.textPrimary,
                            fontWeight: isMock
                                ? FontWeight.bold
                                : FontWeight.normal,
                          ),
                        ),
                        subtitle: Text(
                          'Deterministic local simulation provider',
                          style: tokens.typography.caption.copyWith(
                            color: colors.textSecondary,
                          ),
                        ),
                        onTap: () {
                          Navigator.pop(context);
                          onSelectMock();
                        },
                      ),
                    ],
                  ),
                ),
                const Divider(height: 1),
                Padding(
                  padding: EdgeInsets.symmetric(
                    horizontal: tokens.spacing.md,
                    vertical: tokens.spacing.xs,
                  ),
                  child: TextButton.icon(
                    icon: const Icon(Icons.settings_outlined, size: 18),
                    label: const Text('Manage Providers in Settings'),
                    onPressed: () {
                      Navigator.pop(context);
                      Navigator.of(context).push(
                        MaterialPageRoute<void>(
                          builder: (_) => ProviderProfilesPage(
                            core: core,
                            credentialStore: credentialStore,
                          ),
                        ),
                      );
                    },
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
