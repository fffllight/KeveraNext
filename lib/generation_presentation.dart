import 'package:flutter/foundation.dart';
import 'package:kevera_next/src/rust/api/core.dart';

enum GenerationPhase {
  preparing,
  reasoning,
  generating,
  toolRunning,
  completed,
  failed,
  cancelled,
}

enum GenerationProgressMode { none, indeterminate }

@immutable
class GenerationPresentation {
  const GenerationPresentation({
    required this.version,
    required this.generationId,
    required this.phase,
    required this.title,
    required this.subtitle,
    required this.detail,
    required this.progressMode,
    required this.progress,
    required this.terminal,
  });

  final int version;
  final String generationId;
  final GenerationPhase phase;
  final String title;
  final String subtitle;
  final String detail;
  final GenerationProgressMode progressMode;
  final double? progress;
  final bool terminal;

  Map<String, dynamic> toMap() {
    return {
      'version': version,
      'generationId': generationId,
      'phase': phase.name,
      'title': title,
      'subtitle': subtitle,
      'detail': detail,
      'progressMode': progressMode.name,
      'progress': progress,
      'terminal': terminal,
    };
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is GenerationPresentation &&
          runtimeType == other.runtimeType &&
          version == other.version &&
          generationId == other.generationId &&
          phase == other.phase &&
          title == other.title &&
          subtitle == other.subtitle &&
          detail == other.detail &&
          progressMode == other.progressMode &&
          progress == other.progress &&
          terminal == other.terminal;

  @override
  int get hashCode => Object.hash(
    version,
    generationId,
    phase,
    title,
    subtitle,
    detail,
    progressMode,
    progress,
    terminal,
  );

  @override
  String toString() =>
      'GenerationPresentation(id: $generationId, phase: ${phase.name}, title: $title, subtitle: $subtitle, detail: $detail, terminal: $terminal)';
}

class GenerationPresentationProjector {
  const GenerationPresentationProjector();

  /// Derives the next [GenerationPresentation] snapshot from a [GenerationEvent].
  ///
  /// Returns `null` if the event is stale (not matching [activeGenerationId])
  /// or if the event does not alter the presentation snapshot.
  GenerationPresentation? project({
    required GenerationPresentation? current,
    required GenerationEvent event,
    required String conversationTitle,
    required String? activeGenerationId,
  }) {
    final eventGenerationId = _extractGenerationId(event);
    if (activeGenerationId != null && eventGenerationId != activeGenerationId) {
      return null;
    }

    final effectiveTitle = conversationTitle.trim().isNotEmpty
        ? conversationTitle.trim()
        : 'Kevera Next';

    return event.when(
      started: (generationId, _) {
        return GenerationPresentation(
          version: 1,
          generationId: generationId,
          phase: GenerationPhase.generating,
          title: effectiveTitle,
          subtitle: 'Generating…',
          detail: 'Generating response…',
          progressMode: GenerationProgressMode.indeterminate,
          progress: null,
          terminal: false,
        );
      },
      reasoningDelta: (generationId, _, _) {
        if (current != null &&
            current.generationId == generationId &&
            current.phase == GenerationPhase.reasoning) {
          return current;
        }
        return GenerationPresentation(
          version: 1,
          generationId: generationId,
          phase: GenerationPhase.reasoning,
          title: effectiveTitle,
          subtitle: 'Thinking…',
          detail: 'Thinking…',
          progressMode: GenerationProgressMode.indeterminate,
          progress: null,
          terminal: false,
        );
      },
      textDelta: (generationId, _, _) {
        if (current != null &&
            current.generationId == generationId &&
            current.phase == GenerationPhase.generating) {
          return current;
        }
        return GenerationPresentation(
          version: 1,
          generationId: generationId,
          phase: GenerationPhase.generating,
          title: effectiveTitle,
          subtitle: 'Generating…',
          detail: 'Generating response…',
          progressMode: GenerationProgressMode.indeterminate,
          progress: null,
          terminal: false,
        );
      },
      toolStateUpdated: (generationId, _, toolName, status) {
        if (status == ToolStateView.running) {
          return GenerationPresentation(
            version: 1,
            generationId: generationId,
            phase: GenerationPhase.toolRunning,
            title: effectiveTitle,
            subtitle: 'Using $toolName…',
            detail: 'Using $toolName…',
            progressMode: GenerationProgressMode.indeterminate,
            progress: null,
            terminal: false,
          );
        } else {
          return GenerationPresentation(
            version: 1,
            generationId: generationId,
            phase: GenerationPhase.generating,
            title: effectiveTitle,
            subtitle: 'Generating…',
            detail: 'Generating response…',
            progressMode: GenerationProgressMode.indeterminate,
            progress: null,
            terminal: false,
          );
        }
      },
      usageUpdated: (_, _, _, _) {
        return current;
      },
      completed: (generationId, _) {
        return GenerationPresentation(
          version: 1,
          generationId: generationId,
          phase: GenerationPhase.completed,
          title: effectiveTitle,
          subtitle: 'Completed',
          detail: 'Completed',
          progressMode: GenerationProgressMode.none,
          progress: null,
          terminal: true,
        );
      },
      cancelled: (generationId, _) {
        return GenerationPresentation(
          version: 1,
          generationId: generationId,
          phase: GenerationPhase.cancelled,
          title: effectiveTitle,
          subtitle: 'Cancelled',
          detail: 'Cancelled',
          progressMode: GenerationProgressMode.none,
          progress: null,
          terminal: true,
        );
      },
      failed: (generationId, _, error) {
        final errorDetail = error.userMessage.trim().isNotEmpty
            ? error.userMessage.trim()
            : 'Generation failed';
        return GenerationPresentation(
          version: 1,
          generationId: generationId,
          phase: GenerationPhase.failed,
          title: effectiveTitle,
          subtitle: 'Generation failed',
          detail: errorDetail,
          progressMode: GenerationProgressMode.none,
          progress: null,
          terminal: true,
        );
      },
    );
  }

  String _extractGenerationId(GenerationEvent event) {
    return event.when(
      started: (id, _) => id,
      textDelta: (id, _, _) => id,
      reasoningDelta: (id, _, _) => id,
      usageUpdated: (id, _, _, _) => id,
      toolStateUpdated: (id, _, _, _) => id,
      completed: (id, _) => id,
      cancelled: (id, _) => id,
      failed: (id, _, _) => id,
    );
  }
}
