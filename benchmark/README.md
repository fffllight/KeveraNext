# Tavern message parse

Standalone diagnostic entrypoint; the production app does not import it.

```sh
dart run benchmark/tavern_message_parse.dart
```

Measures the display-only Markdown/HTML conversion of a Tavern message body
(`lib/tavern/message_html.dart`), which runs once per message render. Fixtures
cover preset markup, a container wrapping 300/1500/4000 body lines, pure prose
and an unterminated comment. Compare against the recorded before/after numbers
in `docs/tavern_helper.md` when touching that file. Host Dart VM timing, not
device frame timing.

# Windowing harness

`benchmark/tavern_window/` runs the real `tavern-host/host.js` against a
fabricated native bridge in a browser DOM and reports how many message iframes
stay alive, plus placeholder geometry and scroll stability. See its README for
the procedure and the measured before/after.

# Markdown stream replay

Standalone diagnostic entrypoint; the production app does not import it.

```sh
flutter run --profile -d DEVICE_ID -t benchmark/markdown_stream_replay.dart --no-pub
```

The replay uses the actual `ChatTimeline`, `MessageBubble`, assistant Markdown
setting, and 30 Hz frame coalescer. It fixes the viewport at 360 × 640 logical
pixels, six short historical messages, 96-character arrivals every 20 ms, and
scrolling to offset zero after each flush. Cases cover 100 prose paragraphs,
a 300-line fenced code block, and a 300-row table. Each case runs with Markdown
off and on, with one warm-up and three measured repetitions. Do not interact
with the viewport during a run.

`markdown-replay` JSON lines contain per-run UI/raster frame timings and frames
where either stage exceeded the display refresh-rate budget. The
`markdown-replay-summary` lines report min/median/max over the three measured
runs. Empty timing samples are not treated as zero-cost frames. Record the
source revision/diff, Flutter version, device/OS, refresh policy and APK hash
alongside the output. Use the same device and conditions for both revisions.

For CPU attribution, capture a separate DevTools CPU profile over the
`markdown-replay` timeline intervals. Inspect `_parseMarkdown`, Markdown widget
building, and render-object layout separately. CPU sampling/debug parse logging
must not be enabled in the clean frame-timing runs. This harness isolates the
timeline cost; it does not measure the provider, Rust runtime, or full-page chrome.

## Baseline preparation

Use an isolated checkout of `b2d960f05032db409f40ec278ca324d14d86d97e`.
Copy this entrypoint and `lib/chat/live_message_projection.dart` into that
checkout for diagnostics only. In the copied entrypoint:

- Replace `_live.publish();` with `setState(() {});` to reproduce the original
  parent-driven update boundary.
- Replace `live: _live,` with `liveText: _live.text, liveReasoning: _live.reasoning,
  liveToolName: _live.toolName, liveToolState: _live.toolState,
  liveError: _live.error,` to use the baseline timeline signature.
- Keep fixtures, settings, history, cadence, viewport and scrolling identical.

Do not merge these diagnostic adaptations into production.

## Evidence from this change

A temporary copy of flutter_markdown_plus 1.0.12 was instrumented directly at
`_MarkdownWidgetState._parseMarkdown`. It logged only input length. The current
shared dependency cache and shipping app contain no such instrumentation.
The identical short lifecycle fixture was run against baseline source and the
modified source using Flutter's host widget runner:

| During three text-delta flushes | Baseline | Modified |
| --- | ---: | ---: |
| ChatPage rebuilds | 3 | 0 |
| Historical MessageBubble rebuilds | 3 | 0 |
| Live MessageBubble rebuilds | 3 | 3 |
| Historical Markdown parses | 0 | 0 |
| Live Markdown parses | 3 | 3 |

The measured interval excludes initial mounting and terminal rendering. Input
lengths were 9, 14 and 19; the historical input length was 22. Thus the result
proves update isolation, not faster parsing. In particular, the original
stylesheet's value equality already prevented historical reparsing here.

No Android device was connected during implementation. Device profile timings,
CPU samples, and before/after timing medians remain unmeasured; host widget
results are not HyperOS acceptance. The replay's streaming/cancellation behavior
and long fixtures are covered by host tests.
