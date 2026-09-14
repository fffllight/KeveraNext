import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/interop.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class CharacterCardEditorPage extends StatefulWidget {
  const CharacterCardEditorPage({
    required this.core,
    required this.id,
    super.key,
  });

  final KeveraCore core;
  final String id;

  static Future<void> show(BuildContext context, KeveraCore core, String id) =>
      Navigator.of(context).push<void>(
        MaterialPageRoute(
          builder: (_) => CharacterCardEditorPage(core: core, id: id),
        ),
      );

  @override
  State<CharacterCardEditorPage> createState() =>
      _CharacterCardEditorPageState();
}

class _CharacterCardEditorPageState extends State<CharacterCardEditorPage> {
  final _fields = List.generate(8, (_) => TextEditingController());
  final List<TextEditingController> _greetings = [];
  bool _loading = true;
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final character = await widget.core.getCharacterCardFields(id: widget.id);
      if (!mounted) return;
      final values = [
        character.name,
        character.description,
        character.personality,
        character.scenario,
        character.exampleDialogue,
        character.systemPrompt,
        character.postHistoryInstructions,
        character.firstMessage,
      ];
      for (var index = 0; index < values.length; index++) {
        _fields[index].text = values[index];
      }
      _greetings.addAll(
        character.alternateGreetings.map(
          (value) => TextEditingController(text: value),
        ),
      );
      setState(() => _loading = false);
    } on Object catch (error) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _error = error is CoreError
            ? coreErrorMessage(context.l10n, error)
            : context.l10n.loadRpLibraryFailed;
      });
    }
  }

  @override
  void dispose() {
    for (final controller in [..._fields, ..._greetings]) {
      controller.dispose();
    }
    super.dispose();
  }

  Future<void> _save() async {
    if (_saving) return;
    setState(() => _saving = true);
    try {
      await widget.core.updateCharacterCardFields(
        id: widget.id,
        input: CharacterCardEditInput(
          name: _fields[0].text,
          description: _fields[1].text,
          personality: _fields[2].text,
          scenario: _fields[3].text,
          exampleDialogue: _fields[4].text,
          systemPrompt: _fields[5].text,
          postHistoryInstructions: _fields[6].text,
          firstMessage: _fields[7].text,
          alternateGreetings: _greetings.map((item) => item.text).toList(),
        ),
      );
      if (mounted) Navigator.pop(context);
    } on Object catch (error) {
      if (!mounted) return;
      setState(() => _saving = false);
      showKeNotice(
        context,
        error is CoreError
            ? coreErrorMessage(context.l10n, error)
            : context.l10n.interopSaveFailed,
      );
    }
  }

  void _removeGreeting(TextEditingController greeting) {
    setState(() => _greetings.remove(greeting));
    WidgetsBinding.instance.addPostFrameCallback((_) => greeting.dispose());
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final tokens = context.keTokens;
    final labels = [
      l10n.characterName,
      l10n.interopDescription,
      l10n.interopPersonality,
      l10n.scenario,
      l10n.exampleDialogue,
      l10n.systemPrompt,
      l10n.interopPostHistory,
      l10n.interopFirstMessage,
    ];
    return Scaffold(
      appBar: KeAppBar(
        title: l10n.editCharacter,
        actions: [
          Padding(
            padding: EdgeInsets.only(right: tokens.spacing.sm),
            child: KeButton(
              onPressed: _loading || _saving ? null : _save,
              isLoading: _saving,
              role: KeButtonRole.primary,
              label: l10n.save,
            ),
          ),
        ],
      ),
      body: SafeArea(
        child: _error != null
            ? Center(child: Text(_error!))
            : _loading
            ? const Center(child: KeActivityIndicator())
            : ListView(
                padding: EdgeInsets.all(tokens.spacing.lg),
                children: [
                  for (var index = 0; index < labels.length; index++) ...[
                    KeTextField(
                      controller: _fields[index],
                      enabled: !_saving,
                      minLines: index == 0 ? 1 : 3,
                      maxLines: index == 0 ? 1 : 10,
                      label: labels[index],
                    ),
                    SizedBox(height: tokens.spacing.lg),
                  ],
                  Text(
                    l10n.interopAlternateGreetings,
                    style: tokens.typography.headline,
                  ),
                  SizedBox(height: tokens.spacing.md),
                  for (final greeting in _greetings)
                    Padding(
                      key: ObjectKey(greeting),
                      padding: EdgeInsets.only(bottom: tokens.spacing.md),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Expanded(
                            child: KeTextField(
                              controller: greeting,
                              enabled: !_saving,
                              minLines: 3,
                              maxLines: 8,
                              label: l10n.interopFirstMessage,
                            ),
                          ),
                          SizedBox(width: tokens.spacing.sm),
                          KeIconButton(
                            tooltip: l10n.delete,
                            onPressed: _saving
                                ? null
                                : () => _removeGreeting(greeting),
                            icon: Icons.delete_outline,
                          ),
                        ],
                      ),
                    ),
                  Align(
                    alignment: Alignment.centerLeft,
                    child: KeButton(
                      onPressed: _saving
                          ? null
                          : () => setState(
                              () => _greetings.add(TextEditingController()),
                            ),
                      role: KeButtonRole.secondary,
                      icon: Icons.add,
                      label: l10n.interopAddGreeting,
                    ),
                  ),
                ],
              ),
      ),
    );
  }
}
