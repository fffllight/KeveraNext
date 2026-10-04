import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/scene_state.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class SceneStateSettingsDialog extends StatefulWidget {
  const SceneStateSettingsDialog({required this.core, super.key});

  final KeveraCore core;

  static Future<void> show(BuildContext context, KeveraCore core) {
    return showDialog<void>(
      context: context,
      builder: (context) => SceneStateSettingsDialog(core: core),
    );
  }

  @override
  State<SceneStateSettingsDialog> createState() =>
      _SceneStateSettingsDialogState();
}

class _SceneStateSettingsDialogState extends State<SceneStateSettingsDialog> {
  bool _loading = true;
  bool _saving = false;
  String? _errorMessage;

  bool _enabled = true;
  bool _allowModelUpdates = true;
  bool _injectIntoPrompt = true;
  bool _showStateChanges = true;

  @override
  void initState() {
    super.initState();
    _loadSettings();
  }

  Future<void> _loadSettings() async {
    try {
      final settings = await widget.core.getSceneStateSettings();
      if (!mounted) return;
      setState(() {
        _enabled = settings.enabled;
        _allowModelUpdates = settings.allowModelUpdates;
        _injectIntoPrompt = settings.injectIntoPrompt;
        _showStateChanges = settings.showStateChanges;
        _loading = false;
      });
    } on Object catch (error) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _errorMessage = error is CoreError
            ? coreErrorMessage(context.l10n, error)
            : context.l10n.loadSceneStateSettingsFailed;
      });
    }
  }

  Future<void> _save() async {
    if (_saving) return;
    setState(() {
      _saving = true;
      _errorMessage = null;
    });

    try {
      await widget.core.setSceneStateSettings(
        settings: SceneStateSettingsView(
          enabled: _enabled,
          allowModelUpdates: _allowModelUpdates,
          injectIntoPrompt: _injectIntoPrompt,
          showStateChanges: _showStateChanges,
        ),
      );
      if (mounted) {
        Navigator.of(context).pop();
      }
    } on Object catch (error) {
      if (mounted) {
        setState(() {
          _saving = false;
          _errorMessage = error is CoreError
              ? coreErrorMessage(context.l10n, error)
              : context.l10n.saveSettingsFailed;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return KeDialog(
      title: Text(context.l10n.sceneStateSettings),
      content: _loading
          ? const SizedBox(
              height: 120,
              child: Center(child: KeActivityIndicator()),
            )
          : SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (_errorMessage != null)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 12),
                      child: Text(
                        _errorMessage!,
                        style: TextStyle(
                          color: Theme.of(context).colorScheme.error,
                        ),
                      ),
                    ),
                  KeListRow(
                    title: context.l10n.enableSceneState,
                    subtitle: context.l10n.enableSceneStateDescription,
                    trailing: KeSwitch(
                      value: _enabled,
                      onChanged: (val) => setState(() => _enabled = val),
                    ),
                  ),
                  SizedBox(height: tokens.spacing.xs),
                  KeListRow(
                    enabled: _enabled,
                    title: context.l10n.allowModelUpdates,
                    subtitle: context.l10n.allowModelUpdatesDescription,
                    trailing: KeSwitch(
                      value: _allowModelUpdates && _enabled,
                      onChanged: _enabled
                          ? (val) => setState(() => _allowModelUpdates = val)
                          : null,
                    ),
                  ),
                  SizedBox(height: tokens.spacing.xs),
                  KeListRow(
                    enabled: _enabled,
                    title: context.l10n.injectIntoPrompt,
                    subtitle: context.l10n.injectIntoPromptDescription,
                    trailing: KeSwitch(
                      value: _injectIntoPrompt && _enabled,
                      onChanged: _enabled
                          ? (val) => setState(() => _injectIntoPrompt = val)
                          : null,
                    ),
                  ),
                  SizedBox(height: tokens.spacing.xs),
                  KeListRow(
                    enabled: _enabled,
                    title: context.l10n.showStateChanges,
                    subtitle: context.l10n.showStateChangesDescription,
                    trailing: KeSwitch(
                      value: _showStateChanges && _enabled,
                      onChanged: _enabled
                          ? (val) => setState(() => _showStateChanges = val)
                          : null,
                    ),
                  ),
                ],
              ),
            ),
      actions: [
        KeButton(
          onPressed: () => Navigator.of(context).pop(),
          role: KeButtonRole.plain,
          label: context.l10n.cancel,
        ),
        KeButton(
          onPressed: _loading || _saving ? null : _save,
          role: KeButtonRole.primary,
          label: context.l10n.save,
        ),
      ],
    );
  }
}
