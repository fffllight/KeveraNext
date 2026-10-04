import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/scene_state/scene_state_diff_sheet.dart';
import 'package:kevera_next/scene_state/scene_state_page.dart';
import 'package:kevera_next/scene_state/scene_state_settings_dialog.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/scene_state.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

import 'helpers/message_bubble_for_testing.dart';

class FakeSceneStateCore implements KeveraCore {
  FakeSceneStateCore({
    SceneStateSettingsView? settings,
    this.snapshot,
    List<SceneStateChangeView>? changes,
  }) : settings =
           settings ??
           const SceneStateSettingsView(
             enabled: true,
             allowModelUpdates: true,
             injectIntoPrompt: true,
             showStateChanges: true,
           ),
       changes = changes ?? [];

  SceneStateSettingsView settings;
  SceneStateSnapshotView? snapshot;
  List<SceneStateChangeView> changes;

  bool setSettingsCalled = false;
  bool updateManuallyCalled = false;
  bool setLockCalled = false;
  String? lastLockedPath;
  bool? lastLockValue;
  SceneStateInput? lastManualInput;
  String? lastExpectedSnapshotId;
  int? lastExpectedRevision;
  String? lastLockExpectedSnapshotId;
  int? lastLockExpectedRevision;

  @override
  Future<SceneStateSettingsView> getSceneStateSettings() async => settings;

  @override
  Future<void> setSceneStateSettings({
    required SceneStateSettingsView settings,
  }) async {
    setSettingsCalled = true;
    this.settings = settings;
  }

  @override
  Future<SceneStateSnapshotView?> getActiveSceneSnapshot({
    required String conversationId,
  }) async => snapshot;

  @override
  Future<List<SceneStateChangeView>> listSceneStateChanges({
    required String conversationId,
    required String messageId,
  }) async => changes;

  @override
  Future<CharacterView?> getCharacter({required String id}) async {
    return CharacterView(
      id: id,
      name: 'Alice',
      definition: 'A test character',
      alternateGreetings: const [],
      createdAtMs: 0,
      updatedAtMs: 0,
    );
  }

  @override
  Future<SceneStateSnapshotView> setSceneStateFieldLock({
    required String conversationId,
    required String path,
    required bool locked,
    String? expectedSnapshotId,
    int? expectedRevision,
  }) async {
    setLockCalled = true;
    lastLockedPath = path;
    lastLockValue = locked;
    lastLockExpectedSnapshotId = expectedSnapshotId;
    lastLockExpectedRevision = expectedRevision;
    final currentSnapshot = snapshot;
    final updatedSnapshot = SceneStateSnapshotView(
      id: currentSnapshot?.id ?? 'snap-lock',
      conversationId: conversationId,
      parentSnapshotId: currentSnapshot?.parentSnapshotId,
      anchorMessageId: currentSnapshot?.anchorMessageId,
      revision: (currentSnapshot?.revision ?? 0) + 1,
      state:
          currentSnapshot?.state ??
          const SceneStateView(
            scene: EnvironmentStateView(),
            characters: [],
            variables: [],
            lockedFields: [],
          ),
      createdAtMs: 1700000000000,
    );
    snapshot = updatedSnapshot;
    return updatedSnapshot;
  }

