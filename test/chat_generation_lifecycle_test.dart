import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_composer.dart';
import 'package:kevera_next/chat/chat_generation_monitor.dart';
import 'package:kevera_next/chat/chat_page.dart';
import 'package:kevera_next/chat/chat_timeline.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/generation.dart';
import 'package:kevera_next/src/rust/api/model_tasks.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/api/providers.dart';
import 'package:kevera_next/src/rust/error.dart';

import 'conversation_mutation_ui_test.dart' show FakeKeveraCore;
import 'toast_test_support.dart';

const conversation = ConversationView(
  id: 'c',
  title: 'Chat',
  isPinned: false,
  isArchived: false,
  createdAtMs: 0,
  updatedAtMs: 0,
  lastActivityAtMs: 0,
  promptPresetId: 'p',
);

class LifecycleCore extends FakeKeveraCore {
  LifecycleCore() : super(conversations: [conversation]);
  var command = Completer<String>();
  final cancelled = <String>[];
  int sends = 0;
  final sentTexts = <String>[];
  String prefix = '';
  String assistantId = 'm';
  final previousMessages = <MessageView>[];
  List<MessagePartView> prefixParts = [];
  final closed = <String>[];
  String? status;
  String text = '';
  String reasoning = '';
  CoreError? error;
  String operation = 'send';
  String snapshotGenerationId = 'g';
  int generations = 0;
  String? committedStatus;
  bool terminalPersisted = false;
  bool completionClaimed = false;
  int draftClaims = 0;
  final configuredTasks = <ModelTask>[];
  bool enableFollowUps = false;
  final followUpGate = Completer<void>();
  final executedTasks = <ModelTask>[];
  final cancelledTasks = <String>[];

  GenerationSnapshot get snapshot => GenerationSnapshot(
    terminalPersisted: terminalPersisted,
    revision: BigInt.from(revision),
    generationId: snapshotGenerationId,
    conversationId: 'c',
    assistantMessageId: operation == 'impersonate' ? '' : assistantId,
    operation: operation,
    phase: 'generating',
    status: status!,
    text: terminalPersisted && operation != 'impersonate' ? '' : text,
    reasoning: terminalPersisted && operation != 'impersonate' ? '' : reasoning,
    error: error,
  );

  @override
  Stream<GenerationWatchUpdate> watchGenerations({
    required String subscriptionId,
  }) => Stream.multi((controller) {
    final sub = updates.stream.listen(
      controller.add,
      onError: controller.addError,
    );
    controller.add(
      GenerationWatchUpdate.snapshot(
        revision: BigInt.from(revision),
        generations: status == null ? [] : [snapshot],
      ),
    );
    controller.onCancel = sub.cancel;
  });

  @override
  Future<void> unwatchGenerations({required String subscriptionId}) async {
    closed.add(subscriptionId);
  }

  @override
  Future<String> sendMessage({
    required String conversationId,
    required String text,
    required List<String> imagePaths,
  }) {
    sends++;
    sentTexts.add(text);
    return command.future;
  }

  @override
  Future<String> continueGeneration({
    required String conversationId,
    required String assistantMessageId,
  }) => command.future;

  @override
  Future<List<MessageView>> loadMessages({
    required String conversationId,
  }) async => durableMessages;

  List<MessageView> get durableMessages => [
    ...previousMessages,
    if (status != null && operation != 'impersonate')
      MessageView(
        id: assistantId,
        generationId: operation == 'continue'
            ? 'original'
            : snapshotGenerationId,
        terminalGenerationId: committedStatus == null
            ? null
            : snapshotGenerationId,
        conversationId: 'c',
        role: MessageRoleView.assistant,
        status: operation == 'continue'
            ? MessageStatusView.complete
            : switch (committedStatus) {
                'completed' => MessageStatusView.complete,
                'cancelled' => MessageStatusView.cancelled,
                'failed' => MessageStatusView.failed,
                _ => MessageStatusView.generating,
              },
        parts: [
          ...prefixParts,
          if (prefix.isNotEmpty)
            MessagePartView(kind: MessagePartKindView.text, text: prefix),
          if (committedStatus != null &&
              (operation != 'continue' || committedStatus == 'completed')) ...[
            if (text.isNotEmpty)
              MessagePartView(kind: MessagePartKindView.text, text: text),
            if (committedStatus == 'failed')
              const MessagePartView(
                kind: MessagePartKindView.error,
                text: 'provider_error',
              ),
            if (reasoning.isNotEmpty)
              MessagePartView(
                kind: MessagePartKindView.nativeReasoning,
                text: reasoning,
              ),
          ],
        ],
        createdAtMs: 0,
      ),
  ];

  void begin({String kind = 'send'}) {
    final previous = durableMessages.lastOrNull;
    if (previous != null && committedStatus != null) {
      if (kind == 'continue') {
        prefixParts = previous.parts;
        prefix = '';
      } else if (kind == 'send') {
        previousMessages.add(previous);
        prefixParts = [];
        prefix = '';
      }
    }
    operation = kind;
    snapshotGenerationId = ++generations == 1 ? 'g' : 'g$generations';
    if (kind != 'continue') {
      assistantId = generations == 1 ? 'm' : 'm$generations';
    }
    status = 'preparing';
    committedStatus = null;
    terminalPersisted = false;
    completionClaimed = false;
    text = '';
    reasoning = '';
    error = null;
    revision++;
    updates.add(
      GenerationWatchUpdate.snapshot(
        revision: BigInt.from(revision),
        generations: [snapshot],
      ),
    );
    status = 'running';
    updates.add(
      GenerationWatchUpdate.event(
        revision: BigInt.from(++revision),
        conversationId: 'c',
        event: GenerationEvent.started(
          generationId: snapshotGenerationId,
          assistantMessageId: operation == 'impersonate' ? '' : assistantId,
        ),
      ),
    );
  }

  void delta(String delta) {
    text += delta;
    updates.add(
      GenerationWatchUpdate.event(
        revision: BigInt.from(++revision),
        conversationId: 'c',
        event: GenerationEvent.textDelta(
          generationId: snapshotGenerationId,
          assistantMessageId: operation == 'impersonate' ? '' : assistantId,
          delta: delta,
        ),
      ),
    );
  }

  void reasoningDelta(String delta) {
    reasoning += delta;
    updates.add(
      GenerationWatchUpdate.event(
        revision: BigInt.from(++revision),
        conversationId: 'c',
        event: GenerationEvent.reasoningDelta(
          generationId: snapshotGenerationId,
          assistantMessageId: assistantId,
          delta: delta,
        ),
      ),
    );
  }

  void commit({String outcome = 'completed'}) {
    committedStatus = outcome;
  }

  void complete() {
    commit();
    deliverTerminal();
  }

