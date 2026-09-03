import 'package:flutter/material.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class DisplaySettingsPage extends StatelessWidget {
  const DisplaySettingsPage({super.key, required this.controller});

  final DisplaySettingsController controller;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: const KeAppBar(title: 'Display'),
      body: ListenableBuilder(
        listenable: controller,
        builder: (context, _) {
          return ListView(
            padding: EdgeInsets.fromLTRB(
              0,
              MediaQuery.viewPaddingOf(context).top +
                  tokens.sizes.navHeight +
                  12,
              0,
              MediaQuery.viewPaddingOf(context).bottom + tokens.spacing.lg,
            ),
            children: [
              KeListGroup(
                header: 'Color Mode',
                children: [
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      const KeListRow(
                        leading: Icon(Icons.contrast),
                        title: 'Theme',
                        subtitle: 'Light, dark, or follow the system',
                      ),
                      Padding(
                        padding: EdgeInsets.fromLTRB(
                          tokens.spacing.lg,
                          0,
                          tokens.spacing.lg,
                          tokens.spacing.md,
                        ),
                        child: KeSegmentedControl<ThemeMode>(
                          segments: const [
                            KeSegment(value: ThemeMode.system, label: 'Auto'),
                            KeSegment(value: ThemeMode.light, label: 'Light'),
                            KeSegment(value: ThemeMode.dark, label: 'Dark'),
                          ],
                          selected: controller.themeMode,
                          onChanged: controller.setThemeMode,
                        ),
                      ),
                    ],
                  ),
                ],
              ),
              // Phase 24 will append 'Rendering' group here
            ],
          );
        },
      ),
    );
  }
}
