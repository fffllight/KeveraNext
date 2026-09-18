import 'dart:async';
import 'dart:isolate';

import 'package:kevera_next/tavern/message_html.dart';

/// One spawned worker and everything that belongs to it. The instance is the
/// identity a callback checks: a message from a worker that has already been
/// torn down must not complete a request, fail the current worker, or close a
/// port that a replacement owns.
class _Worker {
  _Worker(this.events, this.control);

  final ReceivePort events;
  final ReceivePort control;

  /// Answered with the request port once the isolate announces it. A worker
  /// that exits or fails to spawn completes it with an error instead, so a
  /// render waiting on the handshake cannot outlive the worker.
  final started = Completer<SendPort>();

  Isolate? isolate;
  SendPort? requests;

  /// Set before the ports are closed, so late callbacks stop being acted on.
  bool dead = false;
}

/// Spawns the worker isolate. Injectable so a test can drive the paths a real
/// `Isolate.spawn` does not produce on demand: a spawn that fails before the
/// handshake, and a spawn still in flight when the worker is disposed.
typedef MessageHtmlSpawner = Future<Isolate> Function(
  void Function(SendPort events) entryPoint,
  SendPort events,
  SendPort control,
);

/// Runs the display-only Markdown/HTML conversion off the UI isolate.
///
/// One worker is spawned on first use and reused for the whole page: a message
/// render is frequent, and spawning an isolate per message costs more than the
/// parse it moves away. A worker that fails to start or exits leaves no
/// half-state: its ports are closed, the requests it owed are failed, and the
/// next render spawns a replacement.
class MessageHtmlWorker {
  MessageHtmlWorker({MessageHtmlSpawner? spawn})
    : _spawner = spawn ?? _spawnIsolate;

  final MessageHtmlSpawner _spawner;

  static Future<Isolate> _spawnIsolate(
    void Function(SendPort events) entryPoint,
    SendPort events,
    SendPort control,
  ) => Isolate.spawn(
    entryPoint,
    events,
    debugName: 'kevera-message-html',
    onExit: control,
    onError: control,
  );

  _Worker? _active;
  Future<_Worker>? _spawning;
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
    final worker = _active;
    if (worker != null) {
      _send(worker, id, text);
      return pending.future;
    }
    // The handshake may still be in flight. [_fail] or a failed startup has
    // already failed this request, so a startup error is swallowed here rather
    // than surfacing as an unhandled rejection.
    _ensureWorker().then(
      (worker) => _send(worker, id, text),
      onError: (Object error) => _failRequest(id, error),
    );
    return pending.future;
  }

  /// The worker being spawned, or the one already serving renders. Concurrent
  /// first renders share one spawn instead of racing several isolates.
  Future<_Worker> _ensureWorker() {
    final current = _spawning;
    if (current != null) return current;
    final future = _spawn();
    _spawning = future;
    void settled() {
      if (identical(_spawning, future)) _spawning = null;
    }

    future.then((_) => settled(), onError: (Object _) => settled());
    return future;
  }

  void _send(_Worker worker, int id, String text) {
    if (_pending[id] == null || worker.dead) return;
    try {
      worker.requests!.send(<Object>[id, text]);
    } on Object catch (error) {
      _failRequest(id, error);
    }
  }

  Future<_Worker> _spawn() async {
    final worker = _Worker(ReceivePort(), ReceivePort());
    // Not every path awaits the handshake, and a worker released before it
    // answered completes this with an error. Observing it here keeps that from
    // surfacing as an unhandled rejection; a path that does await it still sees
    // the same error.
    worker.started.future.ignore();
    worker.events.listen((message) {
      if (worker.dead) return;
      if (message is SendPort) {
        if (!worker.started.isCompleted) worker.started.complete(message);
        return;
      }
      _complete(message as List<Object?>);
    });
    // A worker that exits or throws cannot answer, so what it owed fails now.
    // This also fails the handshake if it never happened.
    worker.control.listen(
      (_) => _fail(worker, StateError('message_html_worker_exited')),
    );
    Isolate isolate;
    try {
      isolate = await _spawner(
        _serve,
        worker.events.sendPort,
        worker.control.sendPort,
      );
    } on Object catch (error) {
      // Nothing was spawned, so this attempt only has to release its own ports
      // and let a later render try again.
      _abandon(worker, StateError('message_html_worker_spawn_failed: $error'));
      rethrow;
    }
    worker.isolate = isolate;
    // The handshake can still be in flight when the page goes away; releasing
    // this attempt afterwards is what keeps its ports from outliving it.
    if (_disposed) {
      _abandon(worker, StateError('message_html_worker_disposed'));
      isolate.kill(priority: Isolate.immediate);
      throw StateError('message_html_worker_disposed');
    }
    worker.requests = await worker.started.future;
    if (_disposed || worker.dead) {
      _abandon(worker, StateError('message_html_worker_disposed'));
      isolate.kill(priority: Isolate.immediate);
      throw StateError('message_html_worker_disposed');
    }
    _active = worker;
    return worker;
  }

  /// Releases a worker that never became usable, so its ports cannot outlive it
  /// and whatever waits on its handshake stops waiting.
  void _abandon(_Worker worker, Object error) {
    if (worker.dead) return;
    worker.dead = true;
    worker.events.close();
    worker.control.close();
    if (!worker.started.isCompleted) worker.started.completeError(error);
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

  void _failRequest(int id, Object error) {
    final pending = _pending.remove(id);
    if (pending != null && !pending.isCompleted) pending.completeError(error);
  }

  /// Drops the worker and fails whatever it still owed, so no caller waits on a
  /// reply that cannot arrive. A later render spawns a fresh isolate.
  void _fail(_Worker worker, Object error) {
    _abandon(worker, error);
    worker.isolate?.kill(priority: Isolate.immediate);
    worker.isolate = null;
    if (identical(_active, worker)) _active = null;
    _failPending(error);
  }

  void _failPending(Object error) {
    final pending = _pending.values.toList();
    _pending.clear();
    for (final request in pending) {
      if (!request.isCompleted) request.completeError(error);
    }
  }

  Future<void> dispose() async {
    if (_disposed) return;
    _disposed = true;
    final error = StateError('message_html_worker_disposed');
    final worker = _active;
    if (worker != null) {
      _fail(worker, error);
    } else {
      _failPending(error);
    }
    // A spawn may still be in flight. It releases its own ports and isolate when
    // it sees [_disposed]; waiting for it here is what makes dispose() mean the
    // ports are closed rather than merely scheduled to close.
    while (true) {
      final spawning = _spawning;
      if (spawning == null) break;
      try {
        await spawning;
      } on Object {
        // The failed attempt already released itself.
      }
      final started = _active;
      if (started != null) _fail(started, error);
    }
    _failPending(error);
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
