import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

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
    return showKeSheet<void>(
      context: context,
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

    return ColoredBox(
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
                    style: tokens.typography.subheadline.copyWith(
                      color: colors.textTertiary,
                    ),
                  ),
                ),
                SizedBox(height: tokens.spacing.sm),
                const Divider(height: 1),
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 16),
                  child: KeTextField(
                    onChanged: (value) => setState(() {
                      _query = value;
                    }),
                    label: context.l10n.searchModels,
                    prefixIcon: const Icon(Icons.search),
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
                        KeListRow(
                          onTap: () {
                            Navigator.pop(context);
                            widget.onSelectProfile(profile);
                          },
                          titleWidget: Text(
                            profile.displayName,
                            style: tokens.typography.bodyMedium.copyWith(
                              color: colors.textPrimary,
                              fontWeight: profile.isActive
                                  ? FontWeight.bold
                                  : FontWeight.normal,
                            ),
                          ),
                          subtitleWidget: Text(
                            '${profile.favorite == true ? '★ ' : ''}${profile.providerName == null ? '' : '${profile.providerName} · '}${profile.model}${profile.reasoningEffort != null ? ' · ${profile.reasoningEffort}' : ''}',
                            style: tokens.typography.subheadline.copyWith(
                              color: colors.textSecondary,
                            ),
                          ),
                          showChevron: false,
                          selected: widget.activeProfile?.id == profile.id,
                          trailing: widget.activeProfile?.id == profile.id
                              ? Icon(
                                  Icons.check,
                                  size: 20,
                                  color: colors.accent,
                                )
                              : null,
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
                  child: KeButton(
                    onPressed: () {
                      Navigator.pop(context);
                      widget.onManageProfiles();
                    },
                    role: KeButtonRole.plain,
                    icon: Icons.settings_outlined,
                    label: context.l10n.manageProviders,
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
