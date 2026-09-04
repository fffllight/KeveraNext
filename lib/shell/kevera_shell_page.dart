import 'package:flutter/material.dart';
import 'package:kevera_next/conversations/conversation_list_page.dart';
import 'package:kevera_next/discover/discover_page.dart';
import 'package:kevera_next/rp/rp_library_page.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/settings_page.dart';
import 'package:kevera_next/shell/ke_tab_bar.dart';
import 'package:kevera_next/src/rust/api/core.dart';

/// The root 4-tab shell of Kevera Next with floating Liquid Glass navigation.

class KeveraShellPage extends StatefulWidget {
  const KeveraShellPage({
    super.key,
    required this.core,
    required this.credentialStore,
    this.displaySettings,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;
  final DisplaySettingsController? displaySettings;

  @override
  State<KeveraShellPage> createState() => _KeveraShellPageState();
}

class _KeveraShellPageState extends State<KeveraShellPage> {
  int _currentIndex = 0;

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: _currentIndex == 0,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop && _currentIndex != 0) {
          setState(() => _currentIndex = 0);
        }
      },
      child: Scaffold(
        extendBody: true,
        body: IndexedStack(
          index: _currentIndex,
          children: [
            ConversationListPage(
              core: widget.core,
              credentialStore: widget.credentialStore,
            ),
            RpLibraryPage(
              core: widget.core,
              credentialStore: widget.credentialStore,
            ),
            DiscoverPage(
              core: widget.core,
              credentialStore: widget.credentialStore,
            ),
            SettingsPage(
              core: widget.core,
              credentialStore: widget.credentialStore,
              displaySettings: widget.displaySettings,
            ),
          ],
        ),
        bottomNavigationBar: KeTabBar(
          currentIndex: _currentIndex,
          items: const [
            KeTabItem(
              label: 'Chats',
              icon: Icons.chat_bubble_outline_rounded,
              selectedIcon: Icons.chat_bubble_rounded,
            ),
            KeTabItem(
              label: 'Characters',
              icon: Icons.person_outline_rounded,
              selectedIcon: Icons.person_rounded,
            ),
            KeTabItem(
              label: 'Discover',
              icon: Icons.explore_outlined,
              selectedIcon: Icons.explore,
            ),
            KeTabItem(
              label: 'Settings',
              icon: Icons.settings_outlined,
              selectedIcon: Icons.settings,
            ),
          ],
          onSelected: (index) => setState(() => _currentIndex = index),
        ),
      ),
    );
  }
}
