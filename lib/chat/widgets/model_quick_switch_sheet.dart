import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

/// Lightweight runtime bottom sheet for switching active model provider profile in 1 tap.
class ModelQuickSwitchSheet extends StatefulWidget {
  const ModelQuickSwitchSheet({
    required this.profiles,
    required this.activeProfile,
    required this.onSelectProfile,
    required this.onManageProfiles,
    super.key,
  });

  final List<ProviderProfileView> profiles;
  final ProviderProfileView? activeProfile;
  final ValueChanged<ProviderProfileView> onSelectProfile;
  final VoidCallback onManageProfiles;

  static Future<void> show({
    required BuildContext context,
    required List<ProviderProfileView> profiles,
    required ProviderProfileView? activeProfile,
    required ValueChanged<ProviderProfileView> onSelectProfile,
    required VoidCallback onManageProfiles,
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
        onManageProfiles: onManageProfiles,
      ),
    );
  }

  @override
  State<ModelQuickSwitchSheet> createState() => _ModelQuickSwitchSheetState();
}

class _ModelQuickSwitchSheetState extends State<ModelQuickSwitchSheet> {
  String _query = '';
  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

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
                        context.l10n.currentModel,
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
                    context.l10n.currentModelDescription,
                    style: tokens.typography.caption.copyWith(
                      color: colors.textTertiary,
                    ),
                  ),
                ),
                SizedBox(height: tokens.spacing.sm),
                const Divider(height: 1),
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 16),
                  child: TextField(
                    decoration: InputDecoration(
                      labelText: context.l10n.searchModels,
                      prefixIcon: const Icon(Icons.search),
                    ),
                    onChanged: (value) => setState(() {
                      _query = value;
                    }),
                  ),
                ),
                Flexible(
                  child: ListView(
                    shrinkWrap: true,
                    children: [
                      for (final profile in widget.profiles.where(
                        (p) =>
                            '${p.providerName ?? ''} ${p.displayName} ${p.model}'
                                .toLowerCase()
                                .contains(_query.toLowerCase()),
                      )) ...[
                        ListTile(
                          leading: Icon(
                            widget.activeProfile?.id == profile.id
                                ? Icons.radio_button_checked
                                : Icons.radio_button_unchecked,
                            color: widget.activeProfile?.id == profile.id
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
                            '${profile.favorite == true ? '★ ' : ''}${profile.providerName == null ? '' : '${profile.providerName} · '}${profile.model}${profile.reasoningEffort != null ? ' · ${profile.reasoningEffort}' : ''}',
                            style: tokens.typography.caption.copyWith(
                              color: colors.textSecondary,
                            ),
                          ),
                          onTap: () {
                            Navigator.pop(context);
                            widget.onSelectProfile(profile);
                          },
                        ),
                      ],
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
                    label: Text(context.l10n.manageProviders),
                    onPressed: () {
                      Navigator.pop(context);
                      widget.onManageProfiles();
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
