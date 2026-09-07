import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/conversations/format_time.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/scene_state/scene_state_settings_dialog.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/tokens/ke_tokens.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class SceneStatePage extends StatefulWidget {
  const SceneStatePage({
    required this.core,
    required this.conversationId,
    this.characterId,
    super.key,
  });

  final KeveraCore core;
  final String conversationId;
  final String? characterId;

  @override
  State<SceneStatePage> createState() => _SceneStatePageState();
}

class _SceneStatePageState extends State<SceneStatePage> {
  bool _loading = true;
  bool _saving = false;
  bool _isEditing = false;
  String? _errorMessage;

  SceneStateSnapshotView? _snapshot;
  SceneStateView? _state;
  CharacterView? _character;
  Set<String> _lockedFields = {};

  // Environment controllers
  final _locationController = TextEditingController();
  final _timeController = TextEditingController();
  final _weatherController = TextEditingController();
  final _situationController = TextEditingController();

  // Character runtime controllers
  bool _charPresent = true;
  final _charLocationController = TextEditingController();
  final _charOutfitController = TextEditingController();
  final _charPoseController = TextEditingController();
  final _charActionController = TextEditingController();
  final _charExpressionController = TextEditingController();
  final _charPhysicalStateController = TextEditingController();
  final _charMentalContextController = TextEditingController();
  final _heldItemInputController = TextEditingController();
  List<String> _charHeldItems = [];

  // Affect state
  double _valence = 0;
  double _arousal = 50;
  double _stress = 0;
  double _control = 50;
  double _openness = 50;

  // Custom variables
  List<_EditableVariable> _editableVariables = [];

  String? get _targetCharacterId {
    if (widget.characterId != null) return widget.characterId;
    final characters = _state?.characters;
    return characters != null && characters.isNotEmpty
        ? characters.first.characterId
        : null;
  }

  CharacterRuntimeStateView? _targetCharacterState(SceneStateView? state) {
    final characterId = widget.characterId ?? _targetCharacterId;
    if (characterId == null || state == null) return null;
    for (final character in state.characters) {
      if (character.characterId == characterId) return character;
    }
    return null;
  }

  @override
  void initState() {
    super.initState();
    _loadData();
  }

  @override
  void dispose() {
    _locationController.dispose();
    _timeController.dispose();
    _weatherController.dispose();
    _situationController.dispose();

    _charLocationController.dispose();
    _charOutfitController.dispose();
    _charPoseController.dispose();
    _charActionController.dispose();
    _charExpressionController.dispose();
    _charPhysicalStateController.dispose();
    _charMentalContextController.dispose();
    _heldItemInputController.dispose();
    super.dispose();
  }

