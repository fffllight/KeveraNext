import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:kevera_next/chat/chat_composer.dart' show RetainedAsset;
import 'package:kevera_next/chat/chat_model_tasks.dart';
import 'package:kevera_next/chat/generation_presentation.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/generation.dart';

/// A UI submission outlives its route; Core still owns the accepted generation.
class ChatSubmission {
  ChatSubmission({required this.conversationId, this.draft});
  final String conversationId;
  SubmissionDraft? draft;
  bool pending = true;
  bool handedToCore = false;
  bool stopRequested = false;
  String? generationId;
  String? terminalGenerationId;
  BigInt terminalRevision = BigInt.from(-1);
  String? cancelledGenerationId;
  Object? error;
}

class SubmissionDraft {
  const SubmissionDraft({
    required this.draftText,
    required this.draftImagePaths,
    this.editingMessageId,
    this.retainedAssets = const [],
  });
  final String draftText;
  final List<String> draftImagePaths;
  final String? editingMessageId;
  final List<RetainedAsset> retainedAssets;
}

/// Application lifetime presentation and credential orchestration. Core owns jobs.
class ChatGenerationMonitor extends ChangeNotifier {
  ChatGenerationMonitor({
    required this.core,
    required this.credentials,
    GenerationPlatformBridge? platformBridge,
    this.localizations,
  }) : _platform = platformBridge ?? GenerationPlatformBridge.instance;

  final KeveraCore core;
  final ProviderProfileCredentialStore credentials;
  final GenerationPlatformBridge _platform;
  final AppLocalizations Function()? localizations;
  final _projector = const GenerationPresentationProjector();
  final Map<String, ChatModelTasks> _tasks = {};
  final Map<String, String> _titles = {};
  StreamSubscription<GenerationWatchUpdate>? _subscription;
  String? _subscriptionId;
  GenerationPresentation? _presentation;
  bool _disposed = false;
  bool _started = false;
  bool _draining = false;
  bool _drainRequested = false;

  int _completedTaskRevision = 0;
  int get completedTaskRevision => _completedTaskRevision;

  ChatModelTasks? tasksFor(String? conversationId) {
    if (conversationId == null || _disposed) return null;
    return _tasks.putIfAbsent(conversationId, () {
      final tasks = ChatModelTasks(core, credentials);
      tasks.addListener(_changed);
      return tasks;
    });
  }

  final Map<String, ChatSubmission> _submissions = {};

  ChatSubmission? submissionFor(String? conversationId) =>
      _submissions[conversationId];

  ChatSubmission submit({
    required String conversationId,
    required Future<bool?> checkpoint,
    required Future<String> Function() start,
    SubmissionDraft? draft,
  }) {
    final current = _submissions[conversationId];
    if (current?.pending == true) return current!;
    final submission = ChatSubmission(
      conversationId: conversationId,
      draft: draft,
    );
    _submissions[conversationId] = submission;
    unawaited(_prepareSubmission(submission, checkpoint, start));
    notifyListeners();
    return submission;
  }

  Future<void> _prepareSubmission(
    ChatSubmission submission,
    Future<bool?> checkpoint,
    Future<String> Function() start,
  ) async {
    try {
      if (await checkpoint == false) throw StateError('tavern_flush_failed');
      if (submission.stopRequested || _disposed) return;
      try {
        await credentials.refreshContextSummaryCredentials(core);
      } on Object {
        // Core owns the summary fallback when credentials are unavailable.
      }
      if (submission.stopRequested || _disposed) return;
      submission.handedToCore = true;
      final id = await start();
      submission.generationId = id;
      submission.draft = null;
      if (submission.stopRequested) {
        try {
          await stopSubmission(submission, generationId: id);
        } on Object catch (error) {
          // A failed stop must never turn an accepted command into a failed draft.
          submission.error = error;
        }
      }
    } on Object catch (error) {
      if (!submission.stopRequested || submission.handedToCore) {
        submission.error = error;
      }
    } finally {
      submission.pending = false;
      if (!_disposed) notifyListeners();
    }
  }

  Future<void> stopSubmission(
    ChatSubmission submission, {
    String? generationId,
  }) async {
    submission.stopRequested = true;
    if (!submission.handedToCore) {
      submission.pending = false;
      if (!_disposed) notifyListeners();
      return;
    }
    final id = generationId ?? submission.generationId;
    if (id == null ||
        id == submission.terminalGenerationId ||
        id == submission.cancelledGenerationId) {
      return;
    }
    submission.cancelledGenerationId = id;
    try {
      await core.cancelGeneration(generationId: id);
    } on Object {
      submission.cancelledGenerationId = null;
      rethrow;
    }
  }

  Future<void> start() async {
    if (_started || _disposed) return;
    _started = true;
    try {
      final id = await core.createGenerationSubscription();
      if (_disposed) {
        await core.unwatchGenerations(subscriptionId: id);
        return;
      }
      _subscriptionId = id;
      _platform.setCancelHandler(
        owner: this,
        handler: (id) {
          if (id == _presentation?.generationId) {
            unawaited(
              core.cancelGeneration(generationId: id).catchError((
                Object error,
              ) {
                debugPrint('Could not stop generation: $error');
                return false;
              }),
            );
          }
        },
      );
      _subscription = core
          .watchGenerations(subscriptionId: id)
          .listen(
            _update,
            onError: (Object error, StackTrace stack) {
              ApplicationLogCapture.capture(
                'Generation observation',
                error,
                stack,
              );
              debugPrint('Generation observation failed: $error');
            },
          );
      // Titles are presentation metadata; a read failure must not detach generation observation.
      try {
        for (final conversation in await core.listConversations()) {
          _titles[conversation.id] = conversation.title;
        }
      } on Object catch (error) {
        debugPrint('Could not load generation titles: $error');
      }
    } on Object catch (error) {
      debugPrint('Could not observe generations: $error');
    }
  }

