import 'package:kevera_next/logging/application_log_capture.dart';

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:kevera_next/chat/chat_model_tasks.dart';
import 'package:kevera_next/chat/generation_presentation.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';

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

  void _update(GenerationWatchUpdate update) {
    if (_disposed) return;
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
      conversationTitle: _titles[conversationId] ?? 'Kevera Next',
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
