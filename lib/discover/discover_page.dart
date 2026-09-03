import 'package:flutter/material.dart';
import 'package:kevera_next/chat/chat_page.dart';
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
    ScaffoldMessenger.of(context).clearSnackBars();
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text('$feature will be available in a future update.'),
        duration: const Duration(seconds: 2),
      ),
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
      extendBodyBehindAppBar: true,
      appBar: const KeAppBar(
        title: 'Discover',
        automaticallyImplyLeading: false,
      ),
      body: ListView(
        padding: EdgeInsets.fromLTRB(
          0,
          MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 12,
          0,
          tokens.sizes.tabHeight + 32,
        ),
        children: [
          KeListGroup(
            header: 'Social & Media',
            children: [
              KeListRow(
                leading: Icon(
                  Icons.bubble_chart_outlined,
                  color: tokens.colors.accent,
                ),
                title: 'Moments (朋友圈)',
                subtitle: 'Character updates and shared stories',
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
                    _showComingSoon(context, 'Moments (朋友圈)');
                  }
                },
              ),
              KeListRow(
                leading: Icon(
                  Icons.photo_library_outlined,
                  color: tokens.colors.accent,
                ),
                title: 'Gallery (相册)',
                subtitle: 'Character visual assets & generated images',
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
                              documentBridge ?? DocumentPlatformBridge.instance,
                        ),
                      ),
                    );
                  } else {
                    _showComingSoon(context, 'Gallery (相册)');
                  }
                },
              ),
            ],
          ),
        ],
      ),
    );
  }
}
