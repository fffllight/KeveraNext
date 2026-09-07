import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:kevera_next/logging/logging_rust_handler.dart';
import 'package:kevera_next/app/kevera_app.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/logging.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/src/rust/frb_generated.dart';

class _UnusedApiImpl implements BaseApiImpl<BaseWire> {
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _Core implements KeveraCore {
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _Api implements RustLibApi {
  final messages = <String>[];
  bool failWrites = false;

  @override
  dynamic noSuchMethod(Invocation invocation) {
    switch (invocation.memberName) {
      case #crateApiLoggingAppendApplicationLog:
        if (failWrites) throw StateError('disk full');
        messages.add(invocation.namedArguments[#message] as String);
        return null;
      case #crateApiLoggingInstallRustDiagnostics:
        return null;
      case #crateApiLoggingImportNativeLogs:
        return Future<void>.value();
      case #crateApiLoggingGetLoggingSettings:
        return Future.value(
          const LoggingSettingsView(
            applicationEnabled: true,
            requestEnabled: true,
            contextEnabled: false,
            retentionDays: 7,
            maxTotalSizeMb: 50,
          ),
        );
    }
    return super.noSuchMethod(invocation);
  }
}

class _ReleaseDetails extends FlutterErrorDetails {
  _ReleaseDetails({required super.exception, required super.stack});
  @override
  String toString({DiagnosticLevel minLevel = DiagnosticLevel.info}) => '';
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('startup failure can export diagnostics without opening Core', (
    tester,
  ) async {
    final calls = <String>[];
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    const diagnostics = MethodChannel('kevera/platform/diagnostics');
    const document = MethodChannel('kevera/platform/document');
    messenger.setMockMethodCallHandler(diagnostics, (call) async {
      calls.add(call.method);
      return call.method == 'prepareExport' ? '/cache/startup.jsonl' : null;
    });
    messenger.setMockMethodCallHandler(document, (call) async {
      expect(call.method, 'saveDocument');
      expect(call.arguments['sourcePath'], '/cache/startup.jsonl');
      return true;
    });
    await tester.pumpWidget(const KeveraBootstrapFailure());
    await tester.tap(find.text('Export diagnostics'));
    await tester.pumpAndSettle();
    expect(calls, ['prepareExport', 'cleanupExport']);
    messenger.setMockMethodCallHandler(document, null);
    messenger.setMockMethodCallHandler(diagnostics, null);
  });

  test('keeps exception and unfiltered stack when diagnostic rendering is stripped', () {
    final details = _ReleaseDetails(
      exception: StateError('render failed'),
      stack: StackTrace.fromString('#0 first frame\n#999 FINAL FRAME'),
    );
    final text = formatFlutterError(details);
    expect(text, contains('render failed'));
    expect(text, contains('#0 first frame'));
    expect(text, contains('#999 FINAL FRAME'));
    final core = formatApplicationError(
      const CoreError(
        kind: CoreErrorKind.network,
        userMessage: 'Could not connect',
        debugContext: 'TLS certificate verification failed',
      ),
      StackTrace.fromString('caller frame'),
    );
    expect(core, contains('TLS certificate verification failed'));
    expect(core, contains('caller frame'));
  });

  test('bootstrap fallback, synchronous framework capture and failed-write recovery', () async {
    final native = <MethodCall>[];
    const channel = MethodChannel('kevera/platform/diagnostics');
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (call) async {
          native.add(call);
          return call.method == 'directory' ? '/native/diagnostics' : null;
        });
    await ApplicationLogCapture.capture(
      'Bootstrap',
      StateError('Core open failed'),
      StackTrace.fromString('boot frame'),
    );
    expect(native.single.method, 'record');
    expect(native.single.arguments['message'], contains('boot frame'));
    final api = _Api();
    RustLib.initMock(api: api);
    await ApplicationLogCapture.attach(_Core());
    final originalFlutter = FlutterError.onError;
    final originalPlatform = ui.PlatformDispatcher.instance.onError;
    FlutterError.onError = (_) {};
    try {
      ApplicationLogCapture.install();
      FlutterError.onError!(
        _ReleaseDetails(
          exception: StateError('widget failed'),
          stack: StackTrace.fromString('widget final frame'),
        ),
      );
      // No pump, microtask, or await: the synchronous FFI call has already happened.
      expect(api.messages.single, contains('widget final frame'));
      expect(
        ui.PlatformDispatcher.instance.onError!(
          StateError('uncaught'),
          StackTrace.fromString('async frame'),
        ),
        isTrue,
      );
      expect(api.messages.last, contains('async frame'));
      const failure = CoreError(
        kind: CoreErrorKind.storage,
        userMessage: 'Storage failed',
        debugContext: 'SQLite constraint failed',
      );
      final task = SyncTask(
        callFfi: () => throw failure,
        codec: SseCodec<void, CoreError>(
          decodeSuccessData: (_) {},
          decodeErrorData: (_) => failure,
        ),
        constMeta: const TaskConstMeta(
          debugName: 'test_api',
          argNames: ['conversationId', 'apiKey', 'text'],
        ),
        argValues: [
          'conversation-1',
          'unprefixed-private-key',
          'private conversation text',
        ],
        apiImpl: _UnusedApiImpl(),
      );
      expect(
        () => LoggingRustHandler().executeSync(task),
        throwsA(same(failure)),
      );
      expect(api.messages.last, contains('SQLite constraint failed'));
      expect(api.messages.last, contains('conversation-1'));
      expect(api.messages.last, isNot(contains('unprefixed-private-key')));
      expect(api.messages.last, isNot(contains('private conversation text')));
      api.failWrites = true;
      await ApplicationLogCapture.capture(
        'Storage fallback',
        StateError('original failure'),
        StackTrace.fromString('original frame'),
      );
      final fallback = native.lastWhere((call) => call.method == 'record');
      expect(fallback.arguments['message'], contains('original failure'));
      expect(fallback.arguments['message'], contains('original frame'));
      expect(ApplicationLogCapture.warning.value, isNotNull);
    } finally {
      FlutterError.onError = originalFlutter;
      ui.PlatformDispatcher.instance.onError = originalPlatform;
      ApplicationLogCapture.warning.value = null;
    }
  });
}
