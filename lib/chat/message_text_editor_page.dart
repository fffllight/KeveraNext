import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

/// Full-screen editor for long model replies. The page stays open while
/// [onSave] runs so a rejected save never loses the edited text.
class MessageTextEditorPage extends StatefulWidget {
  const MessageTextEditorPage({
    super.key,
    required this.initialText,
    required this.onSave,
  });

  final String initialText;

  /// Returns a user-facing error, or null once the text is persisted.
  final Future<String?> Function(String text) onSave;

  @override
  State<MessageTextEditorPage> createState() => _MessageTextEditorPageState();
}

class _MessageTextEditorPageState extends State<MessageTextEditorPage> {
  late final _controller = TextEditingController(text: widget.initialText);
  bool _saving = false;
  bool _hasChanges = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _controller.addListener(() {
      final changed = _controller.text != widget.initialText;
      if (changed != _hasChanges) setState(() => _hasChanges = changed);
    });
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final l10n = context.l10n;
    final text = _controller.text;
    if (text.trim().isEmpty) {
      setState(() => _error = l10n.messageCannotBeEmpty);
      return;
    }
    if (!_hasChanges) {
      Navigator.of(context).pop();
      return;
    }
    setState(() {
      _saving = true;
      _error = null;
    });
    final error = await widget.onSave(text);
    if (!mounted) return;
    if (error == null) {
      Navigator.of(context).pop();
    } else {
      setState(() {
        _saving = false;
        _error = error;
      });
    }
  }

  Future<bool> _confirmDiscard() async {
    final result = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => KeDialog(
        title: Text(context.l10n.discardChangesQuestion),
        content: Text(context.l10n.discardChangesMessage),
        actions: [
          KeButton(
            onPressed: () => Navigator.of(dialogContext).pop(false),
            role: KeButtonRole.plain,
            label: context.l10n.keepEditing,
          ),
          KeButton(
            onPressed: () => Navigator.of(dialogContext).pop(true),
            role: KeButtonRole.primary,
            label: context.l10n.discard,
          ),
        ],
      ),
    );
    return result ?? false;
  }

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: !_saving && !_hasChanges,
    onPopInvokedWithResult: (didPop, _) async {
      if (didPop || _saving) return;
      if (await _confirmDiscard() && context.mounted) {
        Navigator.of(context).pop();
      }
    },
    child: Scaffold(
      appBar: KeAppBar(
        title: context.l10n.editMessage,
        automaticallyImplyLeading: !_saving,
        actions: [
          Padding(
            padding: const EdgeInsets.only(right: 8),
            child: KeButton(
              onPressed: _saving ? null : _save,
              role: KeButtonRole.primary,
              label: context.l10n.save,
              isLoading: _saving,
            ),
          ),
        ],
      ),
      body: SafeArea(
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: KeTextField(
            controller: _controller,
            autofocus: true,
            expands: true,
            maxLines: null,
            minLines: null,
            enabled: !_saving,
            keyboardType: TextInputType.multiline,
            textAlignVertical: TextAlignVertical.top,
            errorText: _error,
          ),
        ),
      ),
    ),
  );
}