  void observeSubmission(GenerationWatchUpdate update) {
    void terminal(String conversationId, String id, BigInt revision) {
      final submission = _submissions[conversationId];
      if (submission == null || revision <= submission.terminalRevision) return;
      submission.terminalRevision = revision;
      submission.terminalGenerationId = id;
    }

    update.when(
      snapshot: (_, generations) {
        for (final generation in generations) {
          if (!generation.isActive) {
            terminal(
              generation.conversationId,
              generation.generationId,
              generation.revision,
            );
          }
        }
      },
      event: (revision, conversationId, event) {
        if (event is GenerationEvent_Completed ||
            event is GenerationEvent_Cancelled ||
            event is GenerationEvent_Failed) {
          terminal(conversationId, event.generationId, revision);
        }
      },
    );
  }

  void _update(GenerationWatchUpdate update) {
    if (_disposed) return;
    observeSubmission(update);
    var checkCompleted = false;
    update.when(
      snapshot: (_, generations) {
        checkCompleted = true;
        for (final generation in generations) {
          if (generation.isActive ||
              generation.generationId == _presentation?.generationId) {
            _present(generation.conversationId, generation.presentationEvent);
          }
        }
      },
      event: (_, conversationId, event) {
        _present(conversationId, event);
        checkCompleted = event.whenOrNull(completed: (_, _) => true) ?? false;
      },
    );
    if (checkCompleted) {
      _drainRequested = true;
      unawaited(_drainCompleted());
    }
  }

  void _present(String conversationId, GenerationEvent event) {
    final next = _projector.project(
      current: _presentation,
      event: event,
      conversationTitle: _titles[conversationId] ?? '',
      activeGenerationId: null,
      l10n: localizations?.call(),
    );
    if (next == null) return;
    // Re-sending an unchanged snapshot changes nothing on screen but does start
    // the foreground service again, and a snapshot that repeats an already
    // delivered terminal state could wake it for a generation that is over
    // (DEF-01). GenerationPresentation has value equality, so this also drops the
    // usage-only and unchanged-tool-state repeats.
    if (next == _presentation) return;
    _presentation = next;
    unawaited(_platform.updatePresentation(next));
  }

  Future<void> _drainCompleted() async {
    if (_draining || _disposed) return;
    _draining = true;
    try {
      while (_drainRequested && !_disposed) {
        _drainRequested = false;
        final completed = await core.takeCompletedGenerations();
        for (final generation in completed) {
          if (_disposed) return;
          final tasks = tasksFor(generation.conversationId)!;
          await tasks.run(
            generation.conversationId,
            generation.assistantMessageId,
            localizations?.call() ?? lookupAppLocalizations(const Locale('en')),
          );
          if (_disposed) return;
          try {
            for (final conversation in await core.listConversations()) {
              _titles[conversation.id] = conversation.title;
            }
          } on Object catch (error) {
            debugPrint('Could not refresh generation titles: $error');
          }
          if (_disposed) return;
          _completedTaskRevision++;
          notifyListeners();
        }
      }
    } on Object catch (error) {
      debugPrint('Could not run generation follow-up: $error');
    } finally {
      _draining = false;
    }
  }

  void _changed() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _platform.setCancelHandler(owner: this);
    unawaited(_subscription?.cancel());
    final id = _subscriptionId;
    if (id != null) unawaited(core.unwatchGenerations(subscriptionId: id));
    for (final tasks in _tasks.values) {
      tasks.removeListener(_changed);
      tasks.dispose();
    }
    super.dispose();
  }
}

class ChatGenerationScope extends InheritedNotifier<ChatGenerationMonitor> {
  const ChatGenerationScope({
    required ChatGenerationMonitor monitor,
    required super.child,
    super.key,
  }) : super(notifier: monitor);
  static ChatGenerationMonitor? of(BuildContext context) => context
      .dependOnInheritedWidgetOfExactType<ChatGenerationScope>()
      ?.notifier;
}

extension GenerationSnapshotPresentation on GenerationSnapshot {
  bool get isActive => status == 'preparing' || status == 'running';
  GenerationEvent get presentationEvent {
    if (status == 'completed') {
      return GenerationEvent.completed(
        generationId: generationId,
        assistantMessageId: assistantMessageId,
      );
    }
    if (status == 'cancelled') {
      return GenerationEvent.cancelled(
        generationId: generationId,
        assistantMessageId: assistantMessageId,
      );
    }
    if (error != null) {
      return GenerationEvent.failed(
        generationId: generationId,
        assistantMessageId: assistantMessageId,
        error: error!,
        terminalPersisted: terminalPersisted,
      );
    }
    if (phase == 'toolRunning' && toolState == ToolStateView.running) {
      return GenerationEvent.toolStateUpdated(
        generationId: generationId,
        toolRunId: toolRunId!,
        toolName: toolName!,
        status: toolState!,
      );
    }
    if (phase == 'reasoning') {
      return GenerationEvent.reasoningDelta(
        generationId: generationId,
        assistantMessageId: assistantMessageId,
        delta: '',
      );
    }
    return GenerationEvent.started(
      generationId: generationId,
      assistantMessageId: assistantMessageId,
    );
  }
}
