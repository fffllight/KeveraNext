import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/generation_presentation.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('GenerationPlatformBridge', () {
    late List<MethodCall> log;
    late MethodChannel channel;
    late GenerationPlatformBridge bridge;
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
      await bridge.updatePresentation(presentation);
      expect(log.length, 1);
      expect(log.first.method, 'updatePresentation');
      expect((log.first.arguments as Map)['generationId'], 'gen-1');

      // Second identical presentation should be deduplicated
      await bridge.updatePresentation(presentation);
      expect(log.length, 1);
    });

    test(
      'identical presentation retries after both delivery attempts fail',
      () async {
        var failuresRemaining = 2;
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (methodCall) async {
              log.add(methodCall);
              if (failuresRemaining > 0) {
                failuresRemaining--;
                throw PlatformException(code: 'SERVICE_START_FAILED');
              }
              return null;
            });
        await bridge.updatePresentation(presentation);
        expect(bridge.lastSuccessfullySentPresentation, isNull);
        await bridge.updatePresentation(presentation);

        expect(log, hasLength(3));
        expect(bridge.lastSuccessfullySentPresentation, presentation);
      },
    );

    test(
      'successful retry is latched and identical updates are deduplicated',
      () async {
        final latchesDuringDelivery = <GenerationPresentation?>[];
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (call) async {
              log.add(call);
              latchesDuringDelivery.add(
                bridge.lastSuccessfullySentPresentation,
              );
              if (log.length == 1) {
                throw PlatformException(code: 'SERVICE_START_FAILED');
              }
              return null;
            });

        await bridge.updatePresentation(presentation);
        expect(log, hasLength(2));
        expect(latchesDuringDelivery, [null, null]);
        expect(bridge.lastSuccessfullySentPresentation, presentation);

        await bridge.updatePresentation(presentation);
        expect(log, hasLength(2));
      },
    );

    test('clearPresentation only clears the matching generation', () async {
      await bridge.updatePresentation(presentation);
      await bridge.clearPresentation('unrelated-gen');
      expect(log, hasLength(1));
      expect(bridge.lastSuccessfullySentPresentation, presentation);

      await bridge.clearPresentation('gen-1');
      expect(log.length, 2);
      expect(log.last.method, 'clearPresentation');
      expect((log.last.arguments as Map)['generationId'], 'gen-1');
      expect(bridge.lastSuccessfullySentPresentation, isNull);
    });

    test(
      'requestNotificationPermission prompts at most once per session',
      () async {
        final result = await bridge.requestNotificationPermission();
        expect(result, isTrue);
        expect(log.length, 1);
        expect(log.first.method, 'requestNotificationPermission');
        expect(await bridge.requestNotificationPermission(), isFalse);
        expect(log, hasLength(1));
      },
    );

    test('incoming cancelGeneration triggers cancel handler', () async {
      String? cancelledId;
      bridge.setCancelHandler(
        owner: 'test',
        handler: (id) {
          cancelledId = id;
        },
      );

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

    test('chat lane overrides Moments and clearing chat restores it', () async {
      const moments = GenerationPresentation(
        version: 1,
        generationId: 'moment-job:job-1',
        phase: GenerationPhase.generating,
        title: 'Moments',
        subtitle: '1 active',
        detail: 'Posting',
        progressMode: GenerationProgressMode.indeterminate,
        progress: null,
        terminal: false,
      );
      const chat = GenerationPresentation(
        version: 1,
        generationId: 'chat-1',
        phase: GenerationPhase.generating,
        title: 'Chat',
        subtitle: 'Generating…',
        detail: 'Generating response…',
        progressMode: GenerationProgressMode.indeterminate,
        progress: null,
        terminal: false,
      );

      await bridge.updatePresentation(
        moments,
        lane: GenerationPresentationLane.moments,
      );
      await bridge.updatePresentation(chat);
      await bridge.clearPresentation('chat-1');

      final updates = log
          .where((call) => call.method == 'updatePresentation')
          .map((call) => (call.arguments as Map)['generationId'])
          .toList();
      expect(updates, ['moment-job:job-1', 'chat-1', 'moment-job:job-1']);
      expect(bridge.lastSuccessfullySentPresentation, moments);
    });

    test('terminal chat switches directly back to Moments', () async {
      const moments = GenerationPresentation(
        version: 1,
        generationId: 'moment-job:job-1',
        phase: GenerationPhase.generating,
        title: 'Moments',
        subtitle: '1 active',
        detail: 'Posting',
        progressMode: GenerationProgressMode.indeterminate,
        progress: null,
        terminal: false,
      );
      const activeChat = GenerationPresentation(
        version: 1,
        generationId: 'chat-1',
        phase: GenerationPhase.generating,
        title: 'Chat',
        subtitle: 'Generating…',
        detail: 'Generating response…',
        progressMode: GenerationProgressMode.indeterminate,
        progress: null,
        terminal: false,
      );
      const completedChat = GenerationPresentation(
        version: 1,
        generationId: 'chat-1',
        phase: GenerationPhase.completed,
        title: 'Chat',
        subtitle: 'Completed',
        detail: 'Completed',
        progressMode: GenerationProgressMode.none,
        progress: null,
        terminal: true,
      );

      await bridge.updatePresentation(
        moments,
        lane: GenerationPresentationLane.moments,
      );
      await bridge.updatePresentation(activeChat);
      await bridge.updatePresentation(completedChat);

      final updates = log
          .where((call) => call.method == 'updatePresentation')
          .map((call) => (call.arguments as Map)['generationId'])
          .toList();
      expect(updates, ['moment-job:job-1', 'chat-1', 'moment-job:job-1']);
      expect(bridge.lastSuccessfullySentPresentation, moments);
    });
  });
}
