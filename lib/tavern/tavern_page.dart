import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/src/rust/tavern.dart';
import 'package:kevera_next/tavern/message_html_worker.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

/// What a save barrier may conclude about queued Web writes.
enum TavernBridgeState {
  /// No bootstrap answer and no disconnect notice: no script has ever run.
  idle,

  /// The Web runtime answered bootstrap, so the bridge can flush for it.
  ready,

  /// The bridge went away before the Web runtime answered bootstrap. Scripts
  /// never ran, so there is nothing this page could have failed to save.
  lostBeforeStart,

  /// The bridge went away after a Web runtime had started. Queued script writes
  /// may be unconfirmed, so a barrier must fail instead of reporting success.
  lost;

  /// The state these page flags describe.
  static TavernBridgeState of({
    required bool bootstrapped,
    required bool disconnected,
    required bool runtimeStarted,
  }) {
    if (!disconnected) {
      return bootstrapped ? TavernBridgeState.ready : TavernBridgeState.idle;
    }
    return runtimeStarted
        ? TavernBridgeState.lost
        : TavernBridgeState.lostBeforeStart;
  }

  /// Whether this state may report a successful save barrier.
  bool get barrierProvesPersistence => this != TavernBridgeState.lost;
}

/// A rendering/transport boundary. All reads and writes go to the existing Core.
class TavernPage extends StatefulWidget {
  const TavernPage({
    required this.core,
    required this.conversation,
    required this.onDismiss,
    required this.onMessagesChanged,
    required this.onTriggerStarted,
    required this.onError,
    required this.onDiscard,
    this.helperVisible = true,
    this.onDisplayEnabled,
    this.onMessageDetails,
    super.key,
  });

  final KeveraCore core;
  final ConversationView conversation;
  final VoidCallback onDismiss;
  final VoidCallback onMessagesChanged;
  final VoidCallback onTriggerStarted;
  final ValueChanged<String> onError;
  final VoidCallback onDiscard;
  final bool helperVisible;
  final ValueChanged<bool>? onDisplayEnabled;
  final ValueChanged<String>? onMessageDetails;

  @override
  TavernPageState createState() => TavernPageState();
}

