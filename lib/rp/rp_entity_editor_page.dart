import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:kevera_next/ui_kit/navigation/ke_app_bar.dart';

/// Full-screen long-text editor for Characters and Personas.
class RpEntityEditorPage extends StatefulWidget {
  const RpEntityEditorPage({
    required this.title,
    this.initialName,
    this.initialContent,
    required this.nameLabel,
    required this.contentLabel,
    required this.onSave,
    super.key,
  });

  final String title;
  final String? initialName;
  final String? initialContent;
  final String nameLabel;
  final String contentLabel;
  final Future<void> Function(String name, String content) onSave;

  static Future<void> show({
    required BuildContext context,
    required String title,
    String? initialName,
    String? initialContent,
    required String nameLabel,
    required String contentLabel,
    required Future<void> Function(String name, String content) onSave,
  }) {
    return Navigator.of(context).push<void>(
      MaterialPageRoute(
        builder: (_) => RpEntityEditorPage(
          title: title,
          initialName: initialName,
          initialContent: initialContent,
          nameLabel: nameLabel,
          contentLabel: contentLabel,
          onSave: onSave,
        ),
      ),
    );
  }

  @override
  State<RpEntityEditorPage> createState() => _RpEntityEditorPageState();
}

class _RpEntityEditorPageState extends State<RpEntityEditorPage> {
  late final TextEditingController _nameController;
  late final TextEditingController _contentController;
  bool _saving = false;
  String? _errorMessage;
  bool _hasChanges = false;

  void _checkChanges() {
    final changed =
        _nameController.text != (widget.initialName ?? '') ||
        _contentController.text != (widget.initialContent ?? '');
    if (changed != _hasChanges) {
      setState(() {
        _hasChanges = changed;
      });
    }
  }

  @override
  void initState() {
    super.initState();
    _nameController = TextEditingController(text: widget.initialName);
    _contentController = TextEditingController(text: widget.initialContent);
    _nameController.addListener(_checkChanges);
    _contentController.addListener(_checkChanges);
  }

  @override
  void dispose() {
    _nameController.removeListener(_checkChanges);
    _contentController.removeListener(_checkChanges);
    _nameController.dispose();
    _contentController.dispose();
    super.dispose();
  }

  Future<bool> _confirmDiscard() async {
    final result = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(context.l10n.discardChangesQuestion),
        content: Text(context.l10n.discardChangesMessage),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: Text(context.l10n.keepEditing),
          ),
          FilledButton(
            onPressed: () => Navigator.of(ctx).pop(true),
            child: Text(context.l10n.discard),
          ),
        ],
      ),
    );
    return result ?? false;
  }

  Future<void> _handleSave() async {
    final name = _nameController.text.trim();
    if (name.isEmpty) {
      setState(() {
        _errorMessage = context.l10n.fieldCannotBeEmpty(widget.nameLabel);
      });
      return;
    }

    setState(() {
      _saving = true;
      _errorMessage = null;
    });

    try {
      await widget.onSave(name, _contentController.text);
      if (mounted) {
        Navigator.of(context).pop();
      }
    } on Object catch (e) {
      if (mounted) {
        setState(() {
          _saving = false;
          _errorMessage = e is CoreError
              ? coreErrorMessage(context.l10n, e)
              : context.l10n.saveEntityFailed;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return PopScope(
      canPop: !_saving && !_hasChanges,
      onPopInvokedWithResult: (didPop, _) async {
        if (didPop || _saving) return;
        final shouldDiscard = await _confirmDiscard();
        if (shouldDiscard && context.mounted) {
          Navigator.of(context).pop();
        }
      },
      child: Scaffold(
        appBar: KeAppBar(
          title: widget.title,
          automaticallyImplyLeading: !_saving,
          actions: [
            Padding(
              padding: const EdgeInsets.only(right: 8),
              child: FilledButton(
                onPressed: _saving ? null : _handleSave,
                child: _saving
                    ? const SizedBox(
                        width: 16,
                        height: 16,
                        child: CircularProgressIndicator(
                          strokeWidth: 2,
                          color: Colors.white,
                        ),
                      )
                    : Text(context.l10n.save),
              ),
            ),
          ],
        ),
        body: SafeArea(
          child: Column(
            children: [
              if (_errorMessage != null)
                Container(
                  width: double.infinity,
                  padding: EdgeInsets.symmetric(
                    horizontal: tokens.spacing.lg,
                    vertical: tokens.spacing.sm,
                  ),
                  color: colors.danger.withValues(alpha: 0.12),
                  child: Row(
                    children: [
                      Icon(Icons.error_outline, color: colors.danger, size: 18),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          _errorMessage!,
                          style: tokens.typography.caption.copyWith(
                            color: colors.danger,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              Expanded(
                child: ListView(
                  padding: EdgeInsets.all(tokens.spacing.lg),
                  children: [
                    TextField(
                      controller: _nameController,
                      enabled: !_saving,
                      maxLines: 1,
                      textInputAction: TextInputAction.next,
                      decoration: InputDecoration(
                        labelText: widget.nameLabel,
                        border: const OutlineInputBorder(),
                      ),
                    ),
                    SizedBox(height: tokens.spacing.lg),
                    TextField(
                      controller: _contentController,
                      enabled: !_saving,
                      minLines: 10,
                      maxLines: null,
                      keyboardType: TextInputType.multiline,
                      decoration: InputDecoration(
                        labelText: widget.contentLabel,
                        alignLabelWithHint: true,
                        border: const OutlineInputBorder(),
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
