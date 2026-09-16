import 'dart:async';
import 'dart:isolate';

import 'package:kevera_next/tavern/message_html.dart';

/// Runs the display-only Markdown/HTML conversion off the UI isolate.
///
/// One worker is spawned on first use and reused for the whole page: a message
/// render is frequent, and spawning an isolate per message costs more than the
/// parse it moves away.
class MessageHtmlWorker {
  Isolate? _isolate;
  ReceivePort? _events;
  ReceivePort? _control;

  /// The worker's request port, once the handshake answered.
  SendPort? _requests;
  Future<SendPort>? _startup;
  final _pending = <int, Completer<List<Map<String, Object>>>>{};
  int _nextId = 0;
  bool _disposed = false;

  /// Renders [text] on the worker. The returned future belongs to the caller,
  /// so a worker that disappears fails exactly the requests it still owed.
  Future<List<Map<String, Object>>> render(String text) {
    if (_disposed) {
      return Future.error(StateError('message_html_worker_disposed'));
    }
    final id = _nextId++;
    final pending = Completer<List<Map<String, Object>>>();
    _pending[id] = pending;
    final requests = _requests;
    if (requests != null) {
      _send(requests, id, text);
      return pending.future;
    }
    // A failed handshake is swallowed here: [_teardown] has already failed this
    // request, and an unhandled error would otherwise surface from the worker.
    (_startup ??= _start()).then(
      (port) => _send(port, id, text),
      onError: (Object _) {},
    );
    return pending.future;
  }

  void _send(SendPort requests, int id, String text) {
    if (_pending[id] == null) return;
    try {
      requests.send(<Object>[id, text]);
    } on Object catch (error) {
      final pending = _pending.remove(id);
      if (pending != null && !pending.isCompleted) pending.completeError(error);
    }
  }

  Future<SendPort> _start() async {
    final events = ReceivePort();
    final control = ReceivePort();
    final started = Completer<SendPort>();
    events.listen((message) {
      if (message is SendPort) {
        if (!started.isCompleted) started.complete(message);
        return;
      }
      _complete(message as List<Object?>);
    });
    // A worker that exits or throws cannot answer, so what it owed fails now.
    control.listen((_) => _teardown(StateError('message_html_worker_exited')));
    final isolate = await Isolate.spawn(
      _serve,
      events.sendPort,
      debugName: 'kevera-message-html',
      onExit: control.sendPort,
      onError: control.sendPort,
    );
    if (_disposed) {
      isolate.kill(priority: Isolate.immediate);
      throw StateError('message_html_worker_disposed');
    }
    _isolate = isolate;
    _events = events;
    _control = control;
    _requests = await started.future;
    return _requests!;
  }

  void _complete(List<Object?> message) {
    final pending = _pending.remove(message[0]);
    if (pending == null) return;
    final error = message.length > 2 ? message[2] : null;
    if (error != null) {
      pending.completeError(StateError(error as String));
      return;
    }
    pending.complete((message[1] as List).cast<Map<String, Object>>());
  }

  /// Drops the worker and fails whatever it still owed, so no caller waits on a
  /// reply that cannot arrive. A later render spawns a fresh isolate.
  void _teardown(Object? error) {
    final failure = error ?? StateError('message_html_worker_lost');
    final pending = _pending.values.toList();
    _pending.clear();
    _startup = null;
    _requests = null;
    _events?.close();
    _control?.close();
    _events = null;
    _control = null;
    final isolate = _isolate;
    _isolate = null;
    isolate?.kill(priority: Isolate.immediate);
    for (final request in pending) {
      if (!request.isCompleted) request.completeError(failure);
    }
  }

  Future<void> dispose() async {
    if (_disposed) return;
    _disposed = true;
    _teardown(StateError('message_html_worker_disposed'));
  }
}

/// Isolate entry point: renders requests in arrival order and answers each one.
Future<void> _serve(SendPort events) async {
  final requests = ReceivePort();
  events.send(requests.sendPort);
  await for (final message in requests) {
    final request = message as List<Object?>;
    final id = request[0] as int;
    try {
      events.send(<Object?>[id, tavernMessageHtml(request[1] as String)]);
    } on Object catch (error) {
      events.send(<Object?>[id, null, error.toString()]);
    }
  }
}
