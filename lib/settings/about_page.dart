import 'package:kevera_next/settings/settings_icon.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/external_link_platform_bridge.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class AboutPage extends StatelessWidget {
  const AboutPage({super.key});

  Future<void> _openLink(BuildContext context, String url) async {
    final opened = await ExternalLinkPlatformBridge.openHttpsUrl(url);
    if (!opened && context.mounted) {
      await showKeNotice(context, context.l10n.aboutLinkOpenFailed);
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final l10n = context.l10n;
    const projectUrl = 'https://github.com/fffllight/KeveraNext';
    final references = [
      (
        name: l10n.referenceKevera,
        url: 'https://github.com/fffllight/Kevera',
        description: l10n.referenceKeveraDescription,
      ),
      (
        name: l10n.referenceAndroidLiquidGlass,
        url: 'https://github.com/Kyant0/AndroidLiquidGlass',
        description: l10n.referenceAndroidLiquidGlassDescription,
      ),
      (
        name: l10n.referenceZeroAI,
        url: 'https://github.com/Natfii/ZeroAI',
        description: l10n.referenceZeroAIDescription,
      ),
      (
        name: l10n.referenceZeroClaw,
        url: 'https://github.com/zeroclaw-labs/zeroclaw',
        description: l10n.referenceZeroClawDescription,
      ),
      (
        name: l10n.referenceSillyTavern,
        url: 'https://github.com/SillyTavern/SillyTavern',
        description: l10n.referenceSillyTavernDescription,
      ),
      (
        name: l10n.referenceTavernHelper,
        url: 'https://github.com/N0VI028/JS-Slash-Runner',
        description: l10n.referenceTavernHelperDescription,
      ),
      (
        name: l10n.referenceCharacterCardV2,
        url: 'https://github.com/malfoyslastname/character-card-spec-v2',
        description: l10n.referenceCharacterCardV2Description,
      ),
      (
        name: l10n.referenceCharacterCardV3,
        url: 'https://github.com/kwaroran/character-card-spec-v3',
        description: l10n.referenceCharacterCardV3Description,
      ),
      (
        name: l10n.referenceSillyTavernDocs,
        url: 'https://github.com/SillyTavern/SillyTavern-Docs',
        description: l10n.referenceSillyTavernDocsDescription,
      ),
      (
        name: l10n.referenceGroupGreetings,
        url: 'https://github.com/SillyTavern/Extension-GroupGreetings',
        description: l10n.referenceGroupGreetingsDescription,
      ),
    ];

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(title: l10n.about),
      body: ListView(
        padding: EdgeInsets.only(
          top:
              MediaQuery.viewPaddingOf(context).top +
              tokens.sizes.navHeight +
              12,
          bottom: MediaQuery.viewPaddingOf(context).bottom + tokens.spacing.lg,
        ),
        children: [
          KeListGroup(
            footer: l10n.platformSummary,
            children: [
              KeListRow(
                leading: const SettingsIcon(LucideIcons.info),
                title: l10n.appTitle,
                subtitle: l10n.aboutDescription,
                trailing: Text(
                  l10n.appVersion('1.0.0'),
                  style: tokens.typography.subheadline.copyWith(
                    color: tokens.colors.textTertiary,
                  ),
                ),
              ),
              KeListRow(
                leading: const SettingsIcon(LucideIcons.code),
                title: l10n.aboutRepository,
                subtitle: projectUrl,
                trailing: Icon(
                  LucideIcons.externalLink,
                  color: tokens.colors.textSecondary,
                ),
                onTap: () => _openLink(context, projectUrl),
              ),
            ],
          ),
          KeListGroup(
            header: l10n.aboutReferences,
            children: [
              for (final reference in references)
                KeListRow(
                  leading: const SettingsIcon(LucideIcons.bookOpen),
                  title: reference.name,
                  subtitle: '${reference.description}\n${reference.url}',
                  trailing: Icon(
                    LucideIcons.externalLink,
                    color: tokens.colors.textSecondary,
                  ),
                  onTap: () => _openLink(context, reference.url),
                ),
            ],
          ),
        ],
      ),
    );
  }
}
