import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/generation_presentation.dart';
import 'package:kevera_next/src/rust/api/generation.dart';
import 'package:kevera_next/src/rust/error.dart';

void main() {
  const projector = GenerationPresentationProjector();

  group('GenerationPresentationProjector', () {
    test('started event derives initial generating presentation', () {
      const event = GenerationEvent.started(
        generationId: 'gen-1',
        assistantMessageId: 'msg-1',
      );

      final presentation = projector.project(
        current: null,
        event: event,
        conversationTitle: 'Test Chat',
        activeGenerationId: 'gen-1',
      );

      expect(presentation, isNotNull);
      expect(presentation!.version, 1);
      expect(presentation.generationId, 'gen-1');
      expect(presentation.phase, GenerationPhase.generating);
      expect(presentation.title, 'Test Chat');
      expect(presentation.subtitle, 'Generating…');
      expect(presentation.detail, 'Generating response…');
      expect(presentation.progressMode, GenerationProgressMode.indeterminate);
      expect(presentation.terminal, isFalse);
    });

    test('reasoningDelta transitions to reasoning phase and deduplicates', () {
      var presentation = projector.project(
        current: null,
        event: const GenerationEvent.started(
          generationId: 'gen-1',
          assistantMessageId: 'msg-1',
        ),
        conversationTitle: 'Test Chat',
        activeGenerationId: 'gen-1',
      );

      final firstReasoning = projector.project(
        current: presentation,
        event: const GenerationEvent.reasoningDelta(
          generationId: 'gen-1',
          assistantMessageId: 'msg-1',
          delta: 'Thinking first piece',
        ),
        conversationTitle: 'Test Chat',
        activeGenerationId: 'gen-1',
      );

      expect(firstReasoning, isNotNull);
      expect(firstReasoning!.phase, GenerationPhase.reasoning);
      expect(firstReasoning.subtitle, 'Thinking…');
      expect(firstReasoning.terminal, isFalse);

      // Second reasoning delta should return the exact same presentation (deduplicated)
      final secondReasoning = projector.project(
        current: firstReasoning,
        event: const GenerationEvent.reasoningDelta(
          generationId: 'gen-1',
          assistantMessageId: 'msg-1',
          delta: ' and more thoughts',
        ),
        conversationTitle: 'Test Chat',
        activeGenerationId: 'gen-1',
      );

      expect(secondReasoning, equals(firstReasoning));
    });

    test(
      'textDelta transitions to generating and deduplicates subsequent deltas',
      () {
        final reasoning = projector.project(
          current: null,
          event: const GenerationEvent.reasoningDelta(
            generationId: 'gen-1',
            assistantMessageId: 'msg-1',
            delta: 'thinking',
          ),
          conversationTitle: 'Test Chat',
          activeGenerationId: 'gen-1',
        );
        expect(reasoning?.phase, GenerationPhase.reasoning);

        final firstText = projector.project(
          current: reasoning,
          event: const GenerationEvent.textDelta(
            generationId: 'gen-1',
            assistantMessageId: 'msg-1',
            delta: 'Hello',
          ),
          conversationTitle: 'Test Chat',
          activeGenerationId: 'gen-1',
        );

        expect(firstText, isNotNull);
        expect(firstText!.phase, GenerationPhase.generating);
        expect(firstText.subtitle, 'Generating…');
        expect(firstText.detail, 'Generating response…');

        final secondText = projector.project(
          current: firstText,
          event: const GenerationEvent.textDelta(
            generationId: 'gen-1',
            assistantMessageId: 'msg-1',
            delta: ' world',
          ),
          conversationTitle: 'Test Chat',
          activeGenerationId: 'gen-1',
        );

        expect(secondText, equals(firstText));
      },
    );

    test(
      'toolStateUpdated transitions to toolRunning and back to generating',
      () {
        final initial = projector.project(
          current: null,
          event: const GenerationEvent.started(
            generationId: 'gen-1',
            assistantMessageId: 'msg-1',
          ),
          conversationTitle: 'Test Chat',
          activeGenerationId: 'gen-1',
        );

        final toolRunning = projector.project(
          current: initial,
          event: const GenerationEvent.toolStateUpdated(
            generationId: 'gen-1',
            toolRunId: 'tool-1',
            toolName: 'calculator',
            status: ToolStateView.running,
          ),
          conversationTitle: 'Test Chat',
          activeGenerationId: 'gen-1',
        );

        expect(toolRunning, isNotNull);
        expect(toolRunning!.phase, GenerationPhase.toolRunning);
        expect(toolRunning.subtitle, 'Using calculator…');
        expect(toolRunning.detail, 'Using calculator…');

        final toolCompleted = projector.project(
          current: toolRunning,
          event: const GenerationEvent.toolStateUpdated(
            generationId: 'gen-1',
            toolRunId: 'tool-1',
            toolName: 'calculator',
            status: ToolStateView.completed,
          ),
          conversationTitle: 'Test Chat',
          activeGenerationId: 'gen-1',
        );

        expect(toolCompleted, isNotNull);
        expect(toolCompleted!.phase, GenerationPhase.generating);
        expect(toolCompleted.subtitle, 'Generating…');
        expect(toolCompleted.detail, 'Generating response…');
      },
    );

    test('terminal events produce terminal snapshots', () {
      final completed = projector.project(
        current: null,
        event: const GenerationEvent.completed(
          generationId: 'gen-1',
          assistantMessageId: 'msg-1',
        ),
        conversationTitle: 'Test Chat',
        activeGenerationId: 'gen-1',
      );
      expect(completed, isNotNull);
      expect(completed!.phase, GenerationPhase.completed);
      expect(completed.terminal, isTrue);
      expect(completed.progressMode, GenerationProgressMode.none);

      final cancelled = projector.project(
        current: null,
        event: const GenerationEvent.cancelled(
          generationId: 'gen-1',
          assistantMessageId: 'msg-1',
        ),
        conversationTitle: 'Test Chat',
        activeGenerationId: 'gen-1',
      );
      expect(cancelled, isNotNull);
      expect(cancelled!.phase, GenerationPhase.cancelled);
      expect(cancelled.terminal, isTrue);

      final failed = projector.project(
        current: null,
        event: const GenerationEvent.failed(
          terminalPersisted: true,
          generationId: 'gen-1',
          assistantMessageId: 'msg-1',
          error: CoreError(
            kind: CoreErrorKind.rateLimit,
            code: 'rate_limited',
            debugContext: 'provider 429',
          ),
        ),
        conversationTitle: 'Test Chat',
        activeGenerationId: 'gen-1',
      );
      expect(failed, isNotNull);
      expect(failed!.phase, GenerationPhase.failed);
      expect(
        failed.detail,
        'The model provider rate limit was reached. Try again later.',
      );
      expect(failed.terminal, isTrue);
    });

    test('stale generation event is rejected', () {
      final stale = projector.project(
        current: null,
        event: const GenerationEvent.textDelta(
          generationId: 'gen-old',
          assistantMessageId: 'msg-old',
          delta: 'stale text',
        ),
        conversationTitle: 'Test Chat',
        activeGenerationId: 'gen-current',
      );

      expect(stale, isNull);
    });

    test('presentation serialization matches payload contract', () {
      const presentation = GenerationPresentation(
        version: 1,
        generationId: 'gen-123',
        phase: GenerationPhase.toolRunning,
        title: 'Work Chat',
        subtitle: 'Using web_search…',
        detail: 'Using web_search…',
        progressMode: GenerationProgressMode.indeterminate,
        progress: null,
        terminal: false,
      );

      final map = presentation.toMap();
      expect(map['version'], 1);
      expect(map['generationId'], 'gen-123');
      expect(map['phase'], 'toolRunning');
      expect(map['title'], 'Work Chat');
      expect(map['subtitle'], 'Using web_search…');
      expect(map['detail'], 'Using web_search…');
      expect(map['progressMode'], 'indeterminate');
      expect(map['progress'], isNull);
      expect(map['terminal'], isFalse);
    });
  });
}
