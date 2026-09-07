import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/chat_generation_monitor.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/model_tasks.dart';

class _SuggestionCore implements KeveraCore {
  final reads = <Completer<ChatSuggestions>>[];
  @override
  Future<ModelTaskSettings> getModelTaskSettings({
    required ModelTask task,
  }) async => ModelTaskSettings(task: task, prompt: '', modelId: 'model');
  @override
  Future<ChatSuggestions> loadChatSuggestions({
    required String conversationId,
  }) {
    final read = Completer<ChatSuggestions>();
    reads.add(read);
    return read.future;
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  test('one owner accepts latest validated suggestions even when anchor is unchanged', () async {
    final core = _SuggestionCore();
    final monitor = ChatGenerationMonitor(
      core: core,
      credentials: ProviderCredentialStore(),
    );
    final tasks = monitor.tasksFor('conversation')!;
    expect(identical(tasks, monitor.tasksFor('conversation')), isTrue);
    const stale = ChatSuggestions(
      anchorMessageId: 'same-last-message',
      suggestions: ['stale'],
      status: 'ready',
    );
    const invalidated = ChatSuggestions(
      anchorMessageId: 'same-last-message',
      suggestions: [],
      status: '',
    );
    final first = tasks.load('conversation');
    await Future<void>.delayed(Duration.zero);
    core.reads[0].complete(stale);
    await first;
    final old = tasks.load('conversation');
    await Future<void>.delayed(Duration.zero);
    final fresh = tasks.load('conversation');
    await Future<void>.delayed(Duration.zero);
    core.reads[2].complete(invalidated);
    await fresh;
    core.reads[1].complete(stale);
    await old;
    expect(tasks.suggestions!.suggestions, isEmpty);
    monitor.dispose();
  });
}
