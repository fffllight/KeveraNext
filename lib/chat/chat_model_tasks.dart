import 'package:kevera_next/src/rust/error.dart';

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/model_tasks.dart';

/// The application monitor owns execution; pages may load display-only results.
/// Core owns prompts, validation, results and persistence.
class ChatModelTasks extends ChangeNotifier {
  ChatModelTasks(this.core, this.credentials);
  final KeveraCore core;
  final ProviderProfileCredentialStore credentials;
  ChatSuggestions? suggestions;
  String? error;
  bool busy = false;
  int _epoch = 0;
  String? _request;

  void cancel() {
    ++_epoch;
    final id = _request;
    _request = null;
    if (id != null) {
      unawaited(core.cancelModelTask(requestId: id).catchError((Object _) {}));
    }
    busy = false;
    suggestions = null;
    error = null;
  }

  Future<void> load(String conversationId) async {
    final epoch = _epoch;
    try {
      final settings = await core.getModelTaskSettings(
        task: ModelTask.suggestions,
      );
      final result = settings.modelId == null
          ? null
          : await core.loadChatSuggestions(conversationId: conversationId);
      if (epoch != _epoch) return;
      suggestions = result;
      notifyListeners();
    } on Object {
      /* Optional results must not prevent loading the conversation. */
    }
  }

  Future<void> run(
    String conversationId,
    String anchor,
    AppLocalizations l10n,
  ) async {
    cancel();
    final epoch = _epoch;
    busy = true;
    notifyListeners();
    for (final task in [
      ModelTask.sceneState,
      ModelTask.suggestions,
      ModelTask.title,
    ]) {
      if (epoch != _epoch) return;
      try {
        final settings = await core.getModelTaskSettings(task: task);
        if (settings.modelId == null) continue;
        final profiles = await core.listProviderProfiles();
        final profile = profiles
            .where((p) => p.id == settings.modelId)
            .firstOrNull;
        if (profile == null) throw StateError('Task model unavailable');
        final providerId = profile.providerId ?? profile.id;
        final target = ProviderProfileCredentialStore.profileCredentialTarget(
          profile.kind,
          profile.baseUrl,
        );
        final key = await credentials.readApiKey(providerId, target: target);
        final headers = await credentials.modelHeaders(
          providerId,
          profile.id,
          target,
        );
        if (epoch != _epoch) return;
        final id =
            'chat-task-$conversationId-${task.name}-${DateTime.now().microsecondsSinceEpoch}';
        _request = id;
        await core.runModelTask(
          request: ModelTaskRequest(
            task: task,
            conversationId: conversationId,
            anchorMessageId: anchor,
            requestId: id,
            modelId: profile.id,
            credentialTarget: target,
          ),
          apiKey: key ?? '',
          headers: headers,
        );
        if (epoch != _epoch) return;
        _request = null;
        if (task == ModelTask.suggestions) await load(conversationId);
      } on Object catch (e) {
        if (epoch != _epoch) return;
        _request = null;
        final name = switch (task) {
          ModelTask.suggestions => l10n.modelTaskSuggestionsLabel,
          ModelTask.title => l10n.modelTaskTitleLabel,
          _ => l10n.sceneState,
        };
        error =
            '$name: ${e is CoreError ? coreErrorMessage(l10n, e) : l10n.modelTaskFailed}';
      }
    }
    if (epoch != _epoch) return;
    busy = false;
    notifyListeners();
  }

  @override
  void dispose() {
    cancel();
    super.dispose();
  }
}
