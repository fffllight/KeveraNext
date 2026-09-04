import 'package:flutter/material.dart';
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

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: const KeAppBar(title: 'Display'),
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
              KeListGroup(
                header: 'Rendering',
                children: [
                  _switchRow(
                    context,
                    'User Markdown',
                    'Render your messages with Markdown',
                    controller.settings.markdownUser,
                    (v) => controller.setMarkdownUser(v),
                    leading: const Icon(Icons.person_outline),
                  ),
                  _switchRow(
                    context,
                    'Assistant Markdown',
                    'Render assistant replies with Markdown',
                    controller.settings.markdownAssistant,
                    (v) => controller.setMarkdownAssistant(v),
                    leading: const Icon(Icons.smart_toy_outlined),
                  ),
                  _switchRow(
                    context,
                    'Reasoning Markdown',
                    'Render thinking text with Markdown',
                    controller.settings.markdownReasoning,
                    (v) => controller.setMarkdownReasoning(v),
                    leading: const Icon(Icons.psychology_outlined),
                  ),
                  _switchRow(
                    context,
                    'Collapse Code Blocks',
                    'Auto-collapse long code blocks',
                    controller.settings.autoCollapseCodeBlock,
                    (v) => controller.setAutoCollapseCodeBlock(v),
                    leading: const Icon(Icons.unfold_less),
                  ),
                  KeListRow(
                    leading: const Icon(Icons.format_list_numbered),
                    title: 'Collapse Threshold',
                    subtitle: 'Lines before a code block collapses',
                    enabled: controller.settings.autoCollapseCodeBlock,
                    trailing: SizedBox(
                      width: 56,
                      child: TextField(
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
                        decoration: const InputDecoration(
                          isDense: true,
                          border: InputBorder.none,
                          contentPadding: EdgeInsets.zero,
                        ),
                        onSubmitted: (_) => _commitLines(),
                        onEditingComplete: _commitLines,
                      ),
                    ),
                  ),
                  _switchRow(
                    context,
                    'Wrap Code',
                    'Wrap long code lines instead of horizontal scrolling',
                    controller.settings.codeBlockWrap,
                    (v) => controller.setCodeBlockWrap(v),
                    leading: const Icon(Icons.wrap_text),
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
