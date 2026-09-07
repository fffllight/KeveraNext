import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:kevera_next/conversations/conversation_list_page.dart';
import 'package:kevera_next/discover/discover_page.dart';
import 'package:kevera_next/l10n/l10n.dart';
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
  int _dataRevision = 0;
  bool _isTabBarMinimized = false;
  double _scrollAccumulator = 0.0;

  bool _onScrollNotification(ScrollNotification notification) {
    if (notification.metrics.axis != Axis.vertical) {
      return false;
    }

    // Scroll back to top: always expand
    if (notification.metrics.pixels <= 12.0) {
      if (_isTabBarMinimized) {
        setState(() {
          _isTabBarMinimized = false;
          _scrollAccumulator = 0.0;
        });
      }
      return false;
    }

    if (notification is ScrollUpdateNotification) {
      // Observe user drag motion with dead-zone threshold to ignore tiny jitter
      if (notification.dragDetails != null) {
        final delta = notification.scrollDelta;
        if (delta != null) {
          if ((delta > 0 && _scrollAccumulator < 0) ||
              (delta < 0 && _scrollAccumulator > 0)) {
            _scrollAccumulator = 0.0;
          }
          _scrollAccumulator += delta;

          // Downward scroll (reading deeper, delta > 0) -> minimize
          if (_scrollAccumulator > 24.0 && !_isTabBarMinimized) {
            setState(() {
              _isTabBarMinimized = true;
              _scrollAccumulator = 0.0;
            });
          }
          // Upward scroll (heading back toward top, delta < 0) -> expand
          else if (_scrollAccumulator < -18.0 && _isTabBarMinimized) {
            setState(() {
              _isTabBarMinimized = false;
              _scrollAccumulator = 0.0;
            });
          }
        }
      }
    } else if (notification is UserScrollNotification) {
      if (notification.direction == ScrollDirection.idle) {
        _scrollAccumulator = 0.0;
      }
    }
    return false;
  }

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: _currentIndex == 0,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop && _currentIndex != 0) {
          setState(() {
            _currentIndex = 0;
            _isTabBarMinimized = false;
          });
        }
      },
      child: Scaffold(
        extendBody: true,
        body: NotificationListener<ScrollNotification>(
          onNotification: _onScrollNotification,
          child: IndexedStack(
            index: _currentIndex,
            children: [
              ConversationListPage(
                key: ValueKey('chats-$_dataRevision'),
                isActive: _currentIndex == 0,
                core: widget.core,
                credentialStore: widget.credentialStore,
              ),
              RpLibraryPage(
                key: ValueKey('characters-$_dataRevision'),
                core: widget.core,
                credentialStore: widget.credentialStore,
              ),
              DiscoverPage(
                core: widget.core,
                credentialStore: widget.credentialStore,
              ),
              SettingsPage(
                onRestored: () => setState(() => _dataRevision++),
                core: widget.core,
                credentialStore: widget.credentialStore,
                displaySettings: widget.displaySettings,
              ),
            ],
          ),
        ),
        bottomNavigationBar: KeTabBar(
          currentIndex: _currentIndex,
          isMinimized: _isTabBarMinimized,
          items: [
            KeTabItem(
              label: context.l10n.chats,
              icon: Icons.chat_bubble_outline_rounded,
              selectedIcon: Icons.chat_bubble_rounded,
            ),
            KeTabItem(
              label: context.l10n.characters,
              icon: Icons.person_outline_rounded,
              selectedIcon: Icons.person_rounded,
            ),
            KeTabItem(
              label: context.l10n.discover,
              icon: Icons.explore_outlined,
              selectedIcon: Icons.explore,
            ),
            KeTabItem(
              label: context.l10n.settings,
              icon: Icons.settings_outlined,
              selectedIcon: Icons.settings,
            ),
          ],
          onSelected: (index) => setState(() {
            _currentIndex = index;
            _isTabBarMinimized = false;
            _scrollAccumulator = 0.0;
          }),
        ),
      ),
    );
  }
}
