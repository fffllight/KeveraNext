import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/scene_state/scene_state_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';

class SceneStateDiffSheet extends StatefulWidget {
  const SceneStateDiffSheet({
    required this.core,
    required this.conversationId,
    required this.messageId,
    this.characterId,
    this.initialChanges,
    super.key,
  });

  final KeveraCore core;
  final String conversationId;
  final String messageId;
  final String? characterId;
  final List<SceneStateChangeView>? initialChanges;

  static Future<void> show({
    required BuildContext context,
    required KeveraCore core,
    required String conversationId,
    required String messageId,
    String? characterId,
    List<SceneStateChangeView>? initialChanges,
  }) {
    return showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: Colors.transparent,
      builder: (context) => SceneStateDiffSheet(
        core: core,
        conversationId: conversationId,
        messageId: messageId,
        characterId: characterId,
        initialChanges: initialChanges,
      ),
    );
  }

  @override
  State<SceneStateDiffSheet> createState() => _SceneStateDiffSheetState();
}

class _SceneStateDiffSheetState extends State<SceneStateDiffSheet> {
  List<SceneStateChangeView>? _changes;
  final Map<String, String> _characterNames = {};
  bool _loading = false;
  String? _errorMessage;

  @override
  void initState() {
    super.initState();
    if (widget.initialChanges != null) {
      _changes = widget.initialChanges;
      _loadCharacterNames(widget.initialChanges!);
    } else {
      _loadChanges();
    }
  }