  @override
  Future<SceneStateSnapshotView> updateSceneStateManually({
    required String conversationId,
    required SceneStateInput input,
    String? expectedSnapshotId,
    int? expectedRevision,
  }) async {
    updateManuallyCalled = true;
    lastManualInput = input;
    lastExpectedSnapshotId = expectedSnapshotId;
    lastExpectedRevision = expectedRevision;
    final updated = SceneStateView(
      scene: input.scene,
      characters: input.characters,
      variables: input.variables,
      lockedFields: input.lockedFields,
    );
    final currentSnapshot = snapshot;
    final updatedSnapshot = SceneStateSnapshotView(
      id: currentSnapshot?.id ?? 'snap-updated',
      conversationId: conversationId,
      parentSnapshotId: currentSnapshot?.parentSnapshotId,
      anchorMessageId: currentSnapshot?.anchorMessageId,
      revision: (currentSnapshot?.revision ?? 0) + 1,
      state: updated,
      createdAtMs: 1700000000000,
    );
    snapshot = updatedSnapshot;
    return updatedSnapshot;
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  Widget wrapWithTheme(Widget child) {
    return MaterialApp(
      theme: KeveraTheme.light(),
      home: Scaffold(body: child),
    );
  }

  group('SceneStateSettingsDialog', () {
    testWidgets('loads and allows saving settings', (tester) async {
      final fakeCore = FakeSceneStateCore();

      await tester.pumpWidget(
        wrapWithTheme(SceneStateSettingsDialog(core: fakeCore)),
      );
      await tester.pumpAndSettle();

      expect(find.text('Scene State Settings'), findsOneWidget);
      expect(find.text('Enable Scene State'), findsOneWidget);
      expect(find.text('Allow Model Updates'), findsOneWidget);
      expect(find.text('Inject into Prompt'), findsOneWidget);
      expect(find.text('Show State Changes'), findsOneWidget);

      // Tap Save
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      expect(fakeCore.setSettingsCalled, isTrue);
    });
  });

  group('SceneStateDiffSheet', () {
    testWidgets('UUID changes stay compact on a narrow phone', (tester) async {
      tester.view.physicalSize = const Size(393, 852);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      const characterId = '7dfda8d7-396b-4213-8b07-2b9ad47180ef';
      const changes = [
        SceneStateChangeView(
          path: 'characters.$characterId.present',
          label: '$characterId.present',
          oldValue: 'false',
          newValue: 'true',
        ),
        SceneStateChangeView(
          path: 'characters.$characterId.affect.stress',
          label: '$characterId.stress',
          oldValue: '0',
          newValue: '1',
        ),
      ];
      await tester.pumpWidget(
        wrapWithTheme(
          MediaQuery(
            data: const MediaQueryData(
              size: Size(393, 852),
              textScaler: TextScaler.linear(1.3),
            ),
            child: SceneStateDiffSheet(
              core: FakeSceneStateCore(),
              conversationId: 'conv-1',
              messageId: 'msg-1',
              initialChanges: changes,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(tester.takeException(), isNull);
      expect(find.text('Alice · Present'), findsOneWidget);
      expect(find.text('Alice · Stress'), findsOneWidget);
      expect(find.text(changes.first.path), findsNothing);
      final firstValue = tester.getRect(find.text('true'));
      final secondValue = tester.getRect(find.text('1'));
      expect(secondValue.bottom - firstValue.top, lessThan(200));
      expect(
        find.text('View Current Scene State').hitTestable(),
        findsOneWidget,
      );
    });

    testWidgets('renders changes list', (tester) async {
      final fakeCore = FakeSceneStateCore(
        changes: const [
          SceneStateChangeView(
            path: 'scene.location',
            label: 'Scene location',
            oldValue: 'Courtyard',
            newValue: 'Library',
          ),
          SceneStateChangeView(
            path: 'characters.0.affect.valence',
            label: 'Affect: valence',
            oldValue: '10',
            newValue: '45',
          ),
        ],
      );

      await tester.pumpWidget(
        wrapWithTheme(
          SceneStateDiffSheet(
            core: fakeCore,
            conversationId: 'conv-1',
            messageId: 'msg-1',
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Scene Changes'), findsOneWidget);
      expect(find.text('2 turn updates'), findsOneWidget);
      expect(find.text('Location'), findsOneWidget);
      expect(find.text('Courtyard'), findsOneWidget);
      expect(find.text('Library'), findsOneWidget);
      expect(find.text('Alice · Valence'), findsOneWidget);
      expect(find.text('45'), findsOneWidget);
      expect(find.text('View Current Scene State'), findsOneWidget);
    });

    testWidgets('renders empty state when no changes', (tester) async {
      final fakeCore = FakeSceneStateCore(changes: const []);

      await tester.pumpWidget(
        wrapWithTheme(
          SceneStateDiffSheet(
            core: fakeCore,
            conversationId: 'conv-1',
            messageId: 'msg-1',
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.text('No scene changes recorded for this turn.'),
        findsOneWidget,
      );
    });
  });

  group('SceneStatePage', () {
    testWidgets(
      'renders scene, affect values, and handles locks and edit mode',
      (tester) async {
        tester.view.physicalSize = const Size(800, 1600);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final initialSnapshot = SceneStateSnapshotView(
          id: 'snap-1',
          conversationId: 'conv-1',
          revision: 1,
          state: const SceneStateView(
            scene: EnvironmentStateView(
              location: 'Old Archives',
              time: 'Midnight',
              weather: 'Foggy',
              situation: 'Examining ancient parchment',
            ),
            characters: [
              CharacterRuntimeStateView(
                characterId: 'char-1',
                present: true,
                location: 'Near desk',
                outfit: 'Velvet cloak',
                pose: 'Standing',
                action: 'Reading',
                expression: 'Intrigued',
                physicalState: 'Alert',
                mentalContext: 'Curious about clues',
                heldItems: ['Lantern', 'Magnifier'],
                affect: AffectStateView(
                  valence: 30,
                  arousal: 60,
                  stress: 25,
                  control: 70,
                  openness: 80,
                ),
              ),
              CharacterRuntimeStateView(
                characterId: 'char-2',
                present: true,
                action: 'Waiting outside',
                heldItems: [],
                affect: AffectStateView(
                  valence: 0,
                  arousal: 50,
                  stress: 20,
                  control: 50,
                  openness: 50,
                ),
              ),
            ],
            variables: [
              CustomVariableView(
                key: 'clues_found',
                typeName: 'integer',
                integerValue: 3,
              ),
            ],
            lockedFields: ['scene.location'],
          ),
          createdAtMs: 1700000000000,
        );

        final fakeCore = FakeSceneStateCore(snapshot: initialSnapshot);

        await tester.pumpWidget(
          wrapWithTheme(
            SceneStatePage(
              core: fakeCore,
              conversationId: 'conv-1',
              characterId: 'char-1',
            ),
          ),
        );
        await tester.pumpAndSettle();

        // Verify Header and Environment
        expect(find.text('Revision #1'), findsOneWidget);
        expect(find.text('Environment'), findsOneWidget);
        expect(find.text('Old Archives'), findsOneWidget);
        expect(find.text('Midnight'), findsOneWidget);
        expect(find.text('Foggy'), findsOneWidget);

        // Verify Character and Affect
        expect(find.text('Alice'), findsOneWidget);
        expect(find.text('Affect State (Emotion)'), findsOneWidget);
        expect(find.text('Valence'), findsOneWidget);
        expect(find.text('30'), findsOneWidget);
        expect(find.text('Near desk'), findsOneWidget);
        expect(find.text('Lantern'), findsOneWidget);
        expect(find.text('Magnifier'), findsOneWidget);

        // Verify Custom Variables
        expect(find.text('clues_found'), findsOneWidget);

        // Enter edit mode
        await tester.tap(find.byTooltip('Edit Scene'));
        await tester.pumpAndSettle();

        expect(find.text('Editing'), findsOneWidget);
        expect(find.byTooltip('Save Changes'), findsOneWidget);

        final stressLock = find
            .byKey(
              const ValueKey(
                'scene_state_lock_characters.char-1.affect.stress',
              ),
            )
            .first;
        await tester.scrollUntilVisible(
          stressLock,
          300,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.tap(stressLock);
        await tester.pumpAndSettle();
        expect(fakeCore.setLockCalled, isTrue);
        expect(fakeCore.lastLockedPath, 'characters.char-1.affect.stress');
        expect(fakeCore.lastLockValue, isTrue);
        expect(fakeCore.lastLockExpectedSnapshotId, 'snap-1');
        expect(fakeCore.lastLockExpectedRevision, 1);

        // Tap Save Changes
        await tester.tap(find.byTooltip('Save Changes'));
        await tester.pumpAndSettle();

        expect(fakeCore.updateManuallyCalled, isTrue);
        expect(fakeCore.lastManualInput?.scene.location, 'Old Archives');
        expect(fakeCore.lastManualInput?.characters.map((c) => c.characterId), [
          'char-1',
          'char-2',
        ]);
        expect(fakeCore.lastManualInput?.characters[0].location, 'Near desk');
        expect(fakeCore.lastExpectedSnapshotId, 'snap-1');
        expect(fakeCore.lastExpectedRevision, 2);
        final variable = fakeCore.lastManualInput!.variables.single;
        expect(variable.typeName, 'integer');
        expect(variable.integerValue, 3);
        expect(variable.numberValue, isNull);
      },
    );

    testWidgets('does not invent a bound character for an empty scene', (
      tester,
    ) async {
      tester.view.physicalSize = const Size(800, 1200);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() {
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      });
      final fakeCore = FakeSceneStateCore();

      await tester.pumpWidget(
        wrapWithTheme(
          SceneStatePage(
            core: fakeCore,
            conversationId: 'conv-empty',
            characterId: 'char-1',
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Affect State (Emotion)'), findsOneWidget);
      await tester.tap(find.byTooltip('Edit Scene'));
      await tester.pump();
      await tester.tap(find.byTooltip('Save Changes'));
      await tester.pumpAndSettle();

      expect(fakeCore.lastManualInput?.characters, isEmpty);
      expect(fakeCore.lastExpectedSnapshotId, isNull);
      expect(fakeCore.lastExpectedRevision, isNull);
    });
  });

  testWidgets('scene change badge refreshes when its epoch changes', (
    tester,
  ) async {
    const message = MessageView(
      id: 'assistant-1',
      conversationId: 'conv-1',
      role: MessageRoleView.assistant,
      status: MessageStatusView.complete,
      parts: [MessagePartView(kind: MessagePartKindView.text, text: 'Hello')],
      createdAtMs: 0,
    );
    final fakeCore = FakeSceneStateCore(
      changes: const [
        SceneStateChangeView(
          path: 'scene.location',
          label: 'Scene location',
          oldValue: 'Courtyard',
          newValue: 'Library',
        ),
      ],
    );
    Widget build({required bool show, int epoch = 0}) => wrapWithTheme(
      MessageBubbleForTesting(
        message: message,
        core: fakeCore,
        showSceneStateChanges: show,
        sceneStateRefreshEpoch: epoch,
      ),
    );

    await tester.pumpWidget(build(show: true));
    await tester.pumpAndSettle();
    expect(find.text('1 scene change'), findsOneWidget);

    fakeCore.changes = [];
    await tester.pumpWidget(build(show: true, epoch: 1));
    await tester.pumpAndSettle();
    expect(find.text('1 scene change'), findsNothing);
  });

  testWidgets('scene change badge is not built while changes are hidden', (
    tester,
  ) async {
    const message = MessageView(
      id: 'assistant-1',
      conversationId: 'conv-1',
      role: MessageRoleView.assistant,
      status: MessageStatusView.complete,
      parts: [MessagePartView(kind: MessagePartKindView.text, text: 'Hello')],
      createdAtMs: 0,
    );
    final fakeCore = FakeSceneStateCore(
      changes: const [
        SceneStateChangeView(
          path: 'scene.location',
          label: 'Scene location',
          oldValue: 'Courtyard',
          newValue: 'Library',
        ),
      ],
    );

    await tester.pumpWidget(
      wrapWithTheme(MessageBubbleForTesting(message: message, core: fakeCore)),
    );
    await tester.pumpAndSettle();

    expect(find.text('1 scene change'), findsNothing);
  });
}