  Future<void> _loadData() async {
    setState(() {
      _loading = true;
      _errorMessage = null;
    });

    try {
      final snapshot = await widget.core.getActiveSceneSnapshot(
        conversationId: widget.conversationId,
      );
      final snapshotCharacterId = snapshot?.state.characters.isNotEmpty == true
          ? snapshot!.state.characters.first.characterId
          : null;
      final targetCharacterId = widget.characterId ?? snapshotCharacterId;
      CharacterView? character;
      if (targetCharacterId != null) {
        try {
          character = await widget.core.getCharacter(id: targetCharacterId);
        } on Object {
          // ignore character load error
        }
      }

      final sceneState =
          snapshot?.state ??
          const SceneStateView(
            scene: EnvironmentStateView(),
            characters: [],
            variables: [],
            lockedFields: [],
          );

      if (!mounted) return;
      setState(() {
        _snapshot = snapshot;
        _state = sceneState;
        _character = character;
        _lockedFields = sceneState.lockedFields.toSet();
        _loading = false;
        _populateEditControllers(sceneState);
      });
    } on Object catch (error) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _errorMessage = error is CoreError
            ? coreErrorMessage(context.l10n, error)
            : context.l10n.loadSceneStateFailed;
      });
    }
  }

  void _populateEditControllers(SceneStateView state) {
    _locationController.text = state.scene.location ?? '';
    _timeController.text = state.scene.time ?? '';
    _weatherController.text = state.scene.weather ?? '';
    _situationController.text = state.scene.situation ?? '';

    final char = _targetCharacterState(state);
    if (char != null) {
      _charPresent = char.present;
      _charLocationController.text = char.location ?? '';
      _charOutfitController.text = char.outfit ?? '';
      _charPoseController.text = char.pose ?? '';
      _charActionController.text = char.action ?? '';
      _charExpressionController.text = char.expression ?? '';
      _charPhysicalStateController.text = char.physicalState ?? '';
      _charMentalContextController.text = char.mentalContext ?? '';
      _charHeldItems = List<String>.from(char.heldItems);

      _valence = char.affect.valence.toDouble().clamp(-100, 100);
      _arousal = char.affect.arousal.toDouble().clamp(0, 100);
      _stress = char.affect.stress.toDouble().clamp(0, 100);
      _control = char.affect.control.toDouble().clamp(0, 100);
      _openness = char.affect.openness.toDouble().clamp(0, 100);
    } else {
      _charPresent = true;
      _charLocationController.clear();
      _charOutfitController.clear();
      _charPoseController.clear();
      _charActionController.clear();
      _charExpressionController.clear();
      _charPhysicalStateController.clear();
      _charMentalContextController.clear();
      _charHeldItems = [];

      _valence = 0;
      _arousal = 50;
      _stress = 0;
      _control = 50;
      _openness = 50;
    }

    _editableVariables = state.variables.map((v) {
      return _EditableVariable(
        key: v.key,
        typeName: v.typeName,
        stringValue: v.stringValue ?? '',
        numberValue: v.numberValue ?? 0,
        integerValue: v.integerValue?.toInt() ?? 0,
        boolValue: v.boolValue ?? false,
      );
    }).toList();
  }

  Future<void> _toggleLock(String path) async {
    final willLock = !_lockedFields.contains(path);
    setState(() {
      if (willLock) {
        _lockedFields.add(path);
      } else {
        _lockedFields.remove(path);
      }
    });

    try {
      final snapshot = await widget.core.setSceneStateFieldLock(
        conversationId: widget.conversationId,
        path: path,
        locked: willLock,
        expectedSnapshotId: _snapshot?.id,
        expectedRevision: _snapshot?.revision,
      );
      if (!mounted) return;
      setState(() {
        _snapshot = snapshot;
      });
      HapticFeedback.lightImpact();
    } on Object catch (error) {
      // Revert if failed
      setState(() {
        if (willLock) {
          _lockedFields.remove(path);
        } else {
          _lockedFields.add(path);
        }
      });
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              error is CoreError
                  ? coreErrorMessage(context.l10n, error)
                  : context.l10n.updateSceneLockFailed,
            ),
          ),
        );
      }
      return;
    }
  }

  bool get _hasNewCharacterState {
    return !_charPresent ||
        _charLocationController.text.trim().isNotEmpty ||
        _charOutfitController.text.trim().isNotEmpty ||
        _charPoseController.text.trim().isNotEmpty ||
        _charActionController.text.trim().isNotEmpty ||
        _charExpressionController.text.trim().isNotEmpty ||
        _charPhysicalStateController.text.trim().isNotEmpty ||
        _charMentalContextController.text.trim().isNotEmpty ||
        _charHeldItems.isNotEmpty ||
        _valence.round() != 0 ||
        _arousal.round() != 50 ||
        _stress.round() != 0 ||
        _control.round() != 50 ||
        _openness.round() != 50;
  }

  Future<void> _saveManualChanges() async {
    if (_saving) return;
    setState(() {
      _saving = true;
    });

    final targetCharId = _targetCharacterId;
    final updatedCharacters = List<CharacterRuntimeStateView>.from(
      _state?.characters ?? const [],
    );
    if (targetCharId != null) {
      final index = updatedCharacters.indexWhere(
        (character) => character.characterId == targetCharId,
      );
      if (index != -1 || _hasNewCharacterState) {
        final updatedCharacter = CharacterRuntimeStateView(
          characterId: targetCharId,
          present: _charPresent,
          location: _charLocationController.text.trim().isEmpty
              ? null
              : _charLocationController.text.trim(),
          outfit: _charOutfitController.text.trim().isEmpty
              ? null
              : _charOutfitController.text.trim(),
          pose: _charPoseController.text.trim().isEmpty
              ? null
              : _charPoseController.text.trim(),
          action: _charActionController.text.trim().isEmpty
              ? null
              : _charActionController.text.trim(),
          expression: _charExpressionController.text.trim().isEmpty
              ? null
              : _charExpressionController.text.trim(),
          physicalState: _charPhysicalStateController.text.trim().isEmpty
              ? null
              : _charPhysicalStateController.text.trim(),
          mentalContext: _charMentalContextController.text.trim().isEmpty
              ? null
              : _charMentalContextController.text.trim(),
          heldItems: List<String>.from(_charHeldItems),
          affect: AffectStateView(
            valence: _valence.round().clamp(-100, 100),
            arousal: _arousal.round().clamp(0, 100),
            stress: _stress.round().clamp(0, 100),
            control: _control.round().clamp(0, 100),
            openness: _openness.round().clamp(0, 100),
          ),
        );
        if (index == -1) {
          updatedCharacters.add(updatedCharacter);
        } else {
          updatedCharacters[index] = updatedCharacter;
        }
      }
    }

    final updatedVariables = _editableVariables
        .map((e) {
          return CustomVariableView(
            key: e.key.trim(),
            typeName: e.typeName,
            stringValue: e.typeName == 'string' ? e.stringValue : null,
            numberValue: e.typeName == 'number' ? e.numberValue : null,
            integerValue: e.typeName == 'integer' ? e.integerValue : null,
            boolValue: e.typeName == 'bool' ? e.boolValue : null,
          );
        })
        .where((v) => v.key.isNotEmpty)
        .toList();

    final input = SceneStateInput(
      scene: EnvironmentStateView(
        location: _locationController.text.trim().isEmpty
            ? null
            : _locationController.text.trim(),
        time: _timeController.text.trim().isEmpty
            ? null
            : _timeController.text.trim(),
        weather: _weatherController.text.trim().isEmpty
            ? null
            : _weatherController.text.trim(),
        situation: _situationController.text.trim().isEmpty
            ? null
            : _situationController.text.trim(),
      ),
      characters: updatedCharacters,
      variables: updatedVariables,
      lockedFields: _lockedFields.toList(),
    );

    try {
      final snapshot = await widget.core.updateSceneStateManually(
        conversationId: widget.conversationId,
        input: input,
        expectedSnapshotId: _snapshot?.id,
        expectedRevision: _snapshot?.revision,
      );
      if (!mounted) return;
      setState(() {
        _snapshot = snapshot;
        _state = snapshot.state;
        _lockedFields = snapshot.state.lockedFields.toSet();
        _isEditing = false;
        _saving = false;
        _populateEditControllers(snapshot.state);
      });
      ScaffoldMessenger.of(
        context,
      ).showSnackBar(SnackBar(content: Text(context.l10n.sceneStateUpdated)));
    } on Object catch (error) {
      if (!mounted) return;
      setState(() {
        _saving = false;
      });
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            error is CoreError
                ? coreErrorMessage(context.l10n, error)
                : context.l10n.updateSceneStateFailed,
          ),
        ),
      );
    }
  }

  void _addCustomVariableDialog() {
    final keyController = TextEditingController();
    String type = 'string';
    final valController = TextEditingController();

    showDialog<void>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, setDialogState) => AlertDialog(
          title: Text(context.l10n.addVariable),
          content: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextField(
                controller: keyController,
                decoration: InputDecoration(
                  labelText: context.l10n.keyLabel,
                  hintText: context.l10n.variableKeyHint,
                ),
              ),
              const SizedBox(height: 12),
              DropdownButtonFormField<String>(
                initialValue: type,
                decoration: InputDecoration(labelText: context.l10n.typeLabel),
                items: [
                  DropdownMenuItem(
                    value: 'string',
                    child: Text(context.l10n.typeString),
                  ),
                  DropdownMenuItem(
                    value: 'number',
                    child: Text(context.l10n.typeNumber),
                  ),
                  DropdownMenuItem(
                    value: 'integer',
                    child: Text(context.l10n.typeInteger),
                  ),
                  DropdownMenuItem(
                    value: 'bool',
                    child: Text(context.l10n.typeBoolean),
                  ),
                ],
                onChanged: (val) {
                  if (val != null) {
                    setDialogState(() => type = val);
                  }
                },
              ),
              const SizedBox(height: 12),
              if (type == 'bool')
                DropdownButtonFormField<bool>(
                  initialValue: true,
                  decoration: InputDecoration(
                    labelText: context.l10n.initialValue,
                  ),
                  items: [
                    DropdownMenuItem(
                      value: true,
                      child: Text(context.l10n.booleanTrue),
                    ),
                    DropdownMenuItem(
                      value: false,
                      child: Text(context.l10n.booleanFalse),
                    ),
                  ],
                  onChanged: (val) {
                    valController.text = (val ?? true).toString();
                  },
                )
              else
                TextField(
                  controller: valController,
                  keyboardType: (type == 'integer' || type == 'number')
                      ? TextInputType.number
                      : TextInputType.text,
                  decoration: InputDecoration(
                    labelText: context.l10n.valueLabel,
                  ),
                ),
            ],
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(context).pop(),
              child: Text(context.l10n.cancel),
            ),
            FilledButton(
              onPressed: () {
                final k = keyController.text.trim();
                if (k.isNotEmpty) {
                  setState(() {
                    _editableVariables.add(
                      _EditableVariable(
                        key: k,
                        typeName: type,
                        stringValue: type == 'string' ? valController.text : '',
                        numberValue: type == 'number'
                            ? double.tryParse(valController.text) ?? 0
                            : 0,
                        integerValue: type == 'integer'
                            ? int.tryParse(valController.text) ?? 0
                            : 0,
                        boolValue: type == 'bool'
                            ? (valController.text.toLowerCase() != 'false')
                            : false,
                      ),
                    );
                  });
                  Navigator.of(context).pop();
                }
              },
              child: Text(context.l10n.add),
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: context.l10n.sceneState,
        actions: [
          IconButton(
            tooltip: context.l10n.settings,
            icon: const Icon(Icons.settings_outlined),
            onPressed: () =>
                SceneStateSettingsDialog.show(context, widget.core),
          ),
          if (!_loading && _errorMessage == null)
            IconButton(
              tooltip: _isEditing
                  ? context.l10n.saveChanges
                  : context.l10n.editScene,
              icon: Icon(_isEditing ? Icons.check : Icons.edit_outlined),
              onPressed: _saving
                  ? null
                  : () {
                      if (_isEditing) {
                        _saveManualChanges();
                      } else {
                        setState(() => _isEditing = true);
                      }
                    },
            ),
        ],
      ),
      body: _buildBody(context),
    );
  }

  Widget _buildBody(BuildContext context) {
    final tokens = context.keTokens;

    if (_loading) {
      return const Center(child: CircularProgressIndicator());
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
                onPressed: _loadData,
                child: Text(context.l10n.retry),
              ),
            ],
          ),
        ),
      );
    }

    final topPadding =
        MediaQuery.viewPaddingOf(context).top + tokens.sizes.navHeight + 12;

    return ListView(
      padding: EdgeInsets.fromLTRB(16, topPadding, 16, 32),
      children: [
        _buildSnapshotHeader(context),
        SizedBox(height: tokens.spacing.md),
        _buildEnvironmentCard(context),
        if (_targetCharacterId != null) ...[
          SizedBox(height: tokens.spacing.md),
          _buildCharacterCard(context),
        ],
        SizedBox(height: tokens.spacing.md),
        _buildVariablesCard(context),
      ],
    );
  }

  Widget _buildSnapshotHeader(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final snapshot = _snapshot;

    final revisionText = snapshot != null
        ? context.l10n.revisionNumber(snapshot.revision.toString())
        : context.l10n.initialState;
    final timeText = snapshot != null
        ? formatActivityTime(snapshot.createdAtMs.toInt(), context.l10n)
        : context.l10n.notYetPersisted;

    return Container(
      padding: EdgeInsets.symmetric(
        horizontal: tokens.spacing.md,
        vertical: tokens.spacing.sm,
      ),
      decoration: BoxDecoration(
        color: colors.surfaceElevated,
        borderRadius: BorderRadius.circular(tokens.radii.card),
        border: Border.all(
          color: colors.separator.withValues(alpha: 0.25),
          width: 0.5,
        ),
      ),
      child: Row(
        children: [
          Icon(Icons.history_rounded, size: 18, color: colors.accent),
          SizedBox(width: tokens.spacing.sm),
          Text(
            revisionText,
            style: tokens.typography.caption.copyWith(
              fontWeight: FontWeight.bold,
              color: colors.textPrimary,
            ),
          ),
          const Spacer(),
          Text(
            timeText,
            style: tokens.typography.caption.copyWith(
              color: colors.textTertiary,
            ),
          ),
          if (_isEditing) ...[
            SizedBox(width: tokens.spacing.sm),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: colors.accent.withValues(alpha: 0.15),
                borderRadius: BorderRadius.circular(tokens.radii.full),
              ),
              child: Text(
                context.l10n.editing,
                style: tokens.typography.caption.copyWith(
                  color: colors.accent,
                  fontSize: 10,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildEnvironmentCard(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return KeCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(Icons.place_outlined, size: 20, color: colors.accent),
              SizedBox(width: tokens.spacing.xs),
              Text(
                context.l10n.environment,
                style: tokens.typography.headline.copyWith(
                  fontWeight: FontWeight.bold,
                ),
              ),
            ],
          ),
          SizedBox(height: tokens.spacing.sm),
          _buildFieldRow(
            context,
            path: 'scene.location',
            label: context.l10n.location,
            controller: _locationController,
            viewValue: _state?.scene.location,
            hint: context.l10n.locationHint,
          ),
          _buildFieldRow(
            context,
            path: 'scene.time',
            label: context.l10n.timeLabel,
            controller: _timeController,
            viewValue: _state?.scene.time,
            hint: context.l10n.timeHint,
          ),
          _buildFieldRow(
            context,
            path: 'scene.weather',
            label: context.l10n.weather,
            controller: _weatherController,
            viewValue: _state?.scene.weather,
            hint: context.l10n.weatherHint,
          ),
          _buildFieldRow(
            context,
            path: 'scene.situation',
            label: context.l10n.situation,
            controller: _situationController,
            viewValue: _state?.scene.situation,
            hint: context.l10n.situationHint,
            maxLines: 2,
          ),
        ],
      ),
    );
  }

  Widget _buildCharacterCard(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final characterId = _targetCharacterId!;
    final characterPath = 'characters.$characterId';
    final characterState = _targetCharacterState(_state);
    final charName = _character?.name ?? characterId;
    final presentPath = '$characterPath.present';
    final presentLocked = _lockedFields.contains(presentPath);

    return KeCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(Icons.person_outline, size: 20, color: colors.accent),
              SizedBox(width: tokens.spacing.xs),
              Expanded(
                child: Text(
                  charName,
                  style: tokens.typography.headline.copyWith(
                    fontWeight: FontWeight.bold,
                  ),
                ),
              ),
              if (_isEditing)
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      context.l10n.present,
                      style: tokens.typography.caption,
                    ),
                    Switch(
                      value: _charPresent,
                      onChanged: (v) => setState(() => _charPresent = v),
                    ),
                    IconButton(
                      key: ValueKey('scene_state_lock_$presentPath'),
                      iconSize: 16,
                      visualDensity: VisualDensity.compact,
                      icon: Icon(
                        presentLocked ? Icons.lock : Icons.lock_open_outlined,
                        color: presentLocked
                            ? colors.accent
                            : colors.textTertiary,
                      ),
                      onPressed: () => _toggleLock(presentPath),
                    ),
                  ],
                )
              else if (!_charPresent)
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 2,
                  ),
                  decoration: BoxDecoration(
                    color: colors.textTertiary.withValues(alpha: 0.15),
                    borderRadius: BorderRadius.circular(tokens.radii.full),
                  ),
                  child: Text(
                    context.l10n.absent,
                    style: tokens.typography.caption.copyWith(fontSize: 10),
                  ),
                ),
            ],
          ),
          SizedBox(height: tokens.spacing.md),
          Text(
            context.l10n.affectState,
            style: tokens.typography.subheadline.copyWith(
              fontWeight: FontWeight.w600,
              color: colors.textSecondary,
            ),
          ),
          SizedBox(height: tokens.spacing.xs),
          _buildAffectBar(
            context,
            path: '$characterPath.affect.valence',
            label: context.l10n.valence,
            description: context.l10n.valenceDescription,
            value: _valence,
            min: -100,
            max: 100,
            onChanged: (v) => setState(() => _valence = v),
          ),
          _buildAffectBar(
            context,
            path: '$characterPath.affect.arousal',
            label: context.l10n.arousal,
            description: context.l10n.arousalDescription,
            value: _arousal,
            min: 0,
            max: 100,
            onChanged: (v) => setState(() => _arousal = v),
          ),
          _buildAffectBar(
            context,
            path: '$characterPath.affect.stress',
            label: context.l10n.stress,
            description: context.l10n.stressDescription,
            value: _stress,
            min: 0,
            max: 100,
            onChanged: (v) => setState(() => _stress = v),
          ),
          _buildAffectBar(
            context,
            path: '$characterPath.affect.control',
            label: context.l10n.control,
            description: context.l10n.controlDescription,
            value: _control,
            min: 0,
            max: 100,
            onChanged: (v) => setState(() => _control = v),
          ),
          _buildAffectBar(
            context,
            path: '$characterPath.affect.openness',
            label: context.l10n.openness,
            description: context.l10n.opennessDescription,
            value: _openness,
            min: 0,
            max: 100,
            onChanged: (v) => setState(() => _openness = v),
          ),
          const Divider(height: 24),
          Text(
            context.l10n.runtimeDescriptors,
            style: tokens.typography.subheadline.copyWith(
              fontWeight: FontWeight.w600,
              color: colors.textSecondary,
            ),
          ),
          SizedBox(height: tokens.spacing.xs),
          _buildFieldRow(
            context,
            path: '$characterPath.location',
            label: context.l10n.location,
            controller: _charLocationController,
            viewValue: characterState?.location,
            hint: context.l10n.characterLocationHint,
          ),
          _buildFieldRow(
            context,
            path: '$characterPath.outfit',
            label: context.l10n.outfit,
            controller: _charOutfitController,
            viewValue: characterState?.outfit,
            hint: context.l10n.outfitHint,
          ),
          _buildFieldRow(
            context,
            path: '$characterPath.pose',
            label: context.l10n.pose,
            controller: _charPoseController,
            viewValue: characterState?.pose,
            hint: context.l10n.poseHint,
          ),
          _buildFieldRow(
            context,
            path: '$characterPath.action',
            label: context.l10n.actionLabel,
            controller: _charActionController,
            viewValue: characterState?.action,
            hint: context.l10n.actionHint,
          ),
          _buildFieldRow(
            context,
            path: '$characterPath.expression',
            label: context.l10n.expression,
            controller: _charExpressionController,
            viewValue: characterState?.expression,
            hint: context.l10n.expressionHint,
          ),
          _buildFieldRow(
            context,
            path: '$characterPath.physical_state',
            label: context.l10n.physicalState,
            controller: _charPhysicalStateController,
            viewValue: characterState?.physicalState,
            hint: context.l10n.physicalStateHint,
          ),
          _buildFieldRow(
            context,
            path: '$characterPath.mental_context',
            label: context.l10n.mentalContext,
            controller: _charMentalContextController,
            viewValue: characterState?.mentalContext,
            hint: context.l10n.mentalContextHint,
            maxLines: 2,
          ),
          SizedBox(height: tokens.spacing.sm),
          _buildHeldItemsSection(context, characterPath),
        ],
      ),
    );
  }

  Widget _buildHeldItemsSection(BuildContext context, String characterPath) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final path = '$characterPath.held_items';
    final isLocked = _lockedFields.contains(path);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                context.l10n.heldItems,
                style: tokens.typography.caption.copyWith(
                  fontWeight: FontWeight.w600,
                  color: colors.textSecondary,
                ),
              ),
            ),
            IconButton(
              key: ValueKey('scene_state_lock_$path'),
              iconSize: 16,
              visualDensity: VisualDensity.compact,
              icon: Icon(
                isLocked ? Icons.lock : Icons.lock_open_outlined,
                color: isLocked ? colors.accent : colors.textTertiary,
              ),
              onPressed: () => _toggleLock(path),
            ),
          ],
        ),
        Wrap(
          spacing: 6,
          runSpacing: 4,
          children: [
            for (int i = 0; i < _charHeldItems.length; i++)
              Chip(
                label: Text(_charHeldItems[i]),
                onDeleted: _isEditing
                    ? () => setState(() => _charHeldItems.removeAt(i))
                    : null,
                visualDensity: VisualDensity.compact,
              ),
            if (_charHeldItems.isEmpty && !_isEditing)
              Text(
                context.l10n.noneParenthesized,
                style: tokens.typography.caption.copyWith(
                  color: colors.textTertiary,
                ),
              ),
          ],
        ),
        if (_isEditing) ...[
          SizedBox(height: tokens.spacing.xs),
          Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _heldItemInputController,
                  decoration: InputDecoration(
                    hintText: context.l10n.addHeldItemHint,
                    isDense: true,
                    contentPadding: const EdgeInsets.symmetric(
                      horizontal: 10,
                      vertical: 8,
                    ),
                  ),
                  onSubmitted: (val) {
                    if (val.trim().isNotEmpty) {
                      setState(() {
                        _charHeldItems.add(val.trim());
                        _heldItemInputController.clear();
                      });
                    }
                  },
                ),
              ),
              const SizedBox(width: 8),
              IconButton.filledTonal(
                icon: const Icon(Icons.add, size: 18),
                onPressed: () {
                  final text = _heldItemInputController.text.trim();
                  if (text.isNotEmpty) {
                    setState(() {
                      _charHeldItems.add(text);
                      _heldItemInputController.clear();
                    });
                  }
                },
              ),
            ],
          ),
        ],
      ],
    );
  }

  Widget _buildAffectBar(
    BuildContext context, {
    required String path,
    required String label,
    required String description,
    required double value,
    required double min,
    required double max,
    required ValueChanged<double> onChanged,
  }) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isLocked = _lockedFields.contains(path);

    final normalized = (value - min) / (max - min);

    return Padding(
      padding: EdgeInsets.symmetric(vertical: tokens.spacing.xs),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  label,
                  style: tokens.typography.bodyMedium.copyWith(
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              Text(
                '${value.round()}',
                style: tokens.typography.caption.copyWith(
                  color: colors.accent,
                  fontWeight: FontWeight.bold,
                ),
              ),
              const SizedBox(width: 4),
              IconButton(
                key: ValueKey('scene_state_lock_$path'),
                iconSize: 16,
                visualDensity: VisualDensity.compact,
                icon: Icon(
                  isLocked ? Icons.lock : Icons.lock_open_outlined,
                  color: isLocked ? colors.accent : colors.textTertiary,
                ),
                onPressed: () => _toggleLock(path),
              ),
            ],
          ),
          if (_isEditing)
            Slider(
              value: value,
              min: min,
              max: max,
              divisions: (max - min).toInt(),
              onChanged: onChanged,
            )
          else
            ClipRRect(
              borderRadius: BorderRadius.circular(tokens.radii.full),
              child: LinearProgressIndicator(
                value: normalized.clamp(0.0, 1.0),
                minHeight: 6,
                backgroundColor: colors.surfaceElevated,
                valueColor: AlwaysStoppedAnimation<Color>(colors.accent),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildVariablesCard(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    return KeCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(Icons.data_object_rounded, size: 20, color: colors.accent),
              SizedBox(width: tokens.spacing.xs),
              Expanded(
                child: Text(
                  context.l10n.customVariables,
                  style: tokens.typography.headline.copyWith(
                    fontWeight: FontWeight.bold,
                  ),
                ),
              ),
              if (_isEditing)
                IconButton.filledTonal(
                  icon: const Icon(Icons.add, size: 18),
                  tooltip: context.l10n.addVariable,
                  onPressed: _addCustomVariableDialog,
                ),
            ],
          ),
          SizedBox(height: tokens.spacing.sm),
          if (_editableVariables.isEmpty)
            Padding(
              padding: EdgeInsets.symmetric(vertical: tokens.spacing.sm),
              child: Text(
                context.l10n.noCustomVariables,
                style: tokens.typography.caption.copyWith(
                  color: colors.textTertiary,
                ),
              ),
            )
          else
            ListView.separated(
              shrinkWrap: true,
              physics: const NeverScrollableScrollPhysics(),
              itemCount: _editableVariables.length,
              separatorBuilder: (_, _) => const Divider(height: 12),
              itemBuilder: (context, index) {
                final variable = _editableVariables[index];
                final path = 'variables.${variable.key}';
                final isLocked = _lockedFields.contains(path);

                return Row(
                  children: [
                    Expanded(
                      flex: 2,
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            variable.key,
                            style: tokens.typography.bodyMedium.copyWith(
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          Text(
                            _variableTypeLabel(context, variable.typeName),
                            style: tokens.typography.caption.copyWith(
                              color: colors.textTertiary,
                              fontSize: 10,
                            ),
                          ),
                        ],
                      ),
                    ),
                    Expanded(
                      flex: 3,
                      child: _isEditing
                          ? _buildVariableEditor(variable)
                          : Text(
                              _formatVariableDisplay(variable),
                              style: tokens.typography.bodyMedium,
                            ),
                    ),
                    IconButton(
                      key: ValueKey('scene_state_lock_$path'),
                      iconSize: 16,
                      visualDensity: VisualDensity.compact,
                      icon: Icon(
                        isLocked ? Icons.lock : Icons.lock_open_outlined,
                        color: isLocked ? colors.accent : colors.textTertiary,
                      ),
                      onPressed: () => _toggleLock(path),
                    ),
                    if (_isEditing)
                      IconButton(
                        iconSize: 16,
                        visualDensity: VisualDensity.compact,
                        icon: Icon(Icons.delete_outline, color: colors.danger),
                        onPressed: () {
                          setState(() => _editableVariables.removeAt(index));
                        },
                      ),
                  ],
                );
              },
            ),
        ],
      ),
    );
  }

  Widget _buildVariableEditor(_EditableVariable v) {
    if (v.typeName == 'bool') {
      return Switch(
        value: v.boolValue,
        onChanged: (val) => setState(() => v.boolValue = val),
      );
    }
    return TextField(
      controller:
          TextEditingController(
              text: v.typeName == 'string'
                  ? v.stringValue
                  : v.typeName == 'integer'
                  ? v.integerValue.toString()
                  : v.numberValue.toString(),
            )
            ..selection = TextSelection.collapsed(
              offset:
                  (v.typeName == 'string'
                          ? v.stringValue
                          : v.typeName == 'integer'
                          ? v.integerValue.toString()
                          : v.numberValue.toString())
                      .length,
            ),
      keyboardType: (v.typeName == 'number' || v.typeName == 'integer')
          ? TextInputType.number
          : TextInputType.text,
      decoration: const InputDecoration(
        isDense: true,
        contentPadding: EdgeInsets.symmetric(horizontal: 8, vertical: 6),
      ),
      onChanged: (val) {
        if (v.typeName == 'string') {
          v.stringValue = val;
        } else if (v.typeName == 'integer') {
          v.integerValue = int.tryParse(val) ?? 0;
        } else {
          v.numberValue = double.tryParse(val) ?? 0;
        }
      },
    );
  }

  String _formatVariableDisplay(_EditableVariable v) {
    if (v.typeName == 'bool') return v.boolValue.toString();
    if (v.typeName == 'integer') return v.integerValue.toString();
    if (v.typeName == 'number') return v.numberValue.toString();
    return v.stringValue;
  }

  String _variableTypeLabel(BuildContext context, String typeName) =>
      switch (typeName) {
        'string' => context.l10n.typeString,
        'number' => context.l10n.typeNumber,
        'integer' => context.l10n.typeInteger,
        'bool' => context.l10n.typeBoolean,
        _ => typeName,
      };

  Widget _buildFieldRow(
    BuildContext context, {
    required String path,
    required String label,
    required TextEditingController controller,
    required String? viewValue,
    required String hint,
    int maxLines = 1,
  }) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final isLocked = _lockedFields.contains(path);

    return Padding(
      padding: EdgeInsets.symmetric(vertical: tokens.spacing.xs),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          SizedBox(
            width: 90,
            child: Text(
              label,
              style: tokens.typography.caption.copyWith(
                fontWeight: FontWeight.w600,
                color: colors.textSecondary,
              ),
            ),
          ),
          Expanded(
            child: _isEditing
                ? TextField(
                    controller: controller,
                    maxLines: maxLines,
                    decoration: InputDecoration(
                      hintText: hint,
                      isDense: true,
                      contentPadding: const EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 6,
                      ),
                    ),
                  )
                : Text(
                    (viewValue != null && viewValue.isNotEmpty)
                        ? viewValue
                        : '—',
                    style: tokens.typography.bodyMedium.copyWith(
                      color: (viewValue != null && viewValue.isNotEmpty)
                          ? colors.textPrimary
                          : colors.textTertiary,
                    ),
                  ),
          ),
          IconButton(
            key: ValueKey('scene_state_lock_$path'),
            iconSize: 16,
            visualDensity: VisualDensity.compact,
            icon: Icon(
              isLocked ? Icons.lock : Icons.lock_open_outlined,
              color: isLocked ? colors.accent : colors.textTertiary,
            ),
            onPressed: () => _toggleLock(path),
          ),
        ],
      ),
    );
  }
}

class _EditableVariable {
  _EditableVariable({
    required this.key,
    required this.typeName,
    required this.stringValue,
    required this.numberValue,
    required this.integerValue,
    required this.boolValue,
  });

  String key;
  String typeName;
  String stringValue;
  double numberValue;
  int integerValue;
  bool boolValue;
}
