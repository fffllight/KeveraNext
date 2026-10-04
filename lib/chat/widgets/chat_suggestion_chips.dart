import 'package:flutter/material.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class ChatSuggestionChips extends StatefulWidget {
  const ChatSuggestionChips({
    super.key,
    required this.suggestions,
    required this.composer,
    required this.status,
  });
  final List<String> suggestions;
  final TextEditingController composer;
  final String status;
  @override
  State<ChatSuggestionChips> createState() => _ChatSuggestionChipsState();
}

class _ChatSuggestionChipsState extends State<ChatSuggestionChips> {
  final _selected = <String>{};
  bool _inserting = false;
  late String _lastText;
  @override
  void initState() {
    super.initState();
    _lastText = widget.composer.text;
    widget.composer.addListener(_draftChanged);
  }

  void _draftChanged() {
    final changed = widget.composer.text != _lastText;
    _lastText = widget.composer.text;
    if (changed && !_inserting && _selected.isNotEmpty) {
      setState(_selected.clear);
    }
  }

  @override
  void dispose() {
    widget.composer.removeListener(_draftChanged);
    super.dispose();
  }

  @override
  void didUpdateWidget(ChatSuggestionChips oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.composer != widget.composer) {
      oldWidget.composer.removeListener(_draftChanged);
      _lastText = widget.composer.text;
      widget.composer.addListener(_draftChanged);
      _selected.clear();
    }
    if (!identical(oldWidget.suggestions, widget.suggestions)) {
      _selected.clear();
    }
  }

  void _insert(String text) {
    if (_selected.contains(text)) return;
    final current = widget.composer.text;
    final base = current.trim().isEmpty ? '' : current;
    final value =
        '$base${base.isEmpty || base.endsWith('\n') ? '' : '\n'}$text';
    _inserting = true;
    widget.composer.value = TextEditingValue(
      text: value,
      selection: TextSelection.collapsed(offset: value.length),
    );
    _inserting = false;
    setState(() => _selected.add(text));
  }

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
    child: ConstrainedBox(
      constraints: BoxConstraints(
        maxHeight: MediaQuery.sizeOf(context).height * .22,
      ),
      child: SingleChildScrollView(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (widget.status.isNotEmpty)
              Text(
                widget.status,
                style: Theme.of(context).textTheme.labelMedium,
              ),
            Wrap(
              spacing: 8,
              children: [
                for (final text in widget.suggestions)
                  KeChip(
                    key: ValueKey(text),
                    label: Text(text),
                    selected: _selected.contains(text),
                    onPressed: _selected.contains(text)
                        ? null
                        : () => _insert(text),
                  ),
              ],
            ),
          ],
        ),
      ),
    ),
  );
}
