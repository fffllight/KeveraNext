import 'package:kevera_next/settings/settings_icon.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';
import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class DisplaySettingsPage extends StatefulWidget {
  const DisplaySettingsPage({super.key, required this.controller});

  final DisplaySettingsController controller;

  @override
  State<DisplaySettingsPage> createState() => _DisplaySettingsPageState();
}

class _DisplaySettingsPageState extends State<DisplaySettingsPage> {
  late final TextEditingController _linesController;
  late final FocusNode _linesFocusNode;

  @override
  void initState() {
    super.initState();
    _linesController = TextEditingController(
      text: '${widget.controller.settings.autoCollapseCodeBlockLines}',
    );
    _linesFocusNode = FocusNode();
    _linesFocusNode.addListener(() {
      if (!_linesFocusNode.hasFocus) {
        _commitLines();
      }
    });
  }

  @override
  void dispose() {
    _linesController.dispose();
    _linesFocusNode.dispose();
    super.dispose();
  }

  void _commitLines() {
    final raw = _linesController.text.trim();
    final parsed = int.tryParse(raw);
    if (parsed != null) {
      final clamped = parsed.clamp(1, 200);
      widget.controller.setAutoCollapseCodeBlockLines(clamped);
      _linesController.text = '$clamped';
    } else {
      _linesController.text =
          '${widget.controller.settings.autoCollapseCodeBlockLines}';
    }
  }

  Widget _switchRow(
    BuildContext context,
    String title,
    String subtitle,
    bool value,
    ValueChanged<bool> onChanged, {
    Widget? leading,
  }) {
    return KeListRow(
      leading: leading,
      title: title,
      subtitle: subtitle,
      trailing: KeSwitch(
        value: value,
        semanticLabel: title,
        onChanged: onChanged,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final controller = widget.controller;
    final l10n = context.l10n;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(title: l10n.display),
      body: ListenableBuilder(
        listenable: controller,
        builder: (context, _) {
          if (!_linesFocusNode.hasFocus) {
            final current = '${controller.settings.autoCollapseCodeBlockLines}';
            if (_linesController.text != current) {
              _linesController.text = current;
            }
          }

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
                header: l10n.appLanguage,
                children: [
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      KeListRow(
                        leading: const SettingsIcon(LucideIcons.languages),
                        title: l10n.appLanguage,
                        subtitle: l10n.appLanguageSubtitle,
                      ),
                      Padding(
                        padding: EdgeInsets.fromLTRB(
                          tokens.spacing.lg,
                          0,
                          tokens.spacing.lg,
                          tokens.spacing.md,
                        ),
                        child: KeSegmentedControl<String>(
                          segments: [
                            KeSegment(
                              value: 'system',
                              label: l10n.languageSystem,
                            ),
                            KeSegment(
                              value: 'zh_Hans',
                              label: l10n.languageSimplifiedChinese,
                            ),
                            KeSegment(value: 'en', label: l10n.languageEnglish),
                          ],
                          selected: controller.settings.locale,
                          onChanged: controller.setLocale,
                        ),
                      ),
                    ],
                  ),
                ],
              ),
              KeListGroup(
                header: l10n.colorMode,
                children: [
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      KeListRow(
                        leading: const SettingsIcon(LucideIcons.sunMoon),
                        title: l10n.theme,
                        subtitle: l10n.themeSubtitle,
                      ),
                      Padding(
                        padding: EdgeInsets.fromLTRB(
                          tokens.spacing.lg,
                          0,
                          tokens.spacing.lg,
                          tokens.spacing.md,
                        ),
                        child: KeSegmentedControl<ThemeMode>(
                          segments: [
                            KeSegment(
                              value: ThemeMode.system,
                              label: l10n.themeAuto,
                            ),
                            KeSegment(
                              value: ThemeMode.light,
                              label: l10n.themeLight,
                            ),
                            KeSegment(
                              value: ThemeMode.dark,
                              label: l10n.themeDark,
                            ),
                          ],
                          selected: controller.themeMode,
                          onChanged: controller.setThemeMode,
                        ),
                      ),
                    ],
                  ),
                ],
              ),
              KeListGroup(
                header: l10n.refreshRateMode,
                children: [
                  KeListRow(
                    leading: const SettingsIcon(LucideIcons.monitor),
                    title: l10n.refreshRateMode,
                    subtitle: l10n.refreshRateSubtitle,
                  ),
                  Padding(
                    padding: EdgeInsets.all(tokens.spacing.lg),
                    child: KeSegmentedControl<String>(
                      segments: [
                        KeSegment(
                          value: 'adaptive',
                          label: l10n.refreshRateAdaptive,
                        ),
                        KeSegment(
                          value: 'balanced',
                          label: l10n.refreshRateBalanced,
                        ),
                      ],
                      selected: controller.settings.refreshRateMode,
                      onChanged: controller.setRefreshRateMode,
                    ),
                  ),
                ],
              ),
              KeListGroup(
                header: l10n.rendering,
                children: [
                  _switchRow(
                    context,
                    l10n.userMarkdown,
                    l10n.userMarkdownSubtitle,
                    controller.settings.markdownUser,
                    (v) => controller.setMarkdownUser(v),
                    leading: const SettingsIcon(LucideIcons.user),
                  ),
                  _switchRow(
                    context,
                    l10n.assistantMarkdown,
                    l10n.assistantMarkdownSubtitle,
                    controller.settings.markdownAssistant,
                    (v) => controller.setMarkdownAssistant(v),
                    leading: const SettingsIcon(LucideIcons.bot),
                  ),
                  _switchRow(
                    context,
                    l10n.reasoningMarkdown,
                    l10n.reasoningMarkdownSubtitle,
                    controller.settings.markdownReasoning,
                    (v) => controller.setMarkdownReasoning(v),
                    leading: const SettingsIcon(LucideIcons.brain),
                  ),
                  _switchRow(
                    context,
                    l10n.collapseCodeBlocks,
                    l10n.collapseCodeBlocksSubtitle,
                    controller.settings.autoCollapseCodeBlock,
                    (v) => controller.setAutoCollapseCodeBlock(v),
                    leading: const SettingsIcon(LucideIcons.foldVertical),
                  ),
                  KeListRow(
                    leading: SettingsIcon(
                      LucideIcons.listOrdered,
                      enabled: controller.settings.autoCollapseCodeBlock,
                    ),
                    title: l10n.collapseThreshold,
                    subtitle: l10n.collapseThresholdSubtitle,
                    enabled: controller.settings.autoCollapseCodeBlock,
                    trailing: SizedBox(
                      width: 56,
                      child: KeTextField(
                        controller: _linesController,
                        focusNode: _linesFocusNode,
                        enabled: controller.settings.autoCollapseCodeBlock,
                        keyboardType: TextInputType.number,
                        textAlign: TextAlign.right,
                        style: tokens.typography.bodyMedium.copyWith(
                          color: controller.settings.autoCollapseCodeBlock
                              ? tokens.colors.textPrimary
                              : tokens.colors.textTertiary,
                        ),
                        onSubmitted: (_) => _commitLines(),
                        onEditingComplete: _commitLines,
                      ),
                    ),
                  ),
                  _switchRow(
                    context,
                    l10n.wrapCode,
                    l10n.wrapCodeSubtitle,
                    controller.settings.codeBlockWrap,
                    (v) => controller.setCodeBlockWrap(v),
                    leading: const SettingsIcon(LucideIcons.wrapText),
                  ),
                ],
              ),
            ],
          );
        },
      ),
    );
  }
}
