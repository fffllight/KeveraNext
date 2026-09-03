import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/chat/generation_presentation.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('GenerationPlatformBridge', () {
    late List<MethodCall> log;
    late MethodChannel channel;
    late GenerationPlatformBridge bridge;

    setUp(() {
      log = <MethodCall>[];
      channel = const MethodChannel('kevera/platform/generation_presentation');
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (MethodCall methodCall) async {
            log.add(methodCall);
            if (methodCall.method == 'requestNotificationPermission') {
              return true;
            }
            return null;
          });
      bridge = GenerationPlatformBridge(channel: channel);
    });

    tearDown(() {
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, null);
    });

    test('updatePresentation invokes channel and deduplicates identical presentation', () async {
      const presentation = GenerationPresentation(
        version: 1,
        generationId: 'gen-1',
        phase: GenerationPhase.generating,
        title: 'Title',
        subtitle: 'Generating…',
        detail: 'Generating response…',
        progressMode: GenerationProgressMode.indeterminate,
        progress: null,
        terminal: false,
      );

      await bridge.updatePresentation(presentation);
      expect(log.length, 1);
      expect(log.first.method, 'updatePresentation');
      expect((log.first.arguments as Map)['generationId'], 'gen-1');

      // Second identical presentation should be deduplicated
      await bridge.updatePresentation(presentation);
      expect(log.length, 1);
    });

    test('clearPresentation invokes channel', () async {
      await bridge.clearPresentation('gen-1');
      expect(log.length, 1);
      expect(log.first.method, 'clearPresentation');
      expect((log.first.arguments as Map)['generationId'], 'gen-1');
    });

    test(
      'requestNotificationPermission invokes channel and returns result',
      () async {
        final result = await bridge.requestNotificationPermission();
        expect(result, isTrue);
        expect(log.length, 1);
        expect(log.first.method, 'requestNotificationPermission');
      },
    );

    test('incoming cancelGeneration triggers cancel handler', () async {
      String? cancelledId;
      bridge.setCancelHandler((id) {
        cancelledId = id;
      });

      // Simulate incoming call from platform
      final byteData = const StandardMethodCodec().encodeMethodCall(
        const MethodCall('cancelGeneration', {'generationId': 'gen-cancel-1'}),
      );

      await TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .handlePlatformMessage(
            'kevera/platform/generation_presentation',
            byteData,
            (ByteData? reply) {},
          );

      expect(cancelledId, 'gen-cancel-1');
    });
  });
}