  void deliverTerminal() {
    status = committedStatus!;
    terminalPersisted = true;
    if (status == 'failed') {
      error = const CoreError(
        kind: CoreErrorKind.provider,
        code: 'provider_error',
        debugContext: 'injected provider failure',
      );
    }
    updates.add(
      GenerationWatchUpdate.event(
        revision: BigInt.from(++revision),
        conversationId: 'c',
        event: switch (status) {
          'completed' => GenerationEvent.completed(
            generationId: snapshotGenerationId,
            assistantMessageId: operation == 'impersonate' ? '' : assistantId,
          ),
          'cancelled' => GenerationEvent.cancelled(
            generationId: snapshotGenerationId,
            assistantMessageId: operation == 'impersonate' ? '' : assistantId,
          ),
          _ => GenerationEvent.failed(
            generationId: snapshotGenerationId,
            assistantMessageId: operation == 'impersonate' ? '' : assistantId,
            error: error!,
            terminalPersisted: true,
          ),
        },
      ),
    );
  }

  @override
  Future<bool> cancelGeneration({required String generationId}) async {
    cancelled.add(generationId);
    status = 'cancelled';
    commit(outcome: 'cancelled');
    terminalPersisted = true;
    updates.add(
      GenerationWatchUpdate.event(
        revision: BigInt.from(++revision),
        conversationId: 'c',
        event: GenerationEvent.cancelled(
          generationId: generationId,
          assistantMessageId: assistantId,
        ),
      ),
    );
    return true;
  }

  @override
  Future<List<GenerationSnapshot>> takeCompletedGenerations() async {
    if (status != 'completed' ||
        operation == 'impersonate' ||
        completionClaimed) {
      return [];
    }
    completionClaimed = true;
    return [snapshot];
  }

  @override
  Future<ModelTaskSettings> getModelTaskSettings({
    required ModelTask task,
  }) async {
    configuredTasks.add(task);
    return ModelTaskSettings(
      task: task,
      prompt: '',
      modelId: enableFollowUps ? 'model' : null,
    );
  }

  @override
  Future<List<ProviderProfileView>> listProviderProfiles() async => const [
    ProviderProfileView(
      id: 'model',
      displayName: 'Model',
      kind: ProviderKindView.openAiCompatible,
      baseUrl: 'https://example.com',
      model: 'model',
      allowInsecureHttp: false,
      isActive: false,
      position: 0,
      createdAtMs: 0,
      updatedAtMs: 0,
      useResponsesApi: false,
    ),
  ];

  @override
  Future<void> runModelTask({
    required ModelTaskRequest request,
    required String apiKey,
    required List<RequestHeader> headers,
  }) async {
    executedTasks.add(request.task);
    if (request.task == ModelTask.sceneState) await followUpGate.future;
  }

  @override
  Future<void> cancelModelTask({required String requestId}) async {
    cancelledTasks.add(requestId);
  }

  @override
  Future<ChatSuggestions> loadChatSuggestions({
    required String conversationId,
  }) async => const ChatSuggestions(
    anchorMessageId: 'm',
    suggestions: ['next'],
    status: 'ready',
  );

  @override
  String? takeImpersonateDraft({
    required String conversationId,
    required String generationId,
  }) {
    if (generationId != snapshotGenerationId ||
        !['completed', 'cancelled', 'failed'].contains(status) ||
        text.isEmpty) {
      return null;
    }
    draftClaims++;
    final result = text;
    text = '';
    reasoning = '';
    return result;
  }
}

class _DelayedCredentials extends ProviderCredentialStore {
  final ready = Completer<void>();
  int refreshes = 0;

  @override
  Future<void> refreshContextSummaryCredentials(KeveraCore core) {
    refreshes++;
    return ready.future;
  }
}

class _SubmissionCore extends _HistoryCore {
  final starts = <String>[];

  Future<String> start(String operation) {
    starts.add(operation);
    return command.future;
  }

  @override
  Future<String> sendMessage({
    required String conversationId,
    required String text,
    required List<String> imagePaths,
  }) => start('send');

  @override
  Future<String> editUserMessageAndRegenerate({
    required String conversationId,
    required String userMessageId,
    required String text,
    required List<String> retainedAssetIds,
    required List<String> newImagePaths,
  }) => start('edit');

  @override
  Future<String> regenerateAssistant({
    required String conversationId,
    required String assistantMessageId,
  }) => start('regenerate');

  @override
  Future<String> retryGeneration({
    required String conversationId,
    required String assistantMessageId,
  }) => start('retry');

  @override
  Future<String> continueGeneration({
    required String conversationId,
    required String assistantMessageId,
  }) => start('continue');

  @override
  Future<String> impersonateNextUserMessage({required String conversationId}) =>
      start('impersonate');
}

class _StopFailureCore extends LifecycleCore {
  @override
  Future<bool> cancelGeneration({required String generationId}) async {
    throw StateError('injected stop failure');
  }
}

class _DelayedWatchCore extends LifecycleCore {
  final registrations = <Completer<String>>[];
  @override
  Future<String> createGenerationSubscription() {
    final registration = Completer<String>();
    registrations.add(registration);
    return registration.future;
  }
}

class _PersistenceFailureCore extends LifecycleCore {
  @override
  Future<List<MessageView>> loadMessages({
    required String conversationId,
  }) async => operation != 'continue'
      ? super.loadMessages(conversationId: conversationId)
      : [
          const MessageView(
            id: 'm',
            conversationId: 'c',
            role: MessageRoleView.assistant,
            status: MessageStatusView.complete,
            parts: [
              MessagePartView(
                kind: MessagePartKindView.text,
                text: 'saved reply',
              ),
            ],
            createdAtMs: 0,
          ),
        ];

  void failPersistence() {
    status = 'failed';
    error = const CoreError(
      kind: CoreErrorKind.storage,
      code: 'storage_error',
      debugContext: 'injected terminal write failure',
    );
    updates.add(
      GenerationWatchUpdate.event(
        revision: BigInt.from(++revision),
        conversationId: 'c',
        event: GenerationEvent.failed(
          generationId: snapshotGenerationId,
          assistantMessageId: 'm',
          error: error!,
          terminalPersisted: false,
        ),
      ),
    );
  }
}

class _HistoryCore extends LifecycleCore {
  @override
  Future<List<MessageView>> loadMessages({
    required String conversationId,
  }) async => [
    const MessageView(
      id: 'history',
      conversationId: 'c',
      role: MessageRoleView.assistant,
      status: MessageStatusView.complete,
      parts: [
        MessagePartView(
          kind: MessagePartKindView.text,
          text: 'History **unchanged**.',
        ),
      ],
      createdAtMs: 0,
    ),
    ...await super.loadMessages(conversationId: conversationId),
  ];
}

class _LongHistoryCore extends LifecycleCore {
  @override
  Future<List<MessageView>> loadMessages({
    required String conversationId,
  }) async => List.generate(
    40,
    (index) => MessageView(
      id: 'history-$index',
      conversationId: 'c',
      role: MessageRoleView.assistant,
      status: MessageStatusView.complete,
      parts: [
        MessagePartView(
          kind: MessagePartKindView.text,
          text: 'Historical message $index with enough content to scroll.',
        ),
      ],
      createdAtMs: index,
    ),
  );
}

class _DelayedSearchCore extends _LongHistoryCore {
  final registration = Completer<String>();
  @override
  Future<String> createGenerationSubscription() => registration.future;
}