class TavernPageState extends State<TavernPage> {
  MethodChannel? _channel;
  String? _error;
  bool _closing = false;
  bool _bootstrapped = false;
  // The native bridge is gone. A runtime that had answered bootstrap may still
  // hold queued script writes, so the save barrier must not report success for
  // it; a bridge that never became ready has nothing to save.
  bool _disconnected = false;
  bool _runtimeStarted = false;
  bool _flushFailed = false;
  final Set<String> _boundGenerations = {};
  final Set<String> _preparingGenerations = {};
  final Map<String, String> _generationRunIds = {};
  // Native `/trigger` sessions waiting for the Web prompt callback. They are
  // cancelled through the native generation API, not the helper stop API.
  final Set<String> _preparingTriggers = {};
  final Set<String> _outputGenerations = {};
  final _messageHtml = MessageHtmlWorker();
  Map<String, String> _presentation = {};
  String? _locale;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final locale = context.l10n.localeName.replaceAll('_', '-');
    if (_locale != locale) {
      _locale = locale;
      _notifyDisplay({'locale_changed': true});
    }
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final scale = MediaQuery.textScalerOf(context);
    String cssColor(Color color) =>
        '#${color.toARGB32().toRadixString(16).padLeft(8, '0').substring(2)}';
    final presentation = <String, String>{
      '--ke-page': cssColor(colors.page),
      '--ke-text': cssColor(colors.textPrimary),
      '--ke-secondary': cssColor(colors.textSecondary),
      '--ke-bubble': cssColor(colors.userBubble),
      '--ke-accent': cssColor(colors.accent),
      '--ke-surface': cssColor(colors.surface),
      '--ke-scheme': colors.isDark ? 'dark' : 'light',
      '--ke-body-size': '${scale.scale(16)}px',
      '--ke-caption-size':
          '${scale.scale(tokens.typography.caption.fontSize!)}px',
      '--ke-code-size': '${scale.scale(tokens.typography.code.fontSize!)}px',
      '--ke-gap': '${tokens.spacing.md}px',
      '--ke-inset': '${tokens.spacing.lg}px',
      '--ke-small-gap': '${tokens.spacing.xs}px',
      '--ke-radius': '${tokens.radii.card}px',
      '--ke-tail-radius': '${tokens.radii.xs}px',
    };
    if (!mapEquals(_presentation, presentation)) {
      _presentation = presentation;
      _notifyDisplay({'presentation': presentation});
    }
  }

  @override
  void didUpdateWidget(covariant TavernPage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.helperVisible != widget.helperVisible) {
      _notifyDisplay({'helper_visible': widget.helperVisible});
    }
  }

  void _notifyDisplay(Map<String, dynamic> display) {
    final channel = _channel;
    if (channel == null || !_bootstrapped) return;
    unawaited(
      channel
          .invokeMethod<void>('notify', jsonEncode({'display': display}))
          .catchError((Object error) {
            if (mounted) {
              setState(() => _error = context.l10n.tavernEngineFailed);
            }
          }),
    );
  }

  Future<void> _created(int id) async {
    final channel = MethodChannel('kevera/tavern/$id');
    _channel = channel;
    channel.setMethodCallHandler(_request);
    try {
      await channel.invokeMethod<void>('start');
    } on Object {
      if (mounted) setState(() => _error = context.l10n.tavernEngineFailed);
    }
  }

  Future<Object?> _request(MethodCall call) async {
    if (call.method == 'navigationBlocked') {
      if (mounted) setState(() => _error = context.l10n.tavernUnsupported);
      return null;
    }
    if (call.method == 'disconnected') {
      _bootstrapped = false;
      _disconnected = true;
      _cancelWebDependent();
      if (mounted) setState(() => _error = context.l10n.tavernEngineFailed);
      return null;
    }
    if (call.method != 'request') throw MissingPluginException();
    final l10n = context.l10n;
    try {
      final request =
          jsonDecode(call.arguments as String) as Map<String, dynamic>;
      final args = request['args'] as Map<String, dynamic>;
      switch (request['method']) {
        case 'renderMarkdown':
          // Preset templates parse every message body; keep that off the
          // isolate that drives frames and awaits Core.
          return jsonEncode({
            'blocks': await _messageHtml.render(args['text'] as String),
          });
        case 'displayEnabled':
          widget.onDisplayEnabled?.call(args['enabled'] == true);
          return '{}';
        case 'messageDetails':
          widget.onMessageDetails?.call(args['id'] as String);
          return '{}';
        case 'output':
          return await widget.core.tavernOutputCommand(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            commandJson: jsonEncode(args['command']),
          );
        case 'completePrompt':
          await widget.core.completeTavernPrompt(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            generationId: args['generation_id'] as String,
            requestId: args['request_id'] as String,
            dataJson: jsonEncode(args['data']),
          );
          return jsonEncode({});
        case 'prepareInput':
          return await widget.core.prepareTavernInput(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            planJson: jsonEncode(args['plan']),
          );
        case 'worldbook':
          return await widget.core.tavernWorldbookCommand(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            commandJson: jsonEncode(args['command']),
          );
        case 'historyContext':
          return await widget.core.loadTavernHistoryContext(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            userInput: args['user_input'] as String,
            orderedPromptsJson: jsonEncode(args['ordered_prompts']),
            preparationJson: jsonEncode(args['preparation'] ?? {}),
          );
        case 'replaceRegexes':
          return await widget.core.replaceTavernRegexes(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            changesJson: jsonEncode(args['changes']),
          );
        case 'replaceScripts':
          return await widget.core.replaceTavernScripts(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            changesJson: jsonEncode(args['change']),
          );
        case 'saveChat':
          return await widget.core.saveTavernSwipeVariables(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            expectedTranscript: args['expected_transcript'] as String,
            changesJson: jsonEncode(args['changes']),
          );
        case 'replaceHostSettings':
          return await widget.core.replaceTavernHostSettings(
            epoch: args['epoch'] as String,
            expectedRevision: args['expected_revision'] as String,
            settingsJson: args['settings_json'] as String,
          );
        case 'bootstrap':
          final snapshot = jsonDecode(
            await widget.core.loadTavernSnapshot(
              conversationId: widget.conversation.id,
            ),
          ) as Map<String, dynamic>;
          snapshot['helper_visible'] = widget.helperVisible;
          snapshot['presentation'] = _presentation;
          snapshot['locale'] = l10n.localeName.replaceAll('_', '-');
          snapshot['labels'] = {
            'messageDetails': l10n.messageDetails,
            'generating': l10n.generationGenerating,
            'scriptSettings': l10n.tavernScriptSettings,
            'worldbooks': l10n.tavernWorldbooks,
            'worldbookEntryName': l10n.tavernWorldbookEntryName,
            'enabled': l10n.enabled,
            'newWorldbook': l10n.tavernNewWorldbook,
            'newWorldbookEntry': l10n.tavernNewWorldbookEntry,
            'worldbookName': l10n.tavernWorldbookName,
            'worldbookContent': l10n.tavernWorldbookContent,
            'bindChatWorldbook': l10n.tavernBindChatWorldbook,
            'delete': l10n.delete,
            'regexes': l10n.tavernRegexes,
            'globalRegexes': l10n.tavernGlobalRegexes,
            'unnamedRegex': l10n.tavernUnnamedRegex,
            'noFrontend': l10n.tavernNoFrontend,
            'scripts': l10n.tavernScripts,
            'global': l10n.tavernGlobalScripts,
            'preset': l10n.preset,
            'character': l10n.character,
            'newScript': l10n.tavernNewScript,
            'scriptName': l10n.tavernScriptName,
            'scriptSource': l10n.tavernScriptSource,
            'edit': l10n.edit,
            'save': l10n.save,
            'cancel': l10n.cancel,
          };
          _bootstrapped = true;
          _runtimeStarted = true;
          return jsonEncode(snapshot);
        case 'reportError':
          final message = args['message'] as String;
          widget.onError(message);
          return '{}';
        case 'setMessages':
          final saved = await widget.core.applyTavernMessages(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            expectedTranscript: args['expected_transcript'] as String,
            changesJson: jsonEncode(args['changes']),
          );
          widget.onMessagesChanged();
          return saved;
        case 'createMessages':
          final saved = await widget.core.createTavernMessages(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            expectedTranscript: args['expected_transcript'] as String,
            messagesJson: jsonEncode(args['messages']),
          );
          widget.onMessagesChanged();
          return saved;
        case 'replaceVariables':
          final value = args['expected'] as Map<String, dynamic>;
          final scope = value['scope'] as Map<String, dynamic>;
          final target = switch (scope['type']) {
            'global' => const TavernVariableScope.global(),
            'preset' => const TavernVariableScope.preset(),
            'character' => const TavernVariableScope.character(),
            'chat' => const TavernVariableScope.chat(),
            'message' => TavernVariableScope.message(
              messageId: scope['message_id'] as String,
            ),
            _ => throw const FormatException(),
          };
          final result = await widget.core.replaceTavernVariables(
            conversationId: widget.conversation.id,
            expected: TavernVariableVersion(
              scope: target,
              owner: value['owner'] as String,
              revision: value['revision'] as String,
              epoch: value['epoch'] as String,
            ),
            variablesJson: args['variables_json'] as String,
          );
          return jsonEncode(_snapshot(result));
        case 'trigger':
          final ready = Completer<Map<String, dynamic>>();
          final triggerId = args['trigger_id'] as String;
          unawaited(() async {
            Map<String, dynamic>? receipt;
            // Set only while Core waits for the Web prompt callback.
            String? webWaitId;
            try {
              await for (final serialized in widget.core.runTavernTrigger(
                conversationId: widget.conversation.id,
                epoch: args['epoch'] as String,
                historyPlanJson: jsonEncode(args['history_plan']),
              )) {
                final event = jsonDecode(serialized) as Map<String, dynamic>;
                final generationId = event['generation_id'] as String?;
                if (event['type'] == 'history_prepared') {
                  ready.complete(event);
                } else if (event['type'] == 'prompt') {
                  // The Web generate_after_data listeners own this wait, so the
                  // event must reach the host that triggered the generation.
                  if (generationId == null ||
                      !mounted ||
                      !_bootstrapped ||
                      _channel == null) {
                    if (generationId != null) {
                      unawaited(
                        widget.core.cancelGeneration(
                          generationId: generationId,
                        ),
                      );
                    }
                  } else {
                    webWaitId = generationId;
                    _preparingTriggers.add(generationId);
                    _notify({...event, 'trigger_id': triggerId});
                  }
                } else if (event['type'] == 'started') {
                  _releaseTriggerWait(generationId);
                  if (mounted) widget.onTriggerStarted();
                } else if (event['type'] == 'completed') {
                  _releaseTriggerWait(generationId);
                  receipt = event;
                } else if (event['type'] == 'failed') {
                  // Bridge-level errors have no generation ID, but this stream
                  // may already have registered its prompt wait above.
                  _releaseTriggerWait(generationId ?? webWaitId);
                  receipt ??= {
                    ...event,
                    'message': coreErrorCodeMessage(
                      l10n,
                      event['code'] as String,
                    ),
                  };
                }
              }
              _releaseTriggerWait(webWaitId);
              receipt ??= {
                'code': 'generation_interrupted',
                'message': coreErrorCodeMessage(l10n, 'generation_interrupted'),
              };
              if (!ready.isCompleted) {
                ready.completeError(
                  PlatformException(
                    code: receipt['code'] as String,
                    message: receipt['message'] as String?,
                  ),
                );
              } else {
                if (mounted) widget.onMessagesChanged();
                _notify({
                  ...receipt,
                  'type': 'trigger_result',
                  'trigger_id': args['trigger_id'],
                });
              }
            } catch (error, stack) {
              _releaseTriggerWait(webWaitId);
              if (!ready.isCompleted) {
                ready.completeError(error, stack);
              } else {
                _notify({
                  'type': 'trigger_result',
                  'trigger_id': args['trigger_id'],
                  'code': 'generation_interrupted',
                  'message': coreErrorCodeMessage(
                    l10n,
                    'generation_interrupted',
                  ),
                });
              }
            }
          }());
          return jsonEncode(await ready.future);
        case 'cancelTrigger':
          // A native trigger generation parked on the Web prompt callback is
          // released by cancelling it, not by the helper stop API.
          return jsonEncode({
            'cancelled': await widget.core.cancelGeneration(
              generationId: args['generation_id'] as String,
            ),
          });
        case 'generate':
          final id = args['generation_id'] as String;
          final runId = args['run_id'] as String;
          _generationRunIds[id] = runId;
          _preparingGenerations.add(id);
          if (args['output_hook'] == true) _outputGenerations.add(id);
          final ready = Completer<Map<String, dynamic>>();
          var terminalReceived = false;
          final stream = widget.core.runTavernGeneration(
            conversationId: widget.conversation.id,
            epoch: args['epoch'] as String,
            optionsJson: jsonEncode({
              'generation_id': id,
              'run_id': runId,
              'user_input': args['user_input'] as String,
              if (args.containsKey('ordered_prompts'))
                'ordered_prompts': args['ordered_prompts'],
              if (args['input_prepared'] == true) 'input_prepared': true,
              if (args.containsKey('preparation'))
                'preparation': args['preparation'],
              if (args.containsKey('history_plan'))
                'history_plan': args['history_plan'],
              'prompt_hook': true,
              'output_hook': args['output_hook'] ?? false,
            }),
          );
          // Streaming tasks depend on this realm through their final output
          // receipt. The subscription ends at the persisted terminal event.
          stream.listen(
            (raw) {
              if (_generationRunIds[id] != runId) return;
              final event = jsonDecode(raw) as Map<String, dynamic>;
              if (event['type'] == 'failed') {
                terminalReceived = true;
                _finished(id, runId);
                final code = event['code'] as String;
                final message = coreErrorMessage(
                  l10n,
                  CoreError(
                    code: code,
                    kind: CoreErrorKind.values.byName(event['kind'] as String),
                    debugContext: '',
                  ),
                );
                if (!ready.isCompleted) {
                  ready.completeError(
                    PlatformException(code: code, message: message),
                  );
                }
                _notify({...event, 'generation_id': id, 'message': message});
                return;
              }
              if ((event['type'] == 'prompt' ||
                      event['type'] == 'output_finished' ||
                      event['type'] == 'history_prepared') &&
                  (!mounted || !_bootstrapped)) {
                unawaited(
                  widget.core.stopTavernGeneration(
                    conversationId: widget.conversation.id,
                    generationId: id,
                    runId: runId,
                  ),
                );
                return;
              }
              if (event['type'] == 'started') _preparingGenerations.remove(id);
              if (event['type'] == 'started' ||
                  event['type'] == 'prompt' ||
                  event['type'] == 'history_prepared') {
                if (mounted && args['should_silence'] != true) {
                  setState(() => _boundGenerations.add(id));
                }
                if (!ready.isCompleted) {
                  ready.complete({
                    'accepted': true,
                    if (event['type'] == 'history_prepared')
                      'variables': event['variables'],
                  });
                }
              }
              if (event['type'] == 'completed') {
                terminalReceived = true;
                _finished(id, runId);
              }
              _notify(event);
            },
            onError: (Object error) {
              terminalReceived = true;
              if (_generationRunIds[id] != runId) return;
              _finished(id, runId);
              if (!ready.isCompleted) ready.completeError(error);
              _notify({
                'type': 'failed',
                'generation_id': id,
                'code': error is CoreError ? error.code : 'internal_error',
                'message': coreErrorMessage(l10n, error),
              });
            },
            onDone: () {
              if (_generationRunIds[id] != runId) return;
              _finished(id, runId);
              if (!terminalReceived) {
                if (!ready.isCompleted) {
                  ready.completeError(
                    PlatformException(
                      code: 'protocol_error',
                      message: l10n.errorProtocol,
                    ),
                  );
                }
                _notify({
                  'type': 'failed',
                  'generation_id': id,
                  'code': 'protocol_error',
                  'message': l10n.errorProtocol,
                });
              }
            },
          );
          return jsonEncode(await ready.future);
        case 'stopGeneration':
          return jsonEncode({
            'stopped': await widget.core.stopTavernGeneration(
              conversationId: widget.conversation.id,
              generationId: args['generation_id'] as String,
              runId: args['run_id'] as String,
            ),
          });
        default:
          throw PlatformException(
            code: 'tavern_unsupported',
            message: l10n.tavernUnsupported,
          );
      }
    } on CoreError catch (error) {
      throw PlatformException(
        code: error.code,
        message: coreErrorMessage(l10n, error),
      );
    } on FormatException {
      throw PlatformException(
        code: 'invalid_input',
        message: l10n.errorInvalidInput,
      );
    } on TypeError {
      throw PlatformException(
        code: 'invalid_input',
        message: l10n.errorInvalidInput,
      );
    }
  }

  void _releaseTriggerWait(String? generationId) {
    if (generationId != null) _preparingTriggers.remove(generationId);
  }

  void _finished(String id, String runId) {
    if (_generationRunIds[id] != runId) return;
    _generationRunIds.remove(id);
    _outputGenerations.remove(id);
    _preparingGenerations.remove(id);
    if (mounted) setState(() => _boundGenerations.remove(id));
  }

  void _notify(Map<String, dynamic> event) {
    final channel = _channel;
    if (channel == null) return;
    unawaited(
      channel
          .invokeMethod<void>('notify', jsonEncode({'event': event}))
          .catchError((Object error) {
            _cancelWebDependent();
            if (mounted) {
              setState(() => _error = context.l10n.tavernEngineFailed);
            }
          }),
    );
  }

  Map<String, Object> _snapshot(TavernVariableSnapshot snapshot) => {
    'variables_json': snapshot.variablesJson,
    'version': {
      'owner': snapshot.version.owner,
      'revision': snapshot.version.revision,
      'epoch': snapshot.version.epoch,
      'scope': switch (snapshot.version.scope) {
        TavernVariableScope_Global() => {'type': 'global'},
        TavernVariableScope_Preset() => {'type': 'preset'},
        TavernVariableScope_Character() => {'type': 'character'},
        TavernVariableScope_Chat() => {'type': 'chat'},
        TavernVariableScope_Message(:final messageId) => {
          'type': 'message',
          'message_id': messageId,
        },
      },
    },
  };

  Future<bool> _barrier(String operation) async {
    // A gone bridge cannot answer a flush. "Never started" and "started, then
    // lost" are different states: only the latter can hold writes this page
    // cannot confirm, and only it must fail rather than report a success.
    if (!TavernBridgeState.of(
      bootstrapped: _bootstrapped,
      disconnected: _disconnected,
      runtimeStarted: _runtimeStarted,
    ).barrierProvesPersistence) {
      return _failFlush();
    }
    if (!_bootstrapped) return true;
    try {
      await _channel
          ?.invokeMethod<void>(operation)
          .timeout(const Duration(seconds: 10));
      return true;
    } on Object {
      return _failFlush();
    }
  }

  bool _failFlush() {
    if (mounted) {
      setState(() {
        _error = context.l10n.tavernFlushFailed;
        _flushFailed = true;
      });
      widget.onError(context.l10n.tavernFlushFailed);
    }
    return false;
  }

  Future<bool> closeRuntime() => _barrier('flush');
  Future<bool> checkpoint() => _barrier('checkpoint');
  Future<void> refreshNative() async {
    await _barrier('refresh');
  }

  Future<void> _stopBound() async {
    final channel = _channel;
    if (channel == null || !_bootstrapped || _disconnected) return;
    try {
      await channel
          .invokeMethod<void>('stopBound')
          .timeout(const Duration(seconds: 10));
    } on Object {
      if (mounted) setState(() => _error = context.l10n.tavernEngineFailed);
    }
  }

  Future<void> _close() async {
    if (_closing) return;
    _closing = true;
    try {
      if (await checkpoint() && mounted) {
        try {
          await _channel?.invokeMethod<void>('dismissPrompts');
        } on Object {
          _failFlush();
          return;
        }
        if (mounted) widget.onDismiss();
      }
    } finally {
      _closing = false;
    }
  }

  @override
  void dispose() {
    _cancelWebDependent();
    unawaited(_messageHtml.dispose());
    _channel?.setMethodCallHandler(null);
    _channel = null;
    super.dispose();
  }

  void _cancelWebDependent() {
    for (final id in {..._preparingGenerations, ..._outputGenerations}) {
      final runId = _generationRunIds[id];
      if (runId == null) continue;
      unawaited(
        widget.core.stopTavernGeneration(
          conversationId: widget.conversation.id,
          generationId: id,
          runId: runId,
        ),
      );
    }
    for (final id in _preparingTriggers) {
      unawaited(widget.core.cancelGeneration(generationId: id));
    }
    _preparingTriggers.clear();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: widget.helperVisible
        ? KeAppBar(
            // The panel is embedded in the chat page rather than pushed as its own
            // route, so the leading action closes the panel instead of popping.
            leading: KeIconButton(
              icon: Icons.chevron_left,
              size: 24,
              tooltip: MaterialLocalizations.of(context).backButtonTooltip,
              onPressed: _close,
            ),
            title: context.l10n.tavernHelper,
            actions: [
              if (_bootstrapped &&
                  !_disconnected &&
                  _boundGenerations.isNotEmpty)
                KeButton(
                  role: KeButtonRole.plain,
                  label: context.l10n.stop,
                  onPressed: _stopBound,
                ),
            ],
          )
        : null,
    body: Column(
      children: [
        if (_error != null)
          Padding(padding: const EdgeInsets.all(16), child: Text(_error!)),
        if (_flushFailed)
          KeButton(
            role: KeButtonRole.plain,
            label: context.l10n.tavernCloseUnsaved,
            onPressed: widget.onDiscard,
          ),
        Expanded(
          child: SafeArea(
            top: false,
            // Gecko renders into a SurfaceView; compose it in the Android hierarchy
            // so browser frames do not depend on Flutter repainting a texture.
            child: PlatformViewLink(
              viewType: 'kevera/tavern',
              surfaceFactory: (context, controller) => AndroidViewSurface(
                controller: controller as AndroidViewController,
                gestureRecognizers:
                    const <Factory<OneSequenceGestureRecognizer>>{},
                hitTestBehavior: PlatformViewHitTestBehavior.opaque,
              ),
              onCreatePlatformView: (params) {
                final controller =
                    PlatformViewsService.initExpensiveAndroidView(
                      id: params.id,
                      viewType: params.viewType,
                      layoutDirection: Directionality.of(context),
                      onFocus: () => params.onFocusChanged(true),
                    );
                controller.addOnPlatformViewCreatedListener(
                  params.onPlatformViewCreated,
                );
                controller.addOnPlatformViewCreatedListener(_created);
                unawaited(controller.create());
                return controller;
              },
            ),
          ),
        ),
      ],
    ),
  );
}