  Future<void> _loadChanges() async {
    setState(() {
      _loading = true;
      _errorMessage = null;
    });
    try {
      final changes = await widget.core.listSceneStateChanges(
        conversationId: widget.conversationId,
        messageId: widget.messageId,
      );
      if (!mounted) return;
      setState(() {
        _changes = changes;
        _loading = false;
      });
      _loadCharacterNames(changes);
    } on Object catch (error) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _errorMessage = error is CoreError
            ? coreErrorMessage(context.l10n, error)
            : context.l10n.loadSceneChangesFailed;
      });
    }
  }

  Future<void> _loadCharacterNames(List<SceneStateChangeView> changes) async {
    final ids = changes
        .map((change) => change.path.split('.'))
        .where((parts) => parts.length >= 3 && parts.first == 'characters')
        .map((parts) => parts[1])
        .toSet();
    for (final id in ids) {
      try {
        final character = await widget.core.getCharacter(id: id);
        if (!mounted) return;
        if (character != null && character.name.trim().isNotEmpty) {
          setState(() => _characterNames[id] = character.name);
        }
      } on Object {
        // A missing character name must not hide the recorded changes.
        if (!mounted) return;
      }
    }
  }

  String _changeTitle(SceneStateChangeView change) {
    final parts = change.path.split('.');
    if (parts.firstOrNull == 'variables' && parts.length >= 2) {
      return parts.skip(1).join('.');
    }
    final field = _fieldLabel(context.l10n, parts.lastOrNull ?? change.label);
    if (parts.length < 3 || parts.first != 'characters') return field;
    return '${_characterNames[parts[1]] ?? context.l10n.character} · $field';
  }

  String _fieldLabel(AppLocalizations l10n, String field) => switch (field) {
    'location' => l10n.location,
    'time' => l10n.timeLabel,
    'weather' => l10n.weather,
    'situation' => l10n.situation,
    'present' => l10n.present,
    'outfit' => l10n.outfit,
    'pose' => l10n.pose,
    'action' => l10n.actionLabel,
    'expression' => l10n.expression,
    'physical_state' => l10n.physicalState,
    'mental_context' => l10n.mentalContext,
    'held_items' => l10n.heldItems,
    'valence' => l10n.valence,
    'arousal' => l10n.arousal,
    'stress' => l10n.stress,
    'control' => l10n.control,
    'openness' => l10n.openness,
    _ => field,
  };

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return Container(
      constraints: BoxConstraints(
        maxHeight: MediaQuery.sizeOf(context).height * 0.75,
      ),
      decoration: BoxDecoration(
        color: colors.surface,
        borderRadius: BorderRadius.vertical(
          top: Radius.circular(tokens.radii.sheet),
        ),
      ),
      child: SafeArea(
        top: false,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Center(
              child: Container(
                width: tokens.sizes.sheetHandleWidth,
                height: tokens.sizes.sheetHandleHeight,
                margin: const EdgeInsets.only(top: 8, bottom: 4),
                decoration: BoxDecoration(
                  color: colors.separator,
                  borderRadius: BorderRadius.circular(tokens.radii.full),
                ),
              ),
            ),
            Padding(
              padding: EdgeInsets.symmetric(
                horizontal: tokens.spacing.lg,
                vertical: tokens.spacing.sm,
              ),
              child: Row(
                children: [
                  Icon(
                    Icons.auto_awesome_outlined,
                    size: 20,
                    color: colors.accent,
                  ),
                  SizedBox(width: tokens.spacing.sm),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          context.l10n.sceneChanges,
                          style: tokens.typography.headline.copyWith(
                            color: colors.textPrimary,
                            fontWeight: FontWeight.bold,
                          ),
                        ),
                        if (_changes != null)
                          Text(
                            context.l10n.turnUpdateCount(_changes!.length),
                            style: tokens.typography.caption.copyWith(
                              color: colors.textSecondary,
                            ),
                          ),
                      ],
                    ),
                  ),
                  IconButton(
                    icon: const Icon(Icons.close),
                    onPressed: () => Navigator.of(context).pop(),
                  ),
                ],
              ),
            ),
            const Divider(height: 1),
            Flexible(child: _buildContent(context)),
            const Divider(height: 1),
            Padding(
              padding: EdgeInsets.all(tokens.spacing.md),
              child: FilledButton.tonalIcon(
                onPressed: () {
                  Navigator.of(context).pop();
                  Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => SceneStatePage(
                        core: widget.core,
                        conversationId: widget.conversationId,
                        characterId: widget.characterId,
                      ),
                    ),
                  );
                },
                icon: const Icon(Icons.explore_outlined, size: 18),
                label: Text(context.l10n.viewCurrentSceneState),
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildContent(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    if (_loading) {
      return const Center(
        child: Padding(
          padding: EdgeInsets.all(32),
          child: CircularProgressIndicator(),
        ),
      );
    }

    if (_errorMessage != null) {
      return Center(
        child: Padding(
          padding: EdgeInsets.all(tokens.spacing.lg),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                _errorMessage!,
                style: TextStyle(color: Theme.of(context).colorScheme.error),
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 12),
              FilledButton.tonal(
                onPressed: _loadChanges,
                child: Text(context.l10n.retry),
              ),
            ],
          ),
        ),
      );
    }

    final changes = _changes;
    if (changes == null || changes.isEmpty) {
      return Center(
        child: Padding(
          padding: EdgeInsets.all(tokens.spacing.xl),
          child: Text(
            context.l10n.noSceneChanges,
            style: tokens.typography.subheadline.copyWith(
              color: colors.textSecondary,
            ),
          ),
        ),
      );
    }

    return ListView.separated(
      padding: EdgeInsets.all(tokens.spacing.md),
      itemCount: changes.length,
      separatorBuilder: (_, _) => SizedBox(height: tokens.spacing.sm),
      itemBuilder: (context, index) {
        final change = changes[index];
        return Container(
          padding: EdgeInsets.all(tokens.spacing.md),
          decoration: BoxDecoration(
            color: colors.surfaceElevated,
            borderRadius: BorderRadius.circular(tokens.radii.card),
            border: Border.all(
              color: colors.separator.withValues(alpha: 0.3),
              width: 0.5,
            ),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Tooltip(
                message: '${_changeTitle(change)}\n${change.path}',
                child: Text(
                  _changeTitle(change),
                  style: tokens.typography.bodyMedium.copyWith(
                    fontWeight: FontWeight.w600,
                    color: colors.textPrimary,
                  ),
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              SizedBox(height: tokens.spacing.sm),
              Row(
                children: [
                  Expanded(
                    child: Container(
                      padding: EdgeInsets.symmetric(
                        horizontal: tokens.spacing.sm,
                        vertical: tokens.spacing.xs,
                      ),
                      decoration: BoxDecoration(
                        color: colors.surface,
                        borderRadius: BorderRadius.circular(tokens.radii.xs),
                      ),
                      child: Text(
                        change.oldValue.isEmpty
                            ? context.l10n.emptyValue
                            : change.oldValue,
                        style: tokens.typography.caption.copyWith(
                          color: colors.textSecondary,
                          decoration: TextDecoration.lineThrough,
                        ),
                        maxLines: 3,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  ),
                  Padding(
                    padding: EdgeInsets.symmetric(
                      horizontal: tokens.spacing.xs,
                    ),
                    child: Icon(
                      Icons.arrow_forward_rounded,
                      size: 14,
                      color: colors.textTertiary,
                    ),
                  ),
                  Expanded(
                    child: Container(
                      padding: EdgeInsets.symmetric(
                        horizontal: tokens.spacing.sm,
                        vertical: tokens.spacing.xs,
                      ),
                      decoration: BoxDecoration(
                        color: colors.accent.withValues(alpha: 0.12),
                        borderRadius: BorderRadius.circular(tokens.radii.xs),
                      ),
                      child: Text(
                        change.newValue.isEmpty
                            ? context.l10n.clearedValue
                            : change.newValue,
                        style: tokens.typography.caption.copyWith(
                          color: colors.accent,
                          fontWeight: FontWeight.w600,
                        ),
                        maxLines: 3,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        );
      },
    );
  }
}