class _DelayedReloadCore extends LifecycleCore {
  final terminalReload = Completer<List<MessageView>>();
  List<MessageView>? heldMessages;
  bool holdNextReload = false;

  @override
  Future<List<MessageView>> loadMessages({
    required String conversationId,
  }) async {
    final messages = await super.loadMessages(conversationId: conversationId);
    if (holdNextReload) {
      holdNextReload = false;
      heldMessages = messages;
      return terminalReload.future;
    }
    return messages;
  }
}

class _BatchFailureCore extends LifecycleCore {
  int titleReads = 0;

  @override
  Future<List<ConversationView>> listConversations() async {
    if (++titleReads == 2) throw StateError('Transient title refresh failure');
    return super.listConversations();
  }

  @override
  Future<List<GenerationSnapshot>> takeCompletedGenerations() async {
    final first = await super.takeCompletedGenerations();
    if (first.isEmpty) return first;
    return [
      ...first,
      GenerationSnapshot(
        terminalPersisted: true,
        revision: BigInt.from(2),
        generationId: 'g2',
        conversationId: 'c2',
        assistantMessageId: 'm2',
        operation: 'send',
        phase: 'generating',
        status: 'completed',
        text: '',
        reasoning: '',
      ),
    ];
  }
}

void main() {
  setUpToastMock();
  final calls = <MethodCall>[];
  setUp(() {
    FlutterSecureStorage.setMockInitialValues({});
    GenerationPlatformBridge.instance.resetForTesting();
    calls.clear();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(
          const MethodChannel('kevera/platform/generation_presentation'),
          (call) async {
            calls.add(call);
            return true;
          },
        );
  });

  Future<void> showChat(WidgetTester tester, LifecycleCore core) =>
      tester.pumpWidget(
        MaterialApp(
          home: ChatPage(
            core: core,
            credentialStore: ProviderCredentialStore(),
          ),
        ),
      );

  testWidgets(
    'failed generation error is announced once across watch and route restarts',
    (tester) async {
      final core = LifecycleCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      core.begin();
      await tester.pump();
      await tester.pump();
      core.commit(outcome: 'failed');
      core.deliverTerminal();
      await tester.pumpAndSettle();
      final firstCount = toastCalls
          .where((call) => call.method == 'show')
          .length;
      expect(firstCount, 1);

      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await tester.idle();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      expect(
        toastCalls.where((call) => call.method == 'show').length,
        firstCount,
      );
      expect(
        tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.error,
        isNotNull,
      );

      await tester.pumpWidget(const SizedBox.shrink());
      await tester.pumpAndSettle();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      expect(
        toastCalls.where((call) => call.method == 'show').length,
        firstCount,
      );
      expect(
        tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.error,
        isNotNull,
      );
    },
  );

  testWidgets('search anchor survives layout before watch registration', (
    tester,
  ) async {
    final core = _DelayedSearchCore();
    await tester.pumpWidget(
      MaterialApp(
        home: ChatPage(
          core: core,
          credentialStore: ProviderCredentialStore(),
          initialMessageId: 'history-20',
        ),
      ),
    );
    await tester.pump();
    await tester.pump();
    tester.view.physicalSize = const Size(750, 700);
    addTearDown(tester.view.resetPhysicalSize);
    await tester.pump();
    await tester.pump();
    expect(
      tester.widget<ChatTimeline>(find.byType(ChatTimeline)).anchorMessageId,
      'history-20',
    );
    core.registration.complete('search');
    await tester.pumpAndSettle();
    expect(
      tester.widget<ChatTimeline>(find.byType(ChatTimeline)).anchorMessageId,
      'history-20',
    );
    await tester.pump(const Duration(seconds: 2));
  });

  for (final operation in ['send', 'continue']) {
    testWidgets('$operation database ahead of terminal never doubles content', (
      tester,
    ) async {
      final core = LifecycleCore()
        ..prefix = operation == 'continue' ? 'same' : '';
      core.begin(kind: operation);
      core.delta('same');
      await showChat(tester, core);
      await tester.pumpAndSettle();
      ChatTimeline timeline() =>
          tester.widget<ChatTimeline>(find.byType(ChatTimeline));
      expect(timeline().live.text, 'same');
      core.commit();
      // An active resynchronization can race with the DB commit before finish publishes.
      core.updates.add(
        GenerationWatchUpdate.snapshot(
          revision: BigInt.from(++core.revision),
          generations: [core.snapshot],
        ),
      );
      await tester.pump();
      await tester.pump();
      expect(timeline().live.text, isEmpty);
      expect(timeline().generating, isTrue);
      expect(
        timeline().messages.single.parts.length,
        operation == 'continue' ? 2 : 1,
      );
      core.deliverTerminal();
      await tester.pumpAndSettle();
      expect(timeline().live.text, isEmpty);
      expect(timeline().generating, isFalse);
    });

    testWidgets(
      '$operation empty terminal snapshot retains visible content during failed read',
      (tester) async {
        final core = _DelayedReloadCore()
          ..prefix = operation == 'continue' ? 'prefix' : '';
        core.begin(kind: operation);
        core.delta('visible');
        await showChat(tester, core);
        await tester.pumpAndSettle();
        core.holdNextReload = true;
        // Detach only the UI, finish in Core, then observe its stripped snapshot.
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.inactive,
        );
        core.complete();
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.resumed,
        );
        await tester.pump();
        await tester.pump();
        ChatTimeline timeline() =>
            tester.widget<ChatTimeline>(find.byType(ChatTimeline));
        expect(timeline().live.text, 'visible');
        expect(timeline().generating, isFalse);
        core.terminalReload.completeError(StateError('read failed'));
        await tester.pump();
        expect(timeline().live.text, 'visible');
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.inactive,
        );
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.resumed,
        );
        await tester.pumpAndSettle();
        expect(timeline().live.text, isEmpty);
        expect(find.text('visible'), findsOneWidget);
      },
    );
  }

  testWidgets(
    'preparation survives page replacement and stop prevents Core start',
    (tester) async {
      final core = LifecycleCore();
      final credentials = _DelayedCredentials();
      final monitor = ChatGenerationMonitor(
        core: core,
        credentials: credentials,
      );
      addTearDown(monitor.dispose);
      Future<void> page() => tester.pumpWidget(
        MaterialApp(
          home: ChatGenerationScope(
            monitor: monitor,
            child: ChatPage(core: core, credentialStore: credentials),
          ),
        ),
      );
      await page();
      await tester.pumpAndSettle();
      ChatComposer composer() =>
          tester.widget<ChatComposer>(find.byType(ChatComposer));
      composer().composer.text = 'recover me';
      composer().onSendMessage();
      await tester.pump();
      expect(credentials.refreshes, 1);
      await tester.pumpWidget(const SizedBox());
      await page();
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isTrue);
      composer().onCancelGeneration();
      await tester.pump();
      expect(core.sends, 0);
      expect(composer().isGenerating, isFalse);
      expect(composer().composer.text, 'recover me');
      composer().composer.text = 'replacement';
      composer().onSendMessage();
      await tester.pump();
      expect(credentials.refreshes, 2);
      credentials.ready.complete();
      await tester.pump();
      expect(core.sentTexts, ['replacement']);
      expect(composer().isGenerating, isTrue);
      core.begin();
      core.command.complete('g');
      core.delta('replacement answer');
      core.complete();
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isFalse);
      expect(composer().composer.text, isEmpty);
      expect(find.text('replacement answer'), findsOneWidget);
    },
  );

  for (final operation in [
    'send',
    'edit',
    'regenerate',
    'retry',
    'continue',
    'impersonate',
  ]) {
    testWidgets(
      '$operation stays busy across empty and old snapshots until command settles',
      (tester) async {
        final core = _SubmissionCore();
        final credentials = _DelayedCredentials();
        final monitor = ChatGenerationMonitor(
          core: core,
          credentials: credentials,
        );
        addTearDown(monitor.dispose);
        Future<void> page() => tester.pumpWidget(
          MaterialApp(
            home: ChatGenerationScope(
              monitor: monitor,
              child: ChatPage(core: core, credentialStore: credentials),
            ),
          ),
        );
        await page();
        await tester.pumpAndSettle();
        ChatComposer composer() =>
            tester.widget<ChatComposer>(find.byType(ChatComposer));
        ChatTimeline timeline() =>
            tester.widget<ChatTimeline>(find.byType(ChatTimeline));
        final message = timeline().messages.first;
        switch (operation) {
          case 'send':
            composer().composer.text = 'pending draft';
            composer().onSendMessage();
          case 'edit':
            // Composer editing is the user-message path; replies use the
            // full-screen editor.
            timeline().onEdit(
              MessageView(
                id: message.id,
                conversationId: message.conversationId,
                role: MessageRoleView.user,
                status: MessageStatusView.complete,
                parts: message.parts,
                createdAtMs: message.createdAtMs,
              ),
            );
            await tester.pump();
            composer().composer.text = 'edited draft';
            composer().onSaveEditAndRegenerate();
          case 'regenerate':
            timeline().onRegenerate(message);
          case 'retry':
            timeline().onRetry(message);
          case 'continue':
            timeline().onContinue!(message);
          case 'impersonate':
            composer().onImpersonate!();
        }
        await tester.pumpAndSettle();
        expect(credentials.refreshes, 1);
        expect(core.starts, isEmpty);
        // Re-subscribe while credential refresh still blocks the Core command.
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.inactive,
        );
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.resumed,
        );
        await tester.pumpAndSettle();
        expect(composer().isGenerating, isTrue);
        await tester.pumpWidget(const SizedBox());
        await page();
        await tester.pumpAndSettle();
        expect(composer().isGenerating, isTrue);
        // A prior terminal snapshot must not replace the pending submission either.
        core.status = 'completed';
        core.committedStatus = 'completed';
        core.terminalPersisted = true;
        core.snapshotGenerationId = 'old';
        core.text = 'previous response';
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.inactive,
        );
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.resumed,
        );
        await tester.pumpAndSettle();
        expect(composer().isGenerating, isTrue);
        composer().onSendMessage();
        timeline().onRegenerate(message);
        timeline().onRetry(message);
        timeline().onContinue!(message);
        composer().onImpersonate!();
        await tester.pumpAndSettle();
        expect(credentials.refreshes, 1);
        credentials.ready.complete();
        await tester.pumpAndSettle();
        expect(core.starts, [operation]);
        expect(composer().isGenerating, isTrue);
        composer().onCancelGeneration();
        await tester.pumpAndSettle();
        expect(
          core.cancelled,
          isEmpty,
          reason: 'Stop must not target the old generation',
        );
        if (operation == 'send' || operation == 'edit') {
          core.command.completeError(StateError('injected start failure'));
          await tester.pumpAndSettle();
          expect(composer().isGenerating, isFalse);
          expect(
            composer().composer.text,
            operation == 'send' ? 'pending draft' : 'edited draft',
          );
          expect(composer().isEditing, operation == 'edit');
        } else {
          core.snapshotGenerationId = 'g';
          core.begin(kind: operation);
          core.command.complete('g');
          await tester.pumpAndSettle();
          expect(core.cancelled, ['g']);
          expect(composer().isGenerating, isFalse);
        }
      },
    );
  }

  for (final outcome in ['cancelled', 'failed']) {
    for (final operation in ['send', 'continue']) {
      testWidgets(
        '$operation $outcome hands off rollback or partial content by identity',
        (tester) async {
          final core = _DelayedReloadCore()
            ..prefix = operation == 'continue' ? 'prefix' : '';
          core.begin(kind: operation);
          core.delta('partial');
          await showChat(tester, core);
          await tester.pumpAndSettle();
          ChatTimeline timeline() =>
              tester.widget<ChatTimeline>(find.byType(ChatTimeline));
          expect(timeline().live.text, 'partial');
          core.holdNextReload = true;
          core.commit(outcome: outcome);
          core.deliverTerminal();
          await tester.pump();
          await tester.pump();
          expect(timeline().generating, isFalse);
          expect(timeline().live.text, 'partial');
          expect(core.heldMessages, isNotNull);
          core.terminalReload.complete(core.heldMessages!);
          await tester.pumpAndSettle();
          expect(timeline().liveAssistantId, isNull);
          expect(timeline().live.text, isEmpty);
          expect(
            find.text(operation == 'continue' ? 'prefix' : 'partial'),
            findsOneWidget,
          );
          expect(
            timeline().messages.single.status,
            operation == 'continue'
                ? MessageStatusView.complete
                : outcome == 'failed'
                ? MessageStatusView.failed
                : MessageStatusView.cancelled,
          );
          if (operation == 'continue') {
            expect(find.text('partial'), findsNothing);
          }
        },
      );
    }
  }

  testWidgets('old read cannot replace a new generation after a late receipt', (
    tester,
  ) async {
    final core = _DelayedReloadCore();
    await showChat(tester, core);
    await tester.pumpAndSettle();
    ChatComposer composer() =>
        tester.widget<ChatComposer>(find.byType(ChatComposer));
    ChatTimeline timeline() =>
        tester.widget<ChatTimeline>(find.byType(ChatTimeline));
    composer().composer.text = 'first';
    composer().onSendMessage();
    await tester.pump();
    core.begin();
    core.delta('first answer');
    await tester.pumpAndSettle();
    core.holdNextReload = true;
    core.complete();
    await tester.pump();
    await tester.pump();
    expect(timeline().live.text, 'first answer');
    core.command.complete('g');
    await tester.pumpAndSettle();
    expect(timeline().live.text, isEmpty);
    core.command = Completer<String>();
    composer().composer.text = 'second';
    composer().onSendMessage();
    await tester.pump();
    core.begin();
    expect(core.snapshotGenerationId, 'g2');
    core.command.complete('g2');
    core.delta('second answer');
    await tester.pumpAndSettle();
    expect(timeline().live.text, 'second answer');
    core.terminalReload.complete(core.heldMessages!);
    await tester.pump();
    expect(timeline().live.text, 'second answer');
    expect(timeline().generating, isTrue);
    expect(find.text('first answer'), findsOneWidget);
    expect(find.text('second answer'), findsOneWidget);
    core.complete();
    await tester.pumpAndSettle();
    expect(find.text('second answer'), findsOneWidget);
    expect(timeline().live.text, isEmpty);
  });

  for (final stop in [false, true]) {
    testWidgets(
      'checkpoint ${stop ? "stop" : "failure"} restores draft after page disposal',
      (tester) async {
        final core = LifecycleCore();
        final monitor = ChatGenerationMonitor(
          core: core,
          credentials: ProviderCredentialStore(),
        );
        addTearDown(monitor.dispose);
        final checkpoint = Completer<bool?>();
        final submission = monitor.submit(
          conversationId: 'c',
          checkpoint: checkpoint.future,
          start: () => core.sendMessage(
            conversationId: 'c',
            text: 'checkpoint draft',
            imagePaths: [],
          ),
          draft: const SubmissionDraft(
            draftText: 'checkpoint draft',
            draftImagePaths: [],
          ),
        );
        Future<void> page() => tester.pumpWidget(
          MaterialApp(
            home: ChatGenerationScope(
              monitor: monitor,
              child: ChatPage(
                core: core,
                credentialStore: ProviderCredentialStore(),
              ),
            ),
          ),
        );
        await page();
        await tester.pumpAndSettle();
        expect(
          tester.widget<ChatComposer>(find.byType(ChatComposer)).isGenerating,
          isTrue,
        );
        await tester.pumpWidget(const SizedBox());
        if (stop) await monitor.stopSubmission(submission);
        checkpoint.complete(stop);
        await tester.pump();
        await page();
        await tester.pumpAndSettle();
        final composer = tester.widget<ChatComposer>(find.byType(ChatComposer));
        expect(composer.isGenerating, isFalse);
        expect(composer.composer.text, 'checkpoint draft');
        expect(core.sends, 0);
        expect(core.cancelled, isEmpty);
      },
    );
  }

  testWidgets(
    'receipt before observation holds submission until atomic snapshot arrives',
    (tester) async {
      final core = _DelayedWatchCore();
      await showChat(tester, core);
      await tester.pump();
      core.registrations.single.complete('initial');
      await tester.pumpAndSettle();
      ChatComposer composer() =>
          tester.widget<ChatComposer>(find.byType(ChatComposer));
      composer().composer.text = 'first';
      composer().onSendMessage();
      await tester.pump();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      core.begin();
      core.command.complete('g');
      await tester.pump();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pump();
      expect(composer().isGenerating, isTrue);
      composer().onSendMessage();
      expect(core.sends, 1);
      composer().onCancelGeneration();
      await tester.pump();
      expect(core.cancelled, ['g']);
      core.registrations.last.complete('resumed');
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isFalse);
    },
  );

  testWidgets('terminal observation cannot release an unacknowledged command', (
    tester,
  ) async {
    final core = LifecycleCore();
    await showChat(tester, core);
    await tester.pumpAndSettle();
    ChatComposer composer() =>
        tester.widget<ChatComposer>(find.byType(ChatComposer));
    composer().composer.text = 'first';
    composer().onSendMessage();
    await tester.pumpAndSettle();
    core.begin();
    core.delta('finished response');
    core.reasoningDelta('finished reasoning');
    core.complete();
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    await tester.pump();
    expect(composer().isGenerating, isTrue);
    void expectDurableOnly() {
      final timeline = tester.widget<ChatTimeline>(find.byType(ChatTimeline));
      expect(find.text('finished response'), findsOneWidget);
      expect(timeline.live.text, isEmpty);
      expect(timeline.live.reasoning, isEmpty);
      expect(timeline.liveAssistantId, isNull);
      expect(timeline.messages.single.parts.last.text, 'finished reasoning');
    }

    expectDurableOnly();
    composer().composer.text = 'blocked';
    composer().onSendMessage();
    composer().onCancelGeneration();
    await tester.pumpAndSettle();
    expect(core.sends, 1);
    expect(core.cancelled, isEmpty);
    core.command.complete('g');
    await tester.pumpAndSettle();
    expect(composer().isGenerating, isFalse);
    expectDurableOnly();
    expect(core.cancelled, isEmpty);
    expect(
      tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.text,
      isEmpty,
    );
    core.command = Completer<String>();
    composer().composer.text = 'second';
    composer().onSendMessage();
    await tester.pumpAndSettle();
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pumpAndSettle();
    expect(composer().isGenerating, isTrue);
    expect(core.sends, 2);
    core.command.completeError(StateError('second failed'));
    await tester.pumpAndSettle();
    expect(composer().composer.text, 'second');
    expect(composer().isGenerating, isFalse);
  });

  testWidgets(
    'continuation hands off persisted content before acknowledgement',
    (tester) async {
      final core = LifecycleCore()
        ..prefix = 'saved prefix '
        ..snapshotGenerationId = 'original'
        ..operation = 'continue'
        ..committedStatus = 'completed'
        ..terminalPersisted = true
        ..status = 'completed';
      await showChat(tester, core);
      await tester.pumpAndSettle();
      ChatComposer composer() =>
          tester.widget<ChatComposer>(find.byType(ChatComposer));
      ChatTimeline timeline() =>
          tester.widget<ChatTimeline>(find.byType(ChatTimeline));
      timeline().onContinue!(timeline().messages.single);
      await tester.pumpAndSettle();
      core.begin(kind: 'continue');
      core.delta('new suffix');
      await tester.pumpAndSettle();
      expect(timeline().messages.single.parts.single.text, 'saved prefix ');
      expect(timeline().live.text, 'new suffix');
      expect(find.text('saved prefix'), findsOneWidget);
      expect(find.text('new suffix'), findsOneWidget);
      core.complete();
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isTrue);
      expect(find.text('saved prefix'), findsOneWidget);
      expect(find.text('new suffix'), findsOneWidget);
      expect(timeline().messages.single.parts, hasLength(2));
      expect(timeline().liveAssistantId, isNull);
      core.command.complete('g');
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isFalse);
      expect(find.text('saved prefix'), findsOneWidget);
      expect(find.text('new suffix'), findsOneWidget);
    },
  );

  testWidgets('stop terminal hands off content without reviving on receipt', (
    tester,
  ) async {
    final core = LifecycleCore();
    await showChat(tester, core);
    await tester.pumpAndSettle();
    ChatComposer composer() =>
        tester.widget<ChatComposer>(find.byType(ChatComposer));
    composer().composer.text = 'pending';
    composer().onSendMessage();
    await tester.pumpAndSettle();
    core.begin();
    core.delta('partial response');
    await tester.pumpAndSettle();
    composer().onCancelGeneration();
    await tester.pumpAndSettle();
    expect(core.cancelled, ['g']);
    expect(composer().isGenerating, isTrue);
    expect(find.text('partial response'), findsOneWidget);
    expect(
      tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.text,
      isEmpty,
    );
    core.command.complete('g');
    await tester.pumpAndSettle();
    expect(core.cancelled, ['g']);
    expect(composer().isGenerating, isFalse);
    expect(find.text('partial response'), findsOneWidget);
  });

  testWidgets(
    'local rejection preserves an independently observed active generation',
    (tester) async {
      final core = LifecycleCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      ChatComposer composer() =>
          tester.widget<ChatComposer>(find.byType(ChatComposer));
      composer().composer.text = 'pending draft';
      composer().onSendMessage();
      await tester.pumpAndSettle();
      core.begin();
      core.delta('background response');
      await tester.pumpAndSettle();
      core.command.completeError(StateError('conversation already busy'));
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isTrue);
      expect(composer().composer.text, 'pending draft');
      core.complete();
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isFalse);
    },
  );

  testWidgets(
    'command acknowledgement recovers a terminal snapshot received before its identity',
    (tester) async {
      final core = LifecycleCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      ChatComposer composer() =>
          tester.widget<ChatComposer>(find.byType(ChatComposer));
      composer().composer.text = 'pending';
      composer().onSendMessage();
      await tester.pumpAndSettle();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      core.begin();
      core.delta('completed off page');
      core.complete();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isTrue);
      core.command.complete('g');
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isFalse);
      expect(find.text('completed off page'), findsOneWidget);
      expect(core.cancelled, isEmpty);
    },
  );

  testWidgets(
    'deferred stop failure does not restore an accepted send as a draft',
    (tester) async {
      final core = _StopFailureCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      ChatComposer composer() =>
          tester.widget<ChatComposer>(find.byType(ChatComposer));
      composer().composer.text = 'accepted message';
      composer().onSendMessage();
      await tester.pumpAndSettle();
      composer().onCancelGeneration();
      core.begin();
      core.delta('accepted response');
      core.command.complete('g');
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isTrue);
      expect(composer().composer.text, isEmpty);
      core.complete();
      await tester.pumpAndSettle();
      expect(composer().isGenerating, isFalse);
    },
  );

  for (final anchored in [false, true]) {
    testWidgets(
      'empty snapshot preserves ${anchored ? "search anchor" : "reading position"}',
      (tester) async {
        final core = _LongHistoryCore();
        await tester.pumpWidget(
          MaterialApp(
            home: ChatPage(
              core: core,
              credentialStore: ProviderCredentialStore(),
              initialConversationId: 'c',
              initialMessageId: anchored ? 'history-20' : null,
            ),
          ),
        );
        await tester.pumpAndSettle();
        ChatTimeline timeline() =>
            tester.widget<ChatTimeline>(find.byType(ChatTimeline));
        if (!anchored) {
          timeline().scrollController.jumpTo(600);
          await tester.pumpAndSettle();
        }
        final position = timeline().scrollController.offset;
        expect(
          anchored ? timeline().anchorMessageId : null,
          anchored ? 'history-20' : null,
        );
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.inactive,
        );
        tester.binding.handleAppLifecycleStateChanged(
          AppLifecycleState.resumed,
        );
        await tester.pumpAndSettle();
        expect(timeline().scrollController.offset, closeTo(position, 0.5));
        expect(timeline().anchorMessageId, anchored ? 'history-20' : null);
        expect(core.cancelled, isEmpty);
        await tester.pump(const Duration(seconds: 2));
      },
    );
  }

  testWidgets(
    'late subscription registration is closed without replacing the resumed watch',
    (tester) async {
      final core = _DelayedWatchCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.idle();
      expect(core.registrations.length, 2);
      core.registrations[1].complete('fresh');
      await tester.pumpAndSettle();
      core.registrations[0].complete('stale');
      await tester.pumpAndSettle();
      expect(core.closed, ['stale']);
      core.begin();
      core.delta('fresh content');
      await tester.pumpAndSettle();
      expect(find.text('fresh content'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      await tester.idle();
      expect(core.closed, ['stale', 'fresh']);
      expect(core.cancelled, isEmpty);
    },
  );

  testWidgets(
    'background detaches raw events and resumes durable terminal content',
    (tester) async {
      final core = LifecycleCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      core.begin();
      core.delta('before');
      await tester.pumpAndSettle();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.paused);
      await tester.idle();
      expect(core.updates.hasListener, isFalse);
      for (var i = 0; i < 1000; i++) {
        core.delta('x');
      }
      core.complete();
      await tester.idle();
      expect(core.cancelled, isEmpty);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      expect(find.text(core.text), findsOneWidget);
      expect(core.subscriptions, 2);
      expect(core.closed, ['watch-0']);
    },
  );

  testWidgets(
    'stopped frames detach at the queue bound and recover a full live snapshot',
    (tester) async {
      final core = LifecycleCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      core.begin();
      core.delta('begin');
      await tester.pumpAndSettle();
      for (var i = 0; i < 2000; i++) {
        core.delta('x');
      }
      await tester.idle();
      expect(core.updates.hasListener, isFalse);
      expect(core.closed, ['watch-0']);
      expect(core.cancelled, isEmpty);
      await tester.pumpAndSettle();
      expect(find.text(core.text), findsOneWidget);
      core.delta('tail');
      await tester.pumpAndSettle();
      expect(find.text(core.text), findsOneWidget);
      expect(core.subscriptions, 2);
    },
  );

  testWidgets(
    'covered route detaches and restores an unconsumed impersonation',
    (tester) async {
      final core = LifecycleCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      core.begin(kind: 'impersonate');
      await tester.pumpAndSettle();
      final navigator = Navigator.of(tester.element(find.byType(ChatPage)));
      unawaited(
        navigator.push(
          MaterialPageRoute<void>(
            builder: (_) => const Scaffold(body: Text('Covered')),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(core.updates.hasListener, isFalse);
      core.delta('draft while hidden');
      core.complete();
      await tester.idle();
      expect(core.text, 'draft while hidden');
      navigator.pop();
      await tester.pumpAndSettle();
      expect(find.text('draft while hidden'), findsOneWidget);
      expect(core.text, isEmpty);
      expect(core.cancelled, isEmpty);
    },
  );

  testWidgets(
    'delta batches rebuild the live bubble without rebuilding the page or history',
    (tester) async {
      final core = _HistoryCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      core.begin();
      core.delta('Live');
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      final timeline = tester.widget<ChatTimeline>(find.byType(ChatTimeline));
      final rebuilt = <String>[];
      final previousHook = debugOnRebuildDirtyWidget;
      debugOnRebuildDirtyWidget = (element, builtOnce) {
        previousHook?.call(element, builtOnce);
        if (element.widget is ChatPage) rebuilt.add('page');
        if (element.widget case MessageBubble(:final message)) {
          rebuilt.add(message.id);
        }
      };
      addTearDown(() => debugOnRebuildDirtyWidget = previousHook);
      for (var i = 0; i < 3; i++) {
        core.delta(' tail');
        if (i == 2) {
          core.updates.add(
            GenerationWatchUpdate.event(
              revision: BigInt.from(++core.revision),
              conversationId: 'c',
              event: const GenerationEvent.reasoningDelta(
                generationId: 'g',
                assistantMessageId: 'm',
                delta: 'Reasoning tail',
              ),
            ),
          );
        }
        core.updates.add(
          GenerationWatchUpdate.event(
            revision: BigInt.from(++core.revision),
            conversationId: 'c',
            event: GenerationEvent.usageUpdated(
              generationId: 'g',
              totalTokens: BigInt.from(i + 1),
            ),
          ),
        );
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 40));
      }
      expect(
        tester.widget<ChatTimeline>(find.byType(ChatTimeline)),
        same(timeline),
      );
      expect(rebuilt, contains('m'));
      expect(rebuilt, isNot(contains('page')));
      expect(rebuilt, isNot(contains('history')));
      expect(find.text('Live tail tail tail'), findsOneWidget);
      final liveBubble = tester
          .widgetList<MessageBubble>(find.byType(MessageBubble))
          .singleWhere((bubble) => bubble.message.id == 'm');
      expect(liveBubble.liveReasoning, 'Reasoning tail');
      expect(
        liveBubble.tokenUsageText,
        appLocalizationsFor(const Locale('en')).tokenCount('3'),
      );
      core.complete();
      await tester.pumpAndSettle();
      expect(find.text('Live tail tail tail'), findsOneWidget);
      expect(
        tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.text,
        isEmpty,
      );
    },
  );

  testWidgets(
    'code copy confirmation survives the terminal projection handoff',
    (tester) async {
      final core = LifecycleCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      core.begin();
      core.delta('```dart\nfinal x = 1;\n```');
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      await tester.tap(find.text('Copy'));
      await tester.pump();
      expect(find.text('Copied'), findsOneWidget);
      core.complete();
      await tester.pumpAndSettle();
      expect(find.text('Copied'), findsOneWidget);
      await tester.pump(const Duration(seconds: 2));
      expect(find.text('Copy'), findsOneWidget);
    },
  );

  for (final operation in ['send', 'continue']) {
    testWidgets(
      '$operation persistence failure retains text across navigation',
      (tester) async {
        final core = _PersistenceFailureCore()..operation = operation;
        final monitor = ChatGenerationMonitor(
          core: core,
          credentials: ProviderCredentialStore(),
        );
        addTearDown(monitor.dispose);
        Future<void> page() => tester.pumpWidget(
          MaterialApp(
            home: ChatGenerationScope(
              monitor: monitor,
              child: ChatPage(
                core: core,
                credentialStore: ProviderCredentialStore(),
              ),
            ),
          ),
        );
        await page();
        await tester.pumpAndSettle();
        final composer = tester.widget<ChatComposer>(find.byType(ChatComposer));
        if (operation == 'continue') {
          final timeline = tester.widget<ChatTimeline>(
            find.byType(ChatTimeline),
          );
          timeline.onContinue!(timeline.messages.single);
        } else {
          composer.composer.text = 'pending';
          composer.onSendMessage();
        }
        await tester.pumpAndSettle();
        core.begin(kind: operation);
        core.delta('unsaved text');
        core.reasoningDelta('unsaved reasoning');
        await tester.pump();
        await tester.pump();
        core.failPersistence();
        // Retained live reasoning has an animated indicator.
        await tester.pump();
        await tester.pump(const Duration(seconds: 1));
        await tester.pump();

        void expectRetained({bool locked = false}) {
          final timeline = tester.widget<ChatTimeline>(
            find.byType(ChatTimeline),
          );
          expect(timeline.generating, locked);
          expect(timeline.live.text, 'unsaved text');
          expect(timeline.live.reasoning, 'unsaved reasoning');
          expect(timeline.liveAssistantId, 'm');
          if (operation == 'continue') {
            expect(timeline.messages.single.status, MessageStatusView.complete);
            expect(timeline.messages.single.parts.single.text, 'saved reply');
          }
        }

        expectRetained(locked: true);
        await tester.pumpWidget(const MaterialApp(home: Text('Main menu')));
        await tester.pumpAndSettle();
        await page();
        await tester.pump();
        await tester.pump(const Duration(seconds: 1));
        await tester.pump();
        expectRetained(locked: true);
        core.command.complete('g');
        await tester.pump();
        expectRetained();
        core.command = Completer<String>();
        final retryComposer = tester.widget<ChatComposer>(
          find.byType(ChatComposer),
        );
        retryComposer.composer.text = 'rejected by degraded storage';
        retryComposer.onSendMessage();
        await tester.pump();
        expectRetained(locked: true);
        core.command.completeError(
          const CoreError(
            kind: CoreErrorKind.storage,
            code: 'storage_operation_failed',
            debugContext: 'degraded storage',
          ),
        );
        await tester.pump();
        await tester.pump();
        expectRetained();
        expect(retryComposer.composer.text, 'rejected by degraded storage');
      },
    );
  }

  testWidgets(
    'later task refresh clears terminal projection while terminal reload waits',
    (tester) async {
      final core = _DelayedReloadCore()..enableFollowUps = true;
      final monitor = ChatGenerationMonitor(
        core: core,
        credentials: ProviderCredentialStore(),
      );
      await monitor.start();
      addTearDown(monitor.dispose);
      await tester.pumpWidget(
        MaterialApp(
          home: ChatGenerationScope(
            monitor: monitor,
            child: ChatPage(
              core: core,
              credentialStore: ProviderCredentialStore(),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      core.begin();
      core.delta('persisted once');
      await tester.pumpAndSettle();
      core.holdNextReload = true;
      core.complete();
      await tester.pump();
      await tester.pump();
      expect(core.heldMessages, isNotNull);
      expect(
        tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.text,
        'persisted once',
      );
      core.followUpGate.complete();
      await tester.pumpAndSettle();
      final timeline = tester.widget<ChatTimeline>(find.byType(ChatTimeline));
      expect(timeline.live.text, isEmpty);
      expect(timeline.liveAssistantId, isNull);
      core.terminalReload.complete(core.heldMessages!);
      await tester.pumpAndSettle();
      expect(
        tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.text,
        isEmpty,
      );
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
    },
  );

  for (final operation in ['send', 'impersonate']) {
    testWidgets('summary failure warns without stopping $operation', (
      tester,
    ) async {
      final core = LifecycleCore();
      core.begin(kind: operation);
      core.delta('partial');
      await showChat(tester, core);
      await tester.pumpAndSettle();
      core.updates.add(
        GenerationWatchUpdate.event(
          revision: BigInt.from(++core.revision),
          conversationId: 'c',
          event: GenerationEvent.contextSummaryFailed(
            generationId: 'g',
            error: const CoreError(
              kind: CoreErrorKind.internal,
              code: 'context_summary_failed',
              debugContext: 'Summary unavailable',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expectToast(appLocalizationsFor(const Locale('en')).contextSummaryFailed);
      expect(find.byTooltip('Stop'), findsOneWidget);
      expect(core.cancelled, isEmpty);
    });
  }

  testWidgets(
    'unsupported system locale preserves notifications and follow-ups',
    (tester) async {
      final core = LifecycleCore()..enableFollowUps = true;
      core.followUpGate.complete();
      final monitor = ChatGenerationMonitor(
        core: core,
        credentials: ProviderCredentialStore(),
        localizations: () => appLocalizationsFor(const Locale('fr', 'FR')),
      );
      await monitor.start();
      addTearDown(monitor.dispose);
      core.begin();
      await tester.pumpAndSettle();
      expect(
        calls.where((call) => call.method == 'updatePresentation'),
        isNotEmpty,
      );
      core.complete();
      await tester.pumpAndSettle();
      expect(core.executedTasks, [
        ModelTask.sceneState,
        ModelTask.suggestions,
        ModelTask.title,
      ]);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('title refresh failure does not drop later claimed completions', (
    tester,
  ) async {
    final core = _BatchFailureCore()
      ..status = 'completed'
      ..enableFollowUps = true;
    core.followUpGate.complete();
    final monitor = ChatGenerationMonitor(
      core: core,
      credentials: ProviderCredentialStore(),
    );
    await monitor.start();
    addTearDown(monitor.dispose);
    await tester.pumpAndSettle();
    expect(core.titleReads, 3);
    expect(core.executedTasks, [
      ModelTask.sceneState,
      ModelTask.suggestions,
      ModelTask.title,
      ModelTask.sceneState,
      ModelTask.suggestions,
      ModelTask.title,
    ]);
    expect(monitor.tasksFor('c2')?.busy, isFalse);
  });

  testWidgets(
    'navigation detaches UI while generation and notification continue, then reattaches',
    (tester) async {
      final core = LifecycleCore();
      final monitor = ChatGenerationMonitor(
        core: core,
        credentials: ProviderCredentialStore(),
      );
      await monitor.start();
      addTearDown(monitor.dispose);
      await showChat(tester, core);
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField), 'hello');
      await tester.tap(find.byTooltip('Send'));
      await tester.pump();
      // Dispose before the start command returns.
      await tester.pumpWidget(const MaterialApp(home: Text('Main menu')));
      await tester.pump();
      core.begin();
      core.command.complete('g');
      core.delta('first');
      await tester.pump();
      expect(core.cancelled, isEmpty);
      expect(core.closed, isNotEmpty);
      expect(calls.where((c) => c.method == 'clearPresentation'), isEmpty);
      expect(calls.where((c) => c.method == 'updatePresentation'), isNotEmpty);
      await tester.pumpWidget(const MaterialApp(home: Text('Settings')));
      core.delta(' second');
      await tester.pump();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      expect(
        tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.text,
        'first second',
      );
      expect(find.byTooltip('Stop'), findsOneWidget);
      core.delta(' third');
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 34));
      expect(
        tester.widget<ChatTimeline>(find.byType(ChatTimeline)).live.text,
        'first second third',
      );
      await tester.tap(find.byTooltip('Stop'));
      await tester.pumpAndSettle();
      expect(core.cancelled, ['g']);
    },
  );

  testWidgets(
    'explicit stop before command returns targets accepted generation after page disposal',
    (tester) async {
      final core = LifecycleCore();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField), 'hello');
      await tester.tap(find.byTooltip('Send'));
      await tester.pump();
      await tester.tap(find.byTooltip('Stop'));
      await tester.pump();
      await tester.pumpWidget(const SizedBox());
      core.begin();
      core.command.complete('g');
      await tester.pump();
      await tester.pump();
      expect(core.cancelled, ['g']);
    },
  );

  testWidgets(
    'completion off page runs follow-ups once and reentry loads durable response',
    (tester) async {
      final core = LifecycleCore();
      final monitor = ChatGenerationMonitor(
        core: core,
        credentials: ProviderCredentialStore(),
      );
      await monitor.start();
      addTearDown(monitor.dispose);
      core.begin();
      core.delta('saved answer');
      core.complete();
      await tester.pumpAndSettle();
      expect(core.completionClaimed, isTrue);
      expect(core.configuredTasks, [
        ModelTask.sceneState,
        ModelTask.suggestions,
        ModelTask.title,
      ]);
      await showChat(tester, core);
      await tester.pumpAndSettle();
      expect(find.text('saved answer'), findsOneWidget);
      expect(find.byTooltip('Stop'), findsNothing);
      expect(
        core.configuredTasks.where((t) => t == ModelTask.sceneState),
        hasLength(1),
      );
    },
  );

  testWidgets(
    'completed impersonation is recovered once after finishing off page',
    (tester) async {
      final core = LifecycleCore();
      core.begin(kind: 'impersonate');
      core.delta('finished draft');
      core.complete();
      await showChat(tester, core);
      await tester.pumpAndSettle();
      expect(find.text('finished draft'), findsOneWidget);
      expect(find.text('插入代写草稿'), findsNothing);
      expect(core.text, isEmpty);
      expect(core.draftClaims, 1);
      await tester.pumpWidget(const SizedBox());
      await showChat(tester, core);
      await tester.pumpAndSettle();
      expect(
        tester.widget<ChatComposer>(find.byType(ChatComposer)).composer.text,
        isEmpty,
      );
      expect(core.draftClaims, 1);
    },
  );

  testWidgets(
    'in-flight automatic tasks survive disposal and finish the sequence once',
    (tester) async {
      final core = LifecycleCore()..enableFollowUps = true;
      final monitor = ChatGenerationMonitor(
        core: core,
        credentials: ProviderCredentialStore(),
      );
      await monitor.start();
      addTearDown(monitor.dispose);
      await showChat(tester, core);
      await tester.pumpAndSettle();
      core.begin();
      core.delta('answer');
      core.complete();
      await tester.pumpAndSettle();
      expect(core.executedTasks, [ModelTask.sceneState]);
      await tester.pumpWidget(const MaterialApp(home: Text('Settings')));
      await tester.pump();
      expect(core.cancelledTasks, isEmpty);
      core.followUpGate.complete();
      await tester.pumpAndSettle();
      expect(core.executedTasks, [
        ModelTask.sceneState,
        ModelTask.suggestions,
        ModelTask.title,
      ]);
      await showChat(tester, core);
      await tester.pumpAndSettle();
      expect(core.executedTasks, hasLength(3));
    },
  );

  testWidgets('notification stop works with no ChatPage', (tester) async {
    final core = LifecycleCore();
    final monitor = ChatGenerationMonitor(
      core: core,
      credentials: ProviderCredentialStore(),
    );
    await monitor.start();
    addTearDown(monitor.dispose);
    core.begin();
    await tester.pump();
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    await messenger.handlePlatformMessage(
      'kevera/platform/generation_presentation',
      const StandardMethodCodec().encodeMethodCall(
        const MethodCall('cancelGeneration', {'generationId': 'g'}),
      ),
      (_) {},
    );
    await tester.pump();
    expect(core.cancelled, ['g']);
  });

  testWidgets(
    'impersonation resumes its draft and never overwrites edited composer text',
    (tester) async {
      final core = LifecycleCore();
      core.begin(kind: 'impersonate');
      core.delta('draft');
      await showChat(tester, core);
      await tester.pumpAndSettle();
      expect(find.text('draft'), findsOneWidget);
      await tester.enterText(find.byType(TextField), 'my words');
      core.delta(' complete');
      core.complete();
      await tester.pumpAndSettle();
      expect(find.text('my words'), findsOneWidget);
      expect(find.text('Insert drafted message'), findsOneWidget);
      await tester.tap(find.text('Insert drafted message'));
      await tester.pumpAndSettle();
      expect(find.text('my words\ndraft complete'), findsOneWidget);
    },
  );
}
