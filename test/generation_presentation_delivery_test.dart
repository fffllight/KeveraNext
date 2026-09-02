import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/generation_platform_bridge.dart';
import 'package:kevera_next/generation_presentation.dart';
import 'package:kevera_next/src/rust/api/core.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('GenerationPresentation delivery retry and success latch', () {
    late List<MethodCall> log;
    late MethodChannel channel;
    late GenerationPlatformBridge bridge;

    setUp(() {
      log = <MethodCall>[];
      channel = const MethodChannel('kevera/platform/generation_presentation');
      bridge = GenerationPlatformBridge(channel: channel);
      bridge.resetForTesting();
    });

    tearDown(() {
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, null);
      bridge.resetForTesting();
    });

    test('failed delivery does not latch as successful, retries on next event, and suppresses subsequent 100 deltas on success', () async {
      var failFirstCall = true;

      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (MethodCall methodCall) async {
            log.add(methodCall);
            if (methodCall.method == 'updatePresentation' && failFirstCall) {
              failFirstCall = false;
              throw PlatformException(
                code: 'SERVICE_START_FAILED',
                message: 'Foreground service could not start',
              );
            }
            return null;
          });

      const projector = GenerationPresentationProjector();
      GenerationPresentation? currentPresentation;

      void handleEvent(GenerationEvent event) {
        final nextPresentation = projector.project(
          current: currentPresentation,
          event: event,
          conversationTitle: 'Conversation',
          activeGenerationId: 'gen-retry-1',
        );
        if (nextPresentation != null &&
            (nextPresentation != currentPresentation ||
                bridge.lastSuccessfullySentPresentation != nextPresentation)) {
          currentPresentation = nextPresentation;
          bridge.updatePresentation(nextPresentation);
        }
      }

      // Event 1: started event triggers first delivery, which fails
      handleEvent(
        const GenerationEvent.started(
          generationId: 'gen-retry-1',
          assistantMessageId: 'asst-1',
        ),
      );
      await Future<void>.delayed(Duration.zero);

      expect(log.length, 1);
      expect(
        bridge.lastSuccessfullySentPresentation,
        isNull,
        reason: 'failed delivery must NOT be latched as successful',
      );

      // Event 2: first text delta. Projector returns identical Generating snapshot,
      // but because bridge.lastSuccessfullySentPresentation != nextPresentation, delivery retries.
      handleEvent(
        const GenerationEvent.textDelta(
          generationId: 'gen-retry-1',
          assistantMessageId: 'asst-1',
          delta: 'First chunk',
        ),
      );
      await Future<void>.delayed(Duration.zero);

      expect(log.length, 2, reason: 'must retry delivery after prior failure');
      expect(
        bridge.lastSuccessfullySentPresentation,
        isNotNull,
        reason: 'successful delivery must be latched',
      );

      // Next 100 text deltas: identical snapshot and bridge already latched success -> zero calls
      for (var i = 0; i < 100; i++) {
        handleEvent(
          GenerationEvent.textDelta(
            generationId: 'gen-retry-1',
            assistantMessageId: 'asst-1',
            delta: ' chunk $i',
          ),
        );
      }
      await Future<void>.delayed(Duration.zero);

      expect(
        log.length,
        2,
        reason: 'all 100 subsequent deltas must be deduplicated once delivery succeeded',
      );
    });

    test('clearPresentation clears local latch only when matching active generationId', () async {
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (MethodCall methodCall) async {
            log.add(methodCall);
            return null;
          });

      const presentation = GenerationPresentation(
        version: 1,
        generationId: 'gen-clear-1',
        phase: GenerationPhase.generating,
        title: 'Title',
        subtitle: 'Generating…',
        detail: 'Generating response…',
        progressMode: GenerationProgressMode.indeterminate,
        progress: null,
        terminal: false,
      );

      await bridge.updatePresentation(presentation);
      expect(bridge.lastSuccessfullySentPresentation, isNotNull);

      // Mismatched generationId does not clear local latch
      await bridge.clearPresentation('unrelated-gen');
      expect(bridge.lastSuccessfullySentPresentation, isNotNull);

      // Matching generationId clears local latch
      await bridge.clearPresentation('gen-clear-1');
      expect(bridge.lastSuccessfullySentPresentation, isNull);
    });

    test(
      'requestNotificationPermission prompts at most once per session',
      () async {
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (MethodCall methodCall) async {
              log.add(methodCall);
              return true;
            });

        final first = await bridge.requestNotificationPermission();
        expect(first, isTrue);
        expect(log.length, 1);

        // Second request in same session is ignored and returns false without invoking platform
        final second = await bridge.requestNotificationPermission();
        expect(second, isFalse);
        expect(log.length, 1);
      },
    );
  });
}
