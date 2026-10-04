// Standalone profile entrypoint. Never imported by the shipping app.
import 'dart:async';
import 'dart:convert';
import 'dart:developer' show TimelineTask;

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:kevera_next/chat/chat_timeline.dart';
import 'package:kevera_next/chat/frame_event_coalescer.dart';
import 'package:kevera_next/chat/live_message_projection.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/display_settings_scope.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

final markdownReplayCases = <String, String>{
  'prose': List.filled(
    100,
    'A paragraph with **bold**, *emphasis*, and a [link](https://example.com). More words for wrapping across several lines.\n\n',
  ).join(),
  'code':
      'Before the fence.\n\n```dart\n${List.generate(300, (i) => 'final value$i = [$i, 2, 3]; // code line\n').join()}```\n\nAfter the fence.',
  'table':
      '| Name | Value | Notes |\n| --- | ---: | --- |\n${List.generate(300, (i) => '| Row $i | $i | A table entry for wrapping |\n').join()}',
};

void main() => runApp(
  MaterialApp(
    theme: KeveraTheme.light(),
    locale: const Locale('en'),
    localizationsDelegates: AppLocalizations.localizationsDelegates,
    supportedLocales: AppLocalizations.supportedLocales,
    home: const _Replay(),
  ),
);

class _Replay extends StatefulWidget {
  const _Replay();
  @override
  State<_Replay> createState() => _ReplayState();
}

class _ReplayState extends State<_Replay> {
  static final _messages = [
    for (var i = 0; i < 6; i++)
      MessageView(
        id: 'history-$i',
        conversationId: 'replay',
        role: MessageRoleView.assistant,
        status: MessageStatusView.complete,
        createdAtMs: 0,
        parts: const [
          MessagePartView(
            kind: MessagePartKindView.text,
            text: 'History **unchanged**.',
          ),
        ],
      ),
    const MessageView(
      id: 'live',
      conversationId: 'replay',
      role: MessageRoleView.assistant,
      status: MessageStatusView.generating,
      createdAtMs: 0,
      parts: [],
    ),
  ];
  final _live = LiveMessageProjection();
  final _scroll = ScrollController();
  final _settings = DisplaySettingsController(_SettingsCore());
  final _frames = <FrameTiming>[];
  Timer? _producer;
  FrameEventCoalescer<String>? _coalescer;
  int _run = 0;
  bool _collect = false;
  Completer<void>? _finished;

  @override
  void initState() {
    super.initState();
    SchedulerBinding.instance.addTimingsCallback(_timings);
    WidgetsBinding.instance.addPostFrameCallback((_) => unawaited(_replay()));
  }

  void _timings(List<FrameTiming> timings) {
    if (_collect) _frames.addAll(timings);
  }

  Future<void> _replay() async {
    for (final entry in markdownReplayCases.entries) {
      for (final markdown in [false, true]) {
        await _settings.setMarkdownAssistant(markdown);
        final samples = <Map<String, num>>[];
        for (var repetition = 0; repetition < 4; repetition++) {
          if (!mounted) return;
          _live.text = '';
          setState(() => _run++);
          await Future<void>.delayed(const Duration(seconds: 1));
          if (!mounted) return;
          _frames.clear();
          _collect = true;
          final elapsed = Stopwatch()..start();
          final trace = TimelineTask()
            ..start(
              'markdown-replay',
              arguments: {
                'case': entry.key,
                'markdown': markdown,
                'repetition': repetition,
              },
            );
          final finished = _finished = Completer<void>();
          _coalescer = FrameEventCoalescer<String>(
            onFlush: (chunks) {
              _live.text += chunks.join();
              _live.publish();
              WidgetsBinding.instance.addPostFrameCallback((_) {
                if (!mounted) return;
                if (_scroll.hasClients) _scroll.jumpTo(0);
                if (_live.text.length == entry.value.length &&
                    !finished.isCompleted) {
                  finished.complete();
                }
              });
            },
          );
          var offset = 0;
          // Simulated provider arrivals, not a rendering/frame timer.
          _producer = Timer.periodic(const Duration(milliseconds: 20), (timer) {
            final end = (offset + 96).clamp(0, entry.value.length);
            _coalescer!.add(entry.value.substring(offset, end));
            offset = end;
            if (offset == entry.value.length) timer.cancel();
          });
          await finished.future;
          elapsed.stop();
          trace.finish();
          if (!mounted) return;
          // Allow the engine to deliver its final batched frame timings.
          await Future<void>.delayed(const Duration(seconds: 1));
          _collect = false;
          if (!mounted) return;
          final budget = 1000000 / View.of(context).display.refreshRate;
          final ui = _frames.map((f) => f.buildDuration.inMicroseconds).toList()
            ..sort();
          final raster =
              _frames.map((f) => f.rasterDuration.inMicroseconds).toList()
                ..sort();
          int? percentile(List<int> values, double p) =>
              values.isEmpty ? null : values[((values.length - 1) * p).round()];
          debugPrint(
            'markdown-replay ${jsonEncode({'case': entry.key, 'markdown': markdown, 'warmup': repetition == 0, 'repetition': repetition, 'characters': entry.value.length, 'chunkCharacters': 96, 'arrivalMs': 20, 'elapsedMs': elapsed.elapsedMilliseconds, 'frames': ui.length, 'frameBudgetUs': budget, 'uiP50Us': percentile(ui, .5), 'uiP95Us': percentile(ui, .95), 'rasterP95Us': percentile(raster, .95), 'overBudgetFrames': _frames.where((f) => f.buildDuration.inMicroseconds > budget || f.rasterDuration.inMicroseconds > budget).length})}',
          );
          if (repetition > 0 && ui.isNotEmpty) {
            samples.add({
              'uiP50Us': percentile(ui, .5)!,
              'uiP95Us': percentile(ui, .95)!,
              'rasterP95Us': percentile(raster, .95)!,
              'overBudgetFrames': _frames
                  .where(
                    (f) =>
                        f.buildDuration.inMicroseconds > budget ||
                        f.rasterDuration.inMicroseconds > budget,
                  )
                  .length,
              'elapsedMs': elapsed.elapsedMilliseconds,
            });
          }
          _coalescer!.dispose();
        }
        if (samples.length == 3) {
          final summary = <String, Object?>{
            'case': entry.key,
            'markdown': markdown,
          };
          for (final metric in samples.first.keys) {
            final values = samples.map((sample) => sample[metric]!).toList()
              ..sort();
            summary[metric] = {
              'min': values.first,
              'median': values[1],
              'max': values.last,
            };
          }
          debugPrint('markdown-replay-summary ${jsonEncode(summary)}');
        }
      }
    }
  }

  @override
  void dispose() {
    _producer?.cancel();
    if (_finished case final finished? when !finished.isCompleted) {
      finished.complete();
    }
    _coalescer?.dispose();
    SchedulerBinding.instance.removeTimingsCallback(_timings);
    _settings.dispose();
    _live.dispose();
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => DisplaySettingsScope(
    notifier: _settings,
    child: Scaffold(
      body: Center(
        child: SizedBox(
          width: 360,
          height: 640,
          child: ChatTimeline(
            key: ValueKey(_run),
            scrollController: _scroll,
            messages: _messages,
            loading: false,
            generating: true,
            liveAssistantId: 'live',
            live: _live,
            onEdit: (_) {},
            onRegenerate: (_) {},
            onRetry: (_) {},
            onDelete: (_) {},
          ),
        ),
      ),
    ),
  );
}

class _SettingsCore implements KeveraCore {
  @override
  Future<void> setDisplaySettings({required DisplaySettings settings}) async {}
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}
