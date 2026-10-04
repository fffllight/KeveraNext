import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/moments/moment_feed_page.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/rp/album/album_shelf_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class DiscoverPage extends StatelessWidget {
  const DiscoverPage({
    super.key,
    this.core,
    this.credentialStore,
    this.documentBridge,
  });

  final KeveraCore? core;
  final ProviderCredentialStore? credentialStore;
  final DocumentPlatformBridge? documentBridge;

  void _showComingSoon(BuildContext context, String feature) {
    showKeNotice(
      context,
      context.l10n.comingSoon(feature),
      duration: const Duration(seconds: 2),
    );
  }

  void _navigateToMessage(
    BuildContext context,
    String conversationId,
    String messageId,
  ) {
    if (core != null && credentialStore != null) {
      Navigator.of(context).push(
        MaterialPageRoute<void>(
          builder: (_) => ChatPage(
            core: core!,
            credentialStore: credentialStore!,
            initialConversationId: conversationId,
            initialMessageId: messageId,
          ),
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      body: CustomScrollView(
        slivers: [
          KeLargeTitleHeader(title: context.l10n.discover),
          SliverPadding(
            padding: EdgeInsets.only(bottom: tokens.sizes.tabHeight + 32),
            sliver: SliverList.list(
              children: [
                KeListGroup(
                  header: context.l10n.socialAndMedia,
                  children: [
                    KeListRow(
                      leading: Icon(
                        Icons.bubble_chart_outlined,
                        color: tokens.colors.textSecondary,
                      ),
                      title: context.l10n.moments,
                      subtitle: context.l10n.momentsSubtitle,
                      trailing: const Icon(Icons.chevron_right),
                      onTap: () {
                        if (core != null && credentialStore != null) {
                          Navigator.of(context).push(
                            MaterialPageRoute(
                              builder: (_) => MomentFeedPage(
                                core: core!,
                                credentialStore: credentialStore!,
                              ),
                            ),
                          );
                        } else {
                          _showComingSoon(context, context.l10n.moments);
                        }
                      },
                    ),
                    KeListRow(
                      leading: Icon(
                        Icons.photo_library_outlined,
                        color: tokens.colors.textSecondary,
                      ),
                      title: context.l10n.gallery,
                      subtitle: context.l10n.gallerySubtitle,
                      trailing: const Icon(Icons.chevron_right),
                      onTap: () {
                        if (core != null) {
                          Navigator.of(context).push(
                            MaterialPageRoute(
                              builder: (_) => AlbumShelfPage(
                                repository: CoreAlbumRepository(core!),
                                onNavigateToMessage: (convId, msgId) =>
                                    _navigateToMessage(context, convId, msgId),
                                documentBridge:
                                    documentBridge ??
                                    DocumentPlatformBridge.instance,
                              ),
                            ),
                          );
                        } else {
                          _showComingSoon(context, context.l10n.gallery);
                        }
                      },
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
