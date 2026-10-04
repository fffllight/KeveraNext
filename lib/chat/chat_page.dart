import 'dart:async';
import 'dart:io' show Platform;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:image_picker/image_picker.dart';
import 'package:kevera_next/chat/chat_composer.dart';
import 'package:kevera_next/chat/chat_generation_monitor.dart';
import 'package:kevera_next/chat/chat_model_tasks.dart';
import 'package:kevera_next/chat/chat_timeline.dart';
import 'package:kevera_next/chat/conversation_export_dialog.dart';
import 'package:kevera_next/chat/frame_event_coalescer.dart';
import 'package:kevera_next/chat/live_message_projection.dart';
import 'package:kevera_next/chat/message_bubble.dart';
import 'package:kevera_next/chat/message_text_editor_page.dart';
import 'package:kevera_next/chat/swipe_variant_info.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/chat/widgets/chat_suggestion_chips.dart';
import 'package:kevera_next/chat/widgets/model_quick_switch_sheet.dart';
import 'package:kevera_next/chat/widgets/prompt_context_quick_switch_sheet.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/rp/conversation_profile_dialog.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/scene_state/scene_state_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/generation.dart';
import 'package:kevera_next/src/rust/api/provider_profiles.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/tavern/tavern_page.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class ChatPage extends StatefulWidget {
  const ChatPage({
    required this.core,
    required this.credentialStore,
    this.initialConversationId,
    this.initialMessageId,
    super.key,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;
  final String? initialConversationId;
  final String? initialMessageId;

  @override
  State<ChatPage> createState() => _ChatPageState();
}

class _ChatPageState extends State<ChatPage> with WidgetsBindingObserver {
  final _tavernKey = GlobalKey<TavernPageState>();
  bool _tavernVisible = false;
  bool _tavernDisplayEnabled = false;
  bool _leaving = false;
  bool _allowPop = false;
  // The composer's own PopScope consumes back while its actions menu is open, so
  // leaving the chat must wait for the next back gesture.
  bool _composerMenuOpen = false;
  final _composer = TextEditingController();
  final _composerFocus = FocusNode();
  final _scrollController = ScrollController();

  late final FrameEventCoalescer<GenerationWatchUpdate> _eventCoalescer;
  StreamSubscription<GenerationWatchUpdate>? _generationSubscription;
  String? _watchId;
  int _watchEpoch = 0;
  bool _watchStarting = false;
  bool _routeVisible = true;
  bool _waitingForFrame = false;
  AppLifecycleState? _appLifecycle = WidgetsBinding.instance.lifecycleState;

  bool get _canWatch =>
      mounted &&
      !_loading &&
      _routeVisible &&
      (_appLifecycle == null || _appLifecycle == AppLifecycleState.resumed);
  BigInt _watchRevision = BigInt.from(-1);
  ChatGenerationMonitor? _generationMonitor;
  ChatGenerationMonitor? _ownedGenerationMonitor;
  ChatSubmission? _handledSubmission;
  ChatSubmission? get _submission =>
      _generationMonitor?.submissionFor(_conversation?.id);
  ChatSubmission? get _pendingSubmission =>
      _submission?.pending == true ? _submission : null;
  String? _availableDraftId;
  String _draftProjection = '';
  List<MessageView> _messages = const [];
  ConversationView? _conversation;
  int _characterRequestVersion = 0;
  String? _characterName;
  String? _characterAssetId;
  String? _generationId;
  String? _displayedGenerationId;
  String? _assistantMessageId;
  final _live = LiveMessageProjection();
  bool _isNearBottom = true;
  bool _isNearTop = true;
  bool _impersonating = false;
  Map<String, SwipeVariantInfo> _swipeInfo = const {};
  final List<String> _pendingImagePaths = [];
  String? _editingMessageId;
  List<RetainedAsset> _retainedAssets = [];
  bool _loading = true;
  bool _coreGenerating = false;
  bool _awaitingAcceptedSnapshot = false;
  bool get _generating =>
      _pendingSubmission != null ||
      _awaitingAcceptedSnapshot ||
      _coreGenerating;
  int _projectionEpoch = 0;
  int _reloadRevision = 0;
  int _sceneStateRefreshEpoch = 0;
  bool _showSceneStateChanges = false;
  final _messageAnchorKey = GlobalKey();
  bool _showInitialMessage = true;

  bool get _hasMessageAnchor =>
      _showInitialMessage &&
      widget.initialMessageId != null &&
      _messages.any((message) => message.id == widget.initialMessageId);
  String? _highlightedMessageId;
  String? _selectedMessageId;
  List<ProviderProfileView> _providerProfiles = const [];
  ProviderProfileView? _activeProfile;
  double _lastBottomInset = 0.0;
  double _topOverlayHeight = 64;
  double _bottomOverlayHeight = 80;

  /// Offset the timeline had when the tavern frontends took over the display.
  double? _timelineOffset;
  bool _initialLoadStarted = false;

  void _overlayResized({double? top, double? bottom}) {
    if (!mounted) return;
    final followBottom = _isNearBottom;
    setState(() {
      if (top != null) _topOverlayHeight = top;
      if (bottom != null) _bottomOverlayHeight = bottom;
    });
    if (followBottom) _scrollAfterLayout();
  }

  ChatModelTasks? get _modelTasks =>
      _generationMonitor?.tasksFor(_conversation?.id);
  int _completedTaskRevision = 0;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _scrollController.addListener(_onScroll);
    _eventCoalescer = FrameEventCoalescer<GenerationWatchUpdate>(
      onFlush: _applyWatchUpdates,
      onOverflow: _recoverWatchOnFrame,
      isUrgent: (update) =>
          update is! GenerationWatchUpdate_Event ||
          (update.event is! GenerationEvent_TextDelta &&
              update.event is! GenerationEvent_ReasoningDelta &&
              update.event is! GenerationEvent_UsageUpdated),
    );
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_initialLoadStarted) {
      _initialLoadStarted = true;
      unawaited(_loadInitialConversation());
    }
    _routeVisible =
        (ModalRoute.isCurrentOf(context) ?? true) &&
        TickerMode.valuesOf(context).enabled;
    _syncWatch();
    final monitor =
        ChatGenerationScope.of(context) ??
        (_ownedGenerationMonitor ??= ChatGenerationMonitor(
          core: widget.core,
          credentials: widget.credentialStore,
        ));
    if (monitor != _generationMonitor) {
      _generationMonitor?.removeListener(_backgroundTasksChanged);
      _generationMonitor = monitor;
      _completedTaskRevision = monitor.completedTaskRevision;
      monitor.addListener(_backgroundTasksChanged);
    }
  }

  void _backgroundTasksChanged() {
    _syncSubmission();
    final revision = _generationMonitor?.completedTaskRevision ?? 0;
    if (revision == _completedTaskRevision) return;
    _completedTaskRevision = revision;
    final conversation = _conversation;
    if (!mounted ||
        conversation == null ||
        _generationMonitor?.tasksFor(conversation.id)?.busy != false) {
      return;
    }
    unawaited(_refreshBackgroundResults(conversation.id));
  }

  Future<void> _refreshBackgroundResults(String conversationId) async {
    final l10n = context.l10n;
    final epoch = _projectionEpoch;
    await _reloadMessages(projectionEpoch: epoch);
    try {
      final conversations = await widget.core.listConversations();
      if (!mounted ||
          epoch != _projectionEpoch ||
          _conversation?.id != conversationId) {
        return;
      }
      setState(() {
        _conversation =
            conversations.where((c) => c.id == conversationId).firstOrNull ??
            _conversation;
        _sceneStateRefreshEpoch++;
      });
    } on Object {
      _showError(l10n.refreshModelTasksFailed);
    }
  }

  @override
  void didChangeMetrics() {
    super.didChangeMetrics();
    final views = WidgetsBinding.instance.platformDispatcher.views;
    if (views.isNotEmpty) {
      final bottomInset = views.first.viewInsets.bottom;
      if (bottomInset > _lastBottomInset && _isNearBottom) {
        _scrollAfterLayout();
      }
      _lastBottomInset = bottomInset;
    }
  }

  void _onScroll() {
    if (!_scrollController.hasClients) return;
    final position = _scrollController.position;
    final distance = _hasMessageAnchor
        ? position.extentAfter
        : position.extentBefore;
    final isNear = distance <= 100.0;
    final isNearTop =
        (_hasMessageAnchor ? position.extentBefore : position.extentAfter) <=
        100.0;
    if (isNear != _isNearBottom || isNearTop != _isNearTop) {
      setState(() {
        _isNearBottom = isNear;
        _isNearTop = isNearTop;
      });
    }
  }

  @override
  void dispose() {
    _generationMonitor?.removeListener(_backgroundTasksChanged);
    _ownedGenerationMonitor?.dispose();
    WidgetsBinding.instance.removeObserver(this);
    _scrollController.removeListener(_onScroll);
    _stopWatch();
    _eventCoalescer.dispose();
    _live.dispose();
    _composer.dispose();
    _composerFocus.dispose();
    _scrollController.dispose();
    super.dispose();
  }

  Future<void> _leaveChat({bool discard = false}) async {
    if (_leaving) return;
    _leaving = true;
    try {
      if (_tavernVisible && !discard) {
        if (await _tavernKey.currentState?.checkpoint() != false && mounted) {
          setState(() => _tavernVisible = false);
        }
        return;
      }
      if (!discard && await _tavernKey.currentState?.closeRuntime() == false) {
        if (mounted) setState(() => _tavernVisible = true);
        return;
      }
      if (!mounted) return;
      setState(() => _allowPop = true);
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) Navigator.of(context).pop();
      });
    } finally {
      _leaving = false;
    }
  }

  Future<void> _loadInitialConversation() async {
    final l10n = context.l10n;
    final projectionEpoch = _projectionEpoch;
    try {
      var conversations = await widget.core.listConversations();
      if (conversations.isEmpty) {
        await widget.core.createConversation(
          title: l10n.newChat,
          autoTitle: true,
        );
        conversations = await widget.core.listConversations();
      }
      if (!mounted || projectionEpoch != _projectionEpoch) {
        return;
      }
      final initialId = widget.initialConversationId;
      final conversation = initialId != null
          ? conversations.firstWhere(
              (c) => c.id == initialId,
              orElse: () => conversations.first,
            )
          : conversations.first;
      final messages = await widget.core.loadMessages(
        conversationId: conversation.id,
      );
      final swipeInfo = await _loadSwipeInfo(conversation.id);
      String? characterName;
      String? characterAssetId;
      if (conversation.characterId != null) {
        try {
          final char = await widget.core.getCharacter(
            id: conversation.characterId!,
          );
          characterName = char?.name;
          characterAssetId = char?.cardImageAssetId;
        } on Object catch (error, stack) {
          // The header falls back to the conversation title.
          ApplicationLogCapture.captureHandled('Chat character', error, stack);
        }
      }
      if (!mounted || projectionEpoch != _projectionEpoch) {
        return;
      }
      setState(() {
        _conversation = conversation;
        _characterName = characterName;
        _characterAssetId = characterAssetId;
        _messages = messages;
        _swipeInfo = swipeInfo;
        _live.inputTokens = null;
        _live.outputTokens = null;
        _live.totalTokens = null;
        if (widget.initialMessageId != null &&
            messages.any((m) => m.id == widget.initialMessageId)) {
          _isNearBottom = false;
          _highlightedMessageId = widget.initialMessageId;
          Timer(const Duration(seconds: 2), () {
            if (mounted && _highlightedMessageId == widget.initialMessageId) {
              setState(() => _highlightedMessageId = null);
            }
          });
        }
        _loading = false;
      });
      _syncSubmission();
      unawaited(_watchConversation());
      unawaited(_loadSceneStateSettings());
      _scrollAfterLayout();
      await _modelTasks?.load(conversation.id);
      await _loadProviderProfiles();
    } on Object {
      if (!mounted || projectionEpoch != _projectionEpoch) {
        return;
      }
      setState(() {
        _loading = false;
        _live.error = context.l10n.loadConversationsFailed;
      });
    }
  }

  Future<void> _pickImages() async {
    if (_generating || _loading) {
      return;
    }
    final l10n = context.l10n;
    try {
      final picker = ImagePicker();
      final images = await picker.pickMultiImage(limit: 8);
      if (images.isNotEmpty && mounted) {
        setState(() {
          for (final img in images) {
            if (!_pendingImagePaths.contains(img.path) &&
                _pendingImagePaths.length < 8) {
              _pendingImagePaths.add(img.path);
            }
          }
        });
      }
    } on Object catch (e, stack) {
      ApplicationLogCapture.captureHandled('Image selection', e, stack);
      _showError(l10n.selectImagesFailed);
    }
  }

  void _cancelEditing() {
    setState(() {
      _editingMessageId = null;
      _retainedAssets = [];
      _pendingImagePaths.clear();
      _composer.clear();
    });
  }

  void _startEditing(MessageView message) {
    if (_generating) {
      return;
    }
    if (message.role == MessageRoleView.assistant) {
      unawaited(_editAssistantMessage(message));
      return;
    }
    final retained = <RetainedAsset>[];
    var text = '';
    for (final part in message.parts) {
      if (part.kind == MessagePartKindView.text && part.text != null) {
        text = part.text!;
      } else if (part.kind == MessagePartKindView.image &&
          part.assetId != null &&
          part.reference != null) {
        retained.add(
          RetainedAsset(assetId: part.assetId!, displayPath: part.reference!),
        );
      }
    }
    setState(() {
      _editingMessageId = message.id;
      _retainedAssets = retained;
      _pendingImagePaths.clear();
      _composer.text = text;
    });
    _composerFocus.requestFocus();
  }

  Future<void> _editAssistantMessage(MessageView message) async {
    final conversation = _conversation;
    if (conversation == null ||
        message.status != MessageStatusView.complete ||
        await _tavernKey.currentState?.checkpoint() == false ||
        !mounted) {
      return;
    }
    if (_editingMessageId != null) _cancelEditing();
    // A continued reply stores each continuation as its own text part; the
    // continuation resumes mid-text, so the parts join without a separator.
    final text = message.parts
        .where((part) => part.kind == MessagePartKindView.text)
        .map((part) => part.text ?? '')
        .join();
    await Navigator.of(context).push<void>(
      MaterialPageRoute(
        builder: (pageContext) => MessageTextEditorPage(
          initialText: text,
          onSave: (newText) async {
            final l10n = pageContext.l10n;
            try {
              await widget.core.editAssistantMessage(
                conversationId: conversation.id,
                assistantMessageId: message.id,
                text: newText,
              );
            } on Object catch (error) {
              return error is CoreError
                  ? coreErrorMessage(l10n, error)
                  : l10n.saveEditFailed;
            }
            if (mounted) {
              unawaited(_reloadMessages(projectionEpoch: _projectionEpoch));
            }
            return null;
          },
        ),
      ),
    );
  }

  Future<bool> _checkToolActivity(
    String conversationId,
    String? fromMessageId,
  ) async {
    final impact = await widget.core.inspectMutationImpact(
      conversationId: conversationId,
      fromMessageId: fromMessageId,
    );
    return impact.hasToolActivity;
  }

  Future<bool> _confirmToolSideEffects(
    String conversationId,
    String? fromMessageId,
  ) async {
    final l10n = context.l10n;
    final bool hasActivity;
    try {
      hasActivity = await _checkToolActivity(conversationId, fromMessageId);
    } on Object catch (error) {
      _showError(
        error is CoreError
            ? coreErrorMessage(l10n, error)
            : l10n.verifyToolActivityFailed,
      );
      return false;
    }
    if (!hasActivity || !mounted) {
      return true;
    }
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => KeDialog(
        title: Text(context.l10n.externalToolsWarning),
        content: Text(context.l10n.externalToolsChangeWarning),
        actions: [
          KeButton(
            onPressed: () => Navigator.of(context).pop(false),
            role: KeButtonRole.plain,
            label: context.l10n.cancel,
          ),
          KeButton(
            onPressed: () => Navigator.of(context).pop(true),
            role: KeButtonRole.primary,
            label: context.l10n.proceed,
          ),
        ],
      ),
    );
    return confirmed == true;
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _appLifecycle = state;
    _syncWatch();
  }

  void _syncWatch() {
    if (_canWatch) {
      if (!_waitingForFrame) unawaited(_watchConversation());
    } else {
      _stopWatch();
    }
  }

  void _stopWatch() {
    ++_watchEpoch;
    ++_reloadRevision;
    _watchStarting = false;
    final id = _watchId;
    _watchId = null;
    final subscription = _generationSubscription;
    _generationSubscription = null;
    _eventCoalescer.clear();
    unawaited(subscription?.cancel());
    if (id != null) {
      unawaited(widget.core.unwatchGenerations(subscriptionId: id));
    }
  }

  void _recoverWatchOnFrame() {
    _stopWatch();
    _waitingForFrame = true;
    // No raw events cross the bridge until rendering resumes. The new watch
    // starts with Core's atomic snapshot, followed by newer revisions only.
    SchedulerBinding.instance.scheduleFrameCallback((_) {
      if (!mounted) return;
      _waitingForFrame = false;
      _syncWatch();
    });
  }

  Future<void> _watchConversation() async {
    if (!_canWatch || _watchStarting || _watchId != null) return;
    final epoch = ++_watchEpoch;
    _watchStarting = true;
    try {
      final id = await widget.core.createGenerationSubscription();
      if (!_canWatch || epoch != _watchEpoch) {
        await widget.core.unwatchGenerations(subscriptionId: id);
        return;
      }
      _watchId = id;
      _watchRevision = BigInt.from(-1);
      _generationSubscription = widget.core
          .watchGenerations(subscriptionId: id)
          .listen(
            (update) {
              if (_canWatch && epoch == _watchEpoch) {
                _eventCoalescer.add(update);
              }
            },
            onError: (Object error) {
              if (mounted && _canWatch && epoch == _watchEpoch) {
                _showError(context.l10n.observeGenerationFailed);
              }
            },
          );
    } on Object {
      if (mounted && _canWatch && epoch == _watchEpoch) {
        _stopWatch();
        _showError(context.l10n.observeGenerationFailed);
      }
    } finally {
      if (epoch == _watchEpoch) _watchStarting = false;
    }
  }

  void _applyWatchUpdates(List<GenerationWatchUpdate> updates) {
    if (!_canWatch) return;
    final pendingEvents = <GenerationEvent>[];
    void flushEvents() {
      if (pendingEvents.isEmpty) return;
      if (_impersonating) {
        final text = StringBuffer();
        for (final event in pendingEvents) {
          if (event is GenerationEvent_TextDelta) text.write(event.delta);
        }
        if (text.isNotEmpty) {
          _live.text += text.toString();
          _projectDraft(_live.text);
        }
      } else {
        _applyGenerationEvents(pendingEvents);
      }
      pendingEvents.clear();
    }

    for (final update in updates) {
      _generationMonitor?.observeSubmission(update);
      update.when(
        snapshot: (revision, generations) {
          if (revision <= _watchRevision) return;
          flushEvents();
          _watchRevision = revision;
          _awaitingAcceptedSnapshot = false;
          final matching =
              generations
                  .where((g) => g.conversationId == _conversation?.id)
                  .toList()
                ..sort((a, b) => b.revision.compareTo(a.revision));
          final snapshot = matching.firstOrNull;
          // Observation owns display state; an outstanding submission retains
          // its independent lock even when Core reports an empty/terminal view.
          final pendingDraft = matching
              .where(
                (g) =>
                    g.operation == 'impersonate' &&
                    !g.isActive &&
                    g.text.isNotEmpty,
              )
              .firstOrNull;
          _availableDraftId = pendingDraft?.generationId;
          if (pendingDraft != null) {
            if (_composer.text.isEmpty || _composer.text == _draftProjection) {
              _insertDraft();
            }
          }
          if (snapshot == null) {
            setState(() {
              _clearLiveProjection();
              _coreGenerating = false;
              _impersonating = false;
            });
            unawaited(_reloadMessages(projectionEpoch: _projectionEpoch));
            return;
          }
          ++_reloadRevision;
          final sameGeneration = _generationId == snapshot.generationId;
          final keepContent =
              sameGeneration &&
              snapshot.terminalPersisted &&
              snapshot.operation != 'impersonate';
          setState(() {
            _generationId = snapshot.generationId;
            _assistantMessageId = snapshot.assistantMessageId.isEmpty
                ? null
                : snapshot.assistantMessageId;
            _coreGenerating = snapshot.isActive;
            _impersonating =
                snapshot.operation == 'impersonate' && snapshot.isActive;
            if (!keepContent) {
              _live.text = snapshot.text;
              _live.reasoning = snapshot.reasoning;
            }
            _live.inputTokens = snapshot.inputTokens;
            _live.outputTokens = snapshot.outputTokens;
            _live.totalTokens = snapshot.totalTokens;
            _live.toolName = snapshot.toolName;
            _live.toolState = snapshot.toolState;
            _live.error = snapshot.error == null
                ? null
                : coreErrorMessage(context.l10n, snapshot.error!);
            _handoffPersistedContent();
          });
          if (snapshot.operation == 'impersonate') {
            if (snapshot.isActive) {
              _projectDraft(snapshot.text);
            }
          } else {
            unawaited(_reloadMessages(projectionEpoch: _projectionEpoch));
          }
        },
        event: (revision, conversationId, event) {
          if (revision <= _watchRevision) return;
          _watchRevision = revision;
          if (conversationId != _conversation?.id ||
              (event is! GenerationEvent_Started &&
                  event.generationId != _generationId)) {
            return;
          }
          final isDelta =
              event is GenerationEvent_TextDelta ||
              event is GenerationEvent_ReasoningDelta ||
              event is GenerationEvent_UsageUpdated;
          if (isDelta) {
            if (_displayedGenerationId == event.generationId &&
                event is! GenerationEvent_UsageUpdated) {
              return;
            }
            if (pendingEvents.isNotEmpty &&
                pendingEvents.last.generationId != event.generationId) {
              flushEvents();
            }
            pendingEvents.add(event);
            return;
          }
          flushEvents();
          if (event case GenerationEvent_ContextSummaryFailed(:final error)) {
            _showError(coreErrorMessage(context.l10n, error));
            return;
          }
          if (_impersonating) {
            event.whenOrNull(
              started: (id, _) {
                setState(() {
                  _generationId = id;
                  _coreGenerating = true;
                });
              },
              completed: (id, _) => _finishDraft(id),
              cancelled: (id, _) => _finishDraft(id),
              failed: (id, _, error, _) {
                _finishDraft(id);
                _showError(coreErrorMessage(context.l10n, error));
              },
            );
          } else {
            _applyGenerationEvents([event]);
          }
        },
      );
    }
    flushEvents();
  }

  void _projectDraft(String text) {
    if (_composer.text.isEmpty || _composer.text == _draftProjection) {
      _composer.text = text;
      _draftProjection = text;
    }
  }

  void _finishDraft(String id) {
    setState(() {
      _coreGenerating = false;
      _impersonating = false;
      _availableDraftId = id;
    });
    if (_composer.text.isEmpty || _composer.text == _draftProjection) {
      _insertDraft();
    }
  }

  void _insertDraft() {
    final id = _availableDraftId;
    final conversation = _conversation;
    if (id == null || conversation == null) return;
    final before = _composer.text;
    final draft = widget.core.takeImpersonateDraft(
      conversationId: conversation.id,
      generationId: id,
    );
    if (!mounted || draft == null) return;
    setState(() {
      _availableDraftId = null;
      _composer.text = before.isEmpty || before == _draftProjection
          ? draft
          : '${_composer.text}\n$draft';
      _draftProjection = '';
    });
  }

  void _syncSubmission() {
    if (!mounted) return;
    final submission = _submission;
    if (submission == null) return;
    if (submission.pending) {
      setState(() {});
      return;
    }
    if (identical(_handledSubmission, submission)) return;
    _handledSubmission = submission;
    final id = submission.generationId;
    final draft = submission.draft;
    setState(() {
      if (draft != null && _composer.text.isEmpty) {
        submission.draft = null;
        _composer.text = draft.draftText;
        _pendingImagePaths
          ..clear()
          ..addAll(draft.draftImagePaths);
        _editingMessageId = draft.editingMessageId;
        _retainedAssets = List<RetainedAsset>.from(draft.retainedAssets);
      }
      if (!_coreGenerating) _impersonating = false;
    });
    if (submission.error != null) {
      final error = submission.error!;
      submission.error = null;
      _showError(
        error is CoreError
            ? coreErrorMessage(context.l10n, error)
            : id != null
            ? context.l10n.stopGenerationFailed
            : context.l10n.startGenerationFailed,
      );
    }
    // The receipt confirms acceptance, never liveness. Recover Core's current
    // snapshot if events arrived off page or before the receipt's identity.
    if (id != null && _generationId != id) {
      _awaitingAcceptedSnapshot = true;
      _stopWatch();
      _syncWatch();
    }
    unawaited(_reloadMessages(projectionEpoch: _projectionEpoch));
  }

  void _submitGeneration(
    Future<String> Function() start, {
    SubmissionDraft? draft,
  }) {
    final monitor = _generationMonitor!;
    // Keep the existing display until Core identifies a new generation. A
    // rejected preparation must not erase a previous unpersisted response.
    monitor.submit(
      conversationId: _conversation!.id,
      checkpoint: _tavernKey.currentState?.checkpoint() ?? Future.value(true),
      start: start,
      draft: draft,
    );
  }

  void _sendMessage() {
    final core = widget.core;
    if (_editingMessageId != null) {
      unawaited(_submitEdit(regenerate: true));
      return;
    }
    final conversation = _conversation;
    final text = _composer.text.trim();
    final imagePaths = List<String>.from(_pendingImagePaths);
    if (conversation == null ||
        (text.isEmpty && imagePaths.isEmpty) ||
        _generating) {
      return;
    }
    HapticFeedback.lightImpact();
    _selectedMessageId = null;
    final draft = SubmissionDraft(draftText: text, draftImagePaths: imagePaths);
    _composer.clear();
    _pendingImagePaths.clear();
    _composerFocus.requestFocus();
    _modelTasks?.cancel();
    ++_projectionEpoch;
    unawaited(
      GenerationPlatformBridge.instance.requestNotificationPermission(),
    );
    setState(() {
      _coreGenerating = false;
      _isNearBottom = true;
    });
    Future<String> start() => core.sendMessage(
      conversationId: conversation.id,
      text: text,
      imagePaths: imagePaths,
    );
    _submitGeneration(start, draft: draft);
  }

  Future<void> _submitEdit({required bool regenerate}) async {
    final core = widget.core;
    final l10n = context.l10n;
    final editingId = _editingMessageId;
    final conversation = _conversation;
    if (editingId == null || conversation == null || _generating) {
      return;
    }
    HapticFeedback.lightImpact();

    final text = _composer.text.trim();
    final retainedIds = _retainedAssets.map((a) => a.assetId).toList();
    final newImagePaths = List<String>.from(_pendingImagePaths);
    if (text.isEmpty && retainedIds.isEmpty && newImagePaths.isEmpty) {
      _showError(l10n.messageCannotBeEmpty);
      return;
    }

    final confirmed = await _confirmToolSideEffects(conversation.id, editingId);
    if (!confirmed || !mounted || _generating) {
      return;
    }

    if (!regenerate && await _tavernKey.currentState?.checkpoint() == false) {
      return;
    }

    if (regenerate) {
      Future<String> start() => core.editUserMessageAndRegenerate(
        conversationId: conversation.id,
        userMessageId: editingId,
        text: text,
        retainedAssetIds: retainedIds,
        newImagePaths: newImagePaths,
      );
      final draft = SubmissionDraft(
        draftText: text,
        draftImagePaths: newImagePaths,
        editingMessageId: editingId,
        retainedAssets: List<RetainedAsset>.from(_retainedAssets),
      );
      _cancelEditing();
      _modelTasks?.cancel();
      ++_projectionEpoch;
      unawaited(
        GenerationPlatformBridge.instance.requestNotificationPermission(),
      );
      setState(() {
        _coreGenerating = false;
        _isNearBottom = true;
      });
      _submitGeneration(start, draft: draft);
    } else {
      try {
        await widget.core.editUserMessage(
          conversationId: conversation.id,
          userMessageId: editingId,
          text: text,
          retainedAssetIds: retainedIds,
          newImagePaths: newImagePaths,
        );
        _cancelEditing();
        await _reloadMessages(projectionEpoch: _projectionEpoch);
      } on Object catch (error) {
        _showError(
          error is CoreError
              ? coreErrorMessage(l10n, error)
              : l10n.saveEditFailed,
        );
      }
    }
  }

  Future<void> _regenerateAssistant(MessageView message) async {
    final core = widget.core;
    if (_generating) {
      return;
    }
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    final confirmed = await _confirmToolSideEffects(
      conversation.id,
      message.id,
    );
    if (!confirmed || !mounted || _generating) {
      return;
    }
    if (_editingMessageId != null) {
      _cancelEditing();
    }
    HapticFeedback.lightImpact();
    _modelTasks?.cancel();
    ++_projectionEpoch;
    unawaited(
      GenerationPlatformBridge.instance.requestNotificationPermission(),
    );
    setState(() {
      _coreGenerating = false;
      _isNearBottom = true;
    });
    Future<String> start() => core.regenerateAssistant(
      conversationId: conversation.id,
      assistantMessageId: message.id,
    );
    _submitGeneration(start);
  }

  Future<void> _retryGeneration(MessageView message) async {
    final core = widget.core;
    if (_generating) {
      return;
    }
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    final confirmed = await _confirmToolSideEffects(
      conversation.id,
      message.id,
    );
    if (!confirmed || !mounted || _generating) {
      return;
    }
    if (_editingMessageId != null) {
      _cancelEditing();
    }
    HapticFeedback.lightImpact();
    _modelTasks?.cancel();
    ++_projectionEpoch;
    unawaited(
      GenerationPlatformBridge.instance.requestNotificationPermission(),
    );
    setState(() {
      _coreGenerating = false;
      _isNearBottom = true;
    });
    Future<String> start() => core.retryGeneration(
      conversationId: conversation.id,
      assistantMessageId: message.id,
    );
    _submitGeneration(start);
  }

  Future<void> _continueGeneration(MessageView message) async {
    final core = widget.core;
    if (_generating) {
      return;
    }
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    if (message.status != MessageStatusView.complete) {
      return;
    }
    if (_editingMessageId != null) {
      _cancelEditing();
    }
    HapticFeedback.lightImpact();
    _modelTasks?.cancel();
    ++_projectionEpoch;
    unawaited(
      GenerationPlatformBridge.instance.requestNotificationPermission(),
    );
    setState(() {
      _coreGenerating = false;
      _isNearBottom = true;
    });
    Future<String> start() => core.continueGeneration(
      conversationId: conversation.id,
      assistantMessageId: message.id,
    );
    _submitGeneration(start);
  }

  Future<void> _impersonate() async {
    final core = widget.core;
    final conversation = _conversation;
    if (_generating || conversation == null) return;
    if (_editingMessageId != null) _cancelEditing();
    HapticFeedback.lightImpact();
    ++_projectionEpoch;
    unawaited(
      GenerationPlatformBridge.instance.requestNotificationPermission(),
    );
    setState(() {
      _isNearBottom = true;
      _coreGenerating = false;
      _impersonating = true;
    });
    _submitGeneration(
      () => core.impersonateNextUserMessage(conversationId: conversation.id),
    );
  }

  Future<void> _selectVariant(String messageId) async {
    final l10n = context.l10n;
    _modelTasks?.cancel();
    if (_generating) {
      return;
    }
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    try {
      if (await _tavernKey.currentState?.checkpoint() == false || !mounted) {
        return;
      }
      await widget.core.selectVariant(
        conversationId: conversation.id,
        messageId: messageId,
      );
      HapticFeedback.selectionClick();
    } on Object catch (error) {
      _showError(
        error is CoreError
            ? coreErrorMessage(l10n, error)
            : l10n.switchVariantFailed,
      );
      return;
    }
    if (!mounted) {
      return;
    }
    await _reloadMessages(projectionEpoch: _projectionEpoch);
  }

  Future<void> _deleteMessageAndSubsequent(MessageView message) async {
    final l10n = context.l10n;
    _modelTasks?.cancel();
    if (_generating) {
      return;
    }
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    final bool hasTools;
    try {
      hasTools = await _checkToolActivity(conversation.id, message.id);
    } on Object catch (error) {
      _showError(
        error is CoreError
            ? coreErrorMessage(l10n, error)
            : l10n.verifyToolActivityDeleteFailed,
      );
      return;
    }
    if (!mounted) {
      return;
    }
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => KeDialog(
        title: Text(context.l10n.deleteFromHereQuestion),
        content: Text(
          hasTools
              ? context.l10n.deleteFromHereWithToolsMessage
              : context.l10n.deleteFromHereMessage,
        ),
        actions: [
          KeButton(
            onPressed: () => Navigator.of(context).pop(false),
            role: KeButtonRole.plain,
            label: context.l10n.cancel,
          ),
          KeButton(
            onPressed: () => Navigator.of(context).pop(true),
            role: KeButtonRole.primary,
            label: context.l10n.delete,
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) {
      return;
    }
    try {
      if (await _tavernKey.currentState?.checkpoint() == false || !mounted) {
        return;
      }
      await widget.core.deleteMessageAndSubsequent(
        conversationId: conversation.id,
        messageId: message.id,
      );
      if (_editingMessageId != null) {
        _cancelEditing();
      }
      await _reloadMessages(projectionEpoch: _projectionEpoch);
    } on Object catch (error) {
      _showError(
        error is CoreError
            ? coreErrorMessage(l10n, error)
            : l10n.deleteMessagesFailed,
      );
    }
  }

  Future<void> _branchFromMessage(MessageView message) async {
    final l10n = context.l10n;
    final conversation = _conversation;
    if (_generating || conversation == null) {
      return;
    }
    final ConversationView branch;
    try {
      // Flush pending helper variable writes so the branch copies them.
      if (await _tavernKey.currentState?.checkpoint() == false || !mounted) {
        return;
      }
      branch = await widget.core.branchConversation(
        conversationId: conversation.id,
        messageId: message.id,
        title: l10n.branchConversationTitle(conversation.title),
      );
    } on Object catch (error) {
      _showError(
        error is CoreError
            ? coreErrorMessage(l10n, error)
            : l10n.branchConversationFailed,
      );
      return;
    }
    if (!mounted || await _tavernKey.currentState?.closeRuntime() == false) {
      return;
    }
    if (!mounted) return;
    unawaited(
      Navigator.of(context).pushReplacement(
        MaterialPageRoute<void>(
          builder: (_) => ChatPage(
            core: widget.core,
            credentialStore: widget.credentialStore,
            initialConversationId: branch.id,
          ),
        ),
      ),
    );
  }

  Future<void> _cancelGeneration() async {
    final l10n = context.l10n;
    final generationId = _generationId;
    final conversation = _conversation;
    if (generationId == null && conversation == null) {
      return;
    }
    HapticFeedback.lightImpact();
    try {
      final submission = _submission;
      if (submission != null &&
          (submission.pending || _awaitingAcceptedSnapshot)) {
        await _generationMonitor!.stopSubmission(
          submission,
          generationId:
              submission.generationId ??
              (_coreGenerating ? generationId : null),
        );
      } else if (generationId != null && _coreGenerating) {
        await widget.core.cancelGeneration(generationId: generationId);
      }
    } on Object {
      _showError(l10n.stopGenerationFailed);
    }
  }

  Future<void> _loadProviderProfiles() async {
    try {
      final list = await widget.core.listProviderProfiles();
      final active = list.where((p) => p.isActive).firstOrNull;
      if (mounted) {
        setState(() {
          _providerProfiles = list;
          _activeProfile = active;
        });
      }
    } on Object {
      // Safe fallback
    }
  }

  Future<void> _switchToProfile(ProviderProfileView profile) async {
    if (profile.isActive && _activeProfile?.id == profile.id) return;
    try {
      await widget.credentialStore.activate(widget.core, profile);
      HapticFeedback.selectionClick();
      await _loadProviderProfiles();
      if (mounted) {
        showKeNotice(
          context,
          context.l10n.activatedProvider(profile.displayName),
        );
      }
    } on Object catch (e) {
      if (mounted) {
        showKeNotice(
          context,
          e is CoreError
              ? coreErrorMessage(context.l10n, e)
              : context.l10n.activateProviderFailed,
        );
      }
    }
  }

  Future<void> _manageProviderProfiles() async {
    await Navigator.of(context).push<void>(
      MaterialPageRoute(
        builder: (_) => ProviderProfilesPage(
          core: widget.core,
          credentialStore: widget.credentialStore,
        ),
      ),
    );
    if (mounted) {
      await _loadProviderProfiles();
    }
  }

  void _openModelQuickSwitch() {
    FocusManager.instance.primaryFocus?.unfocus();
    unawaited(
      ModelQuickSwitchSheet.show(
        context: context,
        profiles: _providerProfiles,
        activeProfile: _activeProfile,
        onSelectProfile: _switchToProfile,
        onManageProfiles: () => unawaited(_manageProviderProfiles()),
      ),
    );
  }

  Future<void> _openPromptContextQuickSwitch() async {
    final conversation = _conversation;
    if (conversation == null) return;
    if (await _tavernKey.currentState?.checkpoint() == false || !mounted) {
      return;
    }
    FocusManager.instance.primaryFocus?.unfocus();
    unawaited(
      PromptContextQuickSwitchSheet.show(
        context: context,
        conversation: conversation,
        core: widget.core,
        onProfileUpdated: _onConversationProfileUpdated,
        onOpenFullProfileDialog: () => unawaited(_showConversationProfile()),
      ),
    );
  }

  void _onConversationProfileUpdated(ConversationView updated) {
    if (!mounted || _conversation?.id != updated.id) return;
    final version = ++_characterRequestVersion;
    unawaited(_tavernKey.currentState?.refreshNative());
    setState(() {
      _conversation = updated;
      _characterName = null;
      _characterAssetId = null;
    });
    if (updated.characterId != null) {
      unawaited(
        widget.core
            .getCharacter(id: updated.characterId!)
            .then((c) {
              if (mounted &&
                  version == _characterRequestVersion &&
                  _conversation?.id == updated.id &&
                  _conversation?.characterId == updated.characterId &&
                  (c == null || c.id == updated.characterId)) {
                setState(() {
                  _characterName = c?.name;
                  _characterAssetId = c?.cardImageAssetId;
                });
              }
            })
            .catchError((Object error, StackTrace stack) {
              ApplicationLogCapture.captureHandled(
                'Chat character',
                error,
                stack,
              );
            }),
      );
    } else {
      setState(() {
        _characterName = null;
        _characterAssetId = null;
      });
    }
  }

  Future<void> _exportConversation() async {
    final conversation = _conversation;
    if (conversation == null) return;
    if (await _tavernKey.currentState?.checkpoint() == false || !mounted) {
      return;
    }
    await handleConversationExport(
      context: context,
      core: widget.core,
      conversationId: conversation.id,
      onMessage: (message) {
        if (mounted) {
          showKeNotice(context, message);
        }
      },
    );
  }

  Future<void> _showConversationProfile() async {
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    if (_generating) {
      _showError(context.l10n.conversationGeneratingStopFirst);
      return;
    }
    if (await _tavernKey.currentState?.checkpoint() == false || !mounted) {
      return;
    }
    FocusManager.instance.primaryFocus?.unfocus();
    await showDialog<bool>(
      context: context,
      builder: (context) => ConversationProfileDialog(
        core: widget.core,
        conversation: conversation,
        currentUserInput: _composer.text,
        onProfileUpdated: _onConversationProfileUpdated,
      ),
    );
  }

  Future<void> _showSceneState() async {
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    FocusManager.instance.primaryFocus?.unfocus();
    await Navigator.of(context).push<void>(
      MaterialPageRoute(
        builder: (context) => SceneStatePage(
          core: widget.core,
          conversationId: conversation.id,
          characterId: conversation.characterId,
        ),
      ),
    );
    if (mounted) {
      setState(() {
        _sceneStateRefreshEpoch++;
      });
      // Scene state settings are only edited from that page.
      unawaited(_loadSceneStateSettings());
    }
  }

  Future<void> _loadSceneStateSettings() async {
    try {
      final settings = await widget.core.getSceneStateSettings();
      final show = settings.enabled && settings.showStateChanges;
      if (mounted && show != _showSceneStateChanges) {
        setState(() => _showSceneStateChanges = show);
      }
    } on Object catch (error, stack) {
      // Without settings the change badges stay hidden.
      ApplicationLogCapture.captureHandled(
        'Scene state settings',
        error,
        stack,
      );
    }
  }

  Future<void> _showPromptPreview() async {
    final conversation = _conversation;
    if (conversation == null || _generating) {
      return;
    }
    FocusManager.instance.primaryFocus?.unfocus();
    await Navigator.of(context).push<void>(
      MaterialPageRoute(
        builder: (context) => PromptPreviewPage(
          core: widget.core,
          conversationId: conversation.id,
          currentUserInput: _composer.text,
        ),
      ),
    );
  }

  void _applyGenerationEvents(List<GenerationEvent> events) {
    if (!mounted) {
      return;
    }
    var shouldReloadMessages = false;
    final projectionEpoch = _projectionEpoch;
    final text = StringBuffer();
    final reasoning = StringBuffer();
    final previousAssistantId = _assistantMessageId;
    final onlyDeltas = events.every(
      (event) =>
          event is GenerationEvent_TextDelta ||
          event is GenerationEvent_ReasoningDelta ||
          event is GenerationEvent_UsageUpdated,
    );
    void apply() {
      for (final event in events) {
        event.when(
          contextSummaryFailed: (_, _) {},
          started: (generationId, assistantMessageId) {
            if (_generationId != generationId) _clearLiveProjection();
            _coreGenerating = true;
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            shouldReloadMessages = true;
          },
          textDelta: (generationId, assistantMessageId, delta) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            text.write(delta);
          },
          reasoningDelta: (generationId, assistantMessageId, delta) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            reasoning.write(delta);
          },
          usageUpdated: (generationId, inputTokens, outputTokens, totalTokens) {
            _generationId = generationId;
            _live.inputTokens = inputTokens;
            _live.outputTokens = outputTokens;
            _live.totalTokens = totalTokens;
          },
          toolStateUpdated: (generationId, toolRunId, toolName, status) {
            _generationId = generationId;
            _live.toolName = toolName;
            _live.toolState = status;
          },
          completed: (generationId, assistantMessageId) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _coreGenerating = false;
            shouldReloadMessages = true;
          },
          cancelled: (generationId, assistantMessageId) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _coreGenerating = false;
            shouldReloadMessages = true;
          },
          failed: (generationId, assistantMessageId, error, terminalPersisted) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _coreGenerating = false;
            _live.error = coreErrorMessage(context.l10n, error);
            _showError(coreErrorMessage(context.l10n, error));
            shouldReloadMessages = true;
          },
        );
      }
      if (text.isNotEmpty) _live.text += text.toString();
      if (reasoning.isNotEmpty) _live.reasoning += reasoning.toString();
      _handoffPersistedContent();
    }

    if (onlyDeltas) {
      apply();
      if (previousAssistantId != _assistantMessageId) setState(() {});
      _live.publish();
    } else {
      setState(apply);
      _live.publish();
    }
    if (shouldReloadMessages) {
      unawaited(
        _reloadMessages(projectionEpoch: projectionEpoch)
            .catchError((Object _) {
              if (mounted) _showError(context.l10n.refreshModelTasksFailed);
            }),
      );
    }
    _scrollAfterLayout();
  }

  Future<Map<String, SwipeVariantInfo>> _loadSwipeInfo(
    String conversationId,
  ) async {
    final swipeGroups = await widget.core.listSwipeGroups(
      conversationId: conversationId,
    );
    final swipeInfo = <String, SwipeVariantInfo>{};
    for (final group in swipeGroups) {
      final activeIndex = group.variants.indexWhere((v) => v.isActive);
      if (activeIndex == -1) {
        continue;
      }
      swipeInfo[group.variants[activeIndex].id] = SwipeVariantInfo(
        index: activeIndex,
        variantIds: [for (final variant in group.variants) variant.id],
        selectableIds: {
          for (final variant in group.variants)
            if (variant.status == MessageStatusView.complete) variant.id,
        },
      );
    }
    return swipeInfo;
  }

  Future<void> _reloadMessages({required int projectionEpoch}) async {
    final l10n = context.l10n;
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    final reloadRevision = ++_reloadRevision;
    final generationId = _generationId;
    try {
      final messages = await widget.core.loadMessages(
        conversationId: conversation.id,
      );
      final swipeInfo = await _loadSwipeInfo(conversation.id);
      if (!mounted ||
          _conversation?.id != conversation.id ||
          projectionEpoch != _projectionEpoch ||
          reloadRevision != _reloadRevision) {
        return;
      }
      setState(() {
        _messages = messages;
        _swipeInfo = swipeInfo;
        if (generationId == _generationId) _handoffPersistedContent();
      });
      await _tavernKey.currentState?.refreshNative();
      await _modelTasks?.load(conversation.id);
      _scrollAfterLayout();
    } on Object {
      _showError(l10n.refreshMessagesFailed);
    }
  }

  void _handoffPersistedContent() {
    final id = _generationId;
    if (id == null || _impersonating) return;
    if (_displayedGenerationId != id &&
        !_messages.any(
          (message) =>
              message.id == _assistantMessageId &&
              message.terminalGenerationId == id,
        )) {
      return;
    }
    _displayedGenerationId = id;
    _assistantMessageId = null;
    _live.reasoning = '';
    _live.text = '';
    _live.toolName = null;
    _live.toolState = null;
  }

  void _clearLiveProjection() {
    _displayedGenerationId = null;
    _awaitingAcceptedSnapshot = false;
    _generationId = null;
    _assistantMessageId = null;
    _live.reasoning = '';
    _live.text = '';
    _live.toolName = null;
    _live.toolState = null;
    _live.error = null;
    _live.inputTokens = null;
    _live.outputTokens = null;
    _live.totalTokens = null;
  }

  void _showError(String message) {
    if (!mounted) {
      return;
    }
    showKeNotice(context, message);
  }

  void _quoteMessage(String text) {
    if (text.isNotEmpty) {
      final quoted = text.split('\n').map((line) => '> $line').join('\n');
      _composer.text = '$quoted\n\n${_composer.text}';
      _composerFocus.requestFocus();
      HapticFeedback.lightImpact();
    }
  }

  void _setTavernDisplay(bool enabled) {
    if (!mounted || _tavernDisplayEnabled == enabled) return;
    // The timeline is dropped from the tree while the frontends are displayed,
    // so its offset is carried over by hand instead of by the scroll position.
    final offset = enabled && _scrollController.hasClients
        ? _scrollController.offset
        : null;
    setState(() {
      _tavernDisplayEnabled = enabled;
      if (offset != null) _timelineOffset = offset;
    });
    if (!enabled) _restoreTimelineOffset();
  }

  void _restoreTimelineOffset() {
    final offset = _timelineOffset;
    if (offset == null || _isNearBottom) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_scrollController.hasClients) return;
      final position = _scrollController.position;
      final target = offset
          .clamp(position.minScrollExtent, position.maxScrollExtent)
          .toDouble();
      if ((position.pixels - target).abs() > 0.5) {
        _scrollController.jumpTo(target);
      }
    });
  }

  bool _scrollScheduled = false;

  void _scrollAfterLayout() {
    // Nothing to follow while the frontends own the chat surface; they run
    // their own follow scroll.
    if (_tavernDisplayEnabled) return;
    if (_scrollScheduled) return;
    _scrollScheduled = true;
    if (_isNearBottom && _hasMessageAnchor) {
      setState(() => _showInitialMessage = false);
    }
    SchedulerBinding.instance.addPostFrameCallback((_) {
      _scrollScheduled = false;
      if (!mounted || !_scrollController.hasClients || !_isNearBottom) {
        return;
      }
      if ((_scrollController.position.pixels -
                  _scrollController.position.minScrollExtent)
              .abs() <
          0.5) {
        return;
      }
      _scrollController.animateTo(
        _scrollController.position.minScrollExtent,
        duration: const Duration(milliseconds: 180),
        curve: Curves.easeOut,
      );
    });
  }

  void _scrollToBottomManual() {
    if (!_scrollController.hasClients) return;
    setState(() {
      _isNearBottom = true;
      _showInitialMessage = false;
    });
    _scrollAfterLayout();
    HapticFeedback.selectionClick();
  }

  Future<void> _scrollToTopManual() async {
    HapticFeedback.selectionClick();
    // Older rows are laid out lazily, so the oldest edge is only an estimate
    // until it is reached; re-jump until the extent stops moving.
    for (var attempt = 0; attempt < 8; attempt++) {
      if (!mounted || !_scrollController.hasClients) return;
      final position = _scrollController.position;
      final target = _hasMessageAnchor
          ? position.minScrollExtent
          : position.maxScrollExtent;
      if ((position.pixels - target).abs() < 0.5) return;
      position.jumpTo(target);
      await SchedulerBinding.instance.endOfFrame;
    }
  }

  Widget _buildAppBarTitle(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final conversation = _conversation;
    final modelLabel = _activeProfile != null
        ? '${_activeProfile!.model}${_activeProfile!.reasoningEffort != null ? ' · ${_activeProfile!.reasoningEffort}' : ''}'
        : context.l10n.selectProvider;
    final hasCharacter =
        _characterName != null && _characterName!.trim().isNotEmpty;
    final convTitle = conversation?.title ?? context.l10n.appTitle;

    return Column(
      mainAxisSize: MainAxisSize.min,
      mainAxisAlignment: MainAxisAlignment.center,
      children: [
        KePressable(
          borderRadius: BorderRadius.circular(tokens.radii.sm),
          onPressed: (!_generating && !_loading && conversation != null)
              ? _openPromptContextQuickSwitch
              : null,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                if (hasCharacter) ...[
                  CharacterAvatar(
                    core: widget.core,
                    assetId: _characterAssetId,
                    name: _characterName!,
                    size: 18,
                    isAssistant: true,
                  ),
                  const SizedBox(width: 6),
                  Flexible(
                    flex: 2,
                    child: Text(
                      _characterName!,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: tokens.typography.headline.copyWith(
                        color: colors.textPrimary,
                        fontWeight: FontWeight.w600,
                        fontSize: 16,
                      ),
                    ),
                  ),
                  const SizedBox(width: 6),
                  Flexible(
                    flex: 3,
                    child: Text(
                      convTitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: tokens.typography.subheadline.copyWith(
                        color: colors.textTertiary,
                      ),
                    ),
                  ),
                  Icon(
                    Icons.arrow_drop_down,
                    size: 14,
                    color: colors.textTertiary,
                  ),
                ] else ...[
                  Flexible(
                    flex: 3,
                    child: Text(
                      convTitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: tokens.typography.headline.copyWith(
                        color: colors.textPrimary,
                        fontWeight: FontWeight.w600,
                        fontSize: 16,
                      ),
                    ),
                  ),
                  const SizedBox(width: 6),
                  Flexible(
                    flex: 2,
                    child: Text(
                      context.l10n.defaultAssistant,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: tokens.typography.subheadline.copyWith(
                        color: colors.textTertiary,
                      ),
                    ),
                  ),
                  Icon(
                    Icons.arrow_drop_down,
                    size: 14,
                    color: colors.textSecondary,
                  ),
                ],
              ],
            ),
          ),
        ),
        const SizedBox(height: 1),
        KePressable(
          borderRadius: BorderRadius.circular(tokens.radii.sm),
          onPressed: (!_generating && !_loading) ? _openModelQuickSwitch : null,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Flexible(
                  child: Text(
                    modelLabel,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: tokens.typography.caption.copyWith(
                      color: colors.textSecondary,
                      fontWeight: FontWeight.w400,
                    ),
                  ),
                ),
                Icon(
                  Icons.arrow_drop_down,
                  size: 14,
                  color: colors.textSecondary,
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }

  void _showTavernMessageDetails(String id) {
    final message = _messages.where((message) => message.id == id).firstOrNull;
    if (message == null) return;
    showKeSheet<void>(
      context: context,
      builder: (context) => SafeArea(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(16),
          child: ListenableBuilder(
            listenable: _live,
            builder: (context, _) => MessageBubble(
              message: message,
              isSelected: true,
              liveAssistantId: _assistantMessageId,
              liveReasoning: message.id == _assistantMessageId
                  ? _live.reasoning
                  : '',
              liveText: message.id == _assistantMessageId ? _live.text : '',
              liveToolName: message.id == _assistantMessageId
                  ? _live.toolName
                  : null,
              liveToolState: message.id == _assistantMessageId
                  ? _live.toolState
                  : null,
              liveError: message.id == _assistantMessageId ? _live.error : null,
              actionsEnabled: !_generating && !_loading,
              isLastAssistantMessage:
                  _messages
                      .lastWhere(
                        (item) => item.role == MessageRoleView.assistant,
                        orElse: () => message,
                      )
                      .id ==
                  id,
              core: widget.core,
              characterName: _characterName,
              characterAssetId: _characterAssetId,
              showSceneStateChanges: _showSceneStateChanges,
              sceneStateRefreshEpoch: _sceneStateRefreshEpoch,
              onQuote: (text) {
                Navigator.of(context).pop();
                _quoteMessage(text);
              },
              onEdit: () {
                Navigator.of(context).pop();
                _startEditing(message);
              },
              onRegenerate: () {
                Navigator.of(context).pop();
                unawaited(_regenerateAssistant(message));
              },
              onRetry: () {
                Navigator.of(context).pop();
                unawaited(_retryGeneration(message));
              },
              onContinue: () {
                Navigator.of(context).pop();
                unawaited(_continueGeneration(message));
              },
              onDelete: () {
                Navigator.of(context).pop();
                unawaited(_deleteMessageAndSubsequent(message));
              },
              onBranch: () {
                Navigator.of(context).pop();
                unawaited(_branchFromMessage(message));
              },
              variantInfo: _swipeInfo[id],
              onSelectVariant: (variant) {
                Navigator.of(context).pop();
                _selectVariant(variant);
              },
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final displayedTasks = _modelTasks;
    final topInset = MediaQuery.viewPaddingOf(context).top;
    final bottomInset = MediaQuery.viewInsetsOf(context).bottom > 0
        ? 0.0
        : MediaQuery.viewPaddingOf(context).bottom;
    final scaffold = Scaffold(
      body: Stack(
        children: [
          // While the tavern frontends own the chat surface this timeline is
          // hidden, so it is not built at all: an offstage timeline still
          // rebuilds every message body on each state change and still runs a
          // full layout pass per frame.
          if (!_tavernDisplayEnabled)
            Positioned.fill(
              child: GestureDetector(
                behavior: HitTestBehavior.translucent,
                onTap: () {
                  if (_composerFocus.hasFocus) {
                    _composerFocus.unfocus();
                  }
                  if (_selectedMessageId != null) {
                    setState(() {
                      _selectedMessageId = null;
                    });
                  }
                },
                child: ChatTimeline(
                  scrollController: _scrollController,
                  contentPadding: EdgeInsets.fromLTRB(
                    16,
                    topInset + _topOverlayHeight + 8,
                    16,
                    _bottomOverlayHeight + 16,
                  ),
                  anchorMessageId: _hasMessageAnchor
                      ? widget.initialMessageId
                      : null,
                  anchorKey: _messageAnchorKey,
                  messages: _messages,
                  selectedMessageId: _selectedMessageId,
                  onSelectMessage: (id) {
                    setState(() {
                      _selectedMessageId = _selectedMessageId == id ? null : id;
                    });
                  },
                  loading: _loading,
                  generating: _generating,
                  liveAssistantId: _assistantMessageId,
                  live: _live,
                  highlightedMessageId: _highlightedMessageId,
                  core: widget.core,
                  characterName: _characterName,
                  characterAssetId: _characterAssetId,
                  showSceneStateChanges: _showSceneStateChanges,
                  sceneStateRefreshEpoch: _sceneStateRefreshEpoch,
                  onQuote: _quoteMessage,
                  onEdit: _startEditing,
                  onRegenerate: _regenerateAssistant,
                  onRetry: _retryGeneration,
                  onDelete: _deleteMessageAndSubsequent,
                  onBranch: _branchFromMessage,
                  onContinue: _continueGeneration,
                  variantInfoByMessage: _swipeInfo,
                  onSelectVariant: _selectVariant,
                ),
              ),
            ),
          Positioned(
            top: 0,
            left: 0,
            right: 0,
            height: topInset + _topOverlayHeight + 24,
            child: _edgeFade(context, fromTop: true),
          ),
          Positioned(
            bottom: 0,
            left: 0,
            right: 0,
            height: _bottomOverlayHeight + 24,
            child: _edgeFade(context, fromTop: false),
          ),
          Positioned(
            top: topInset,
            left: 14,
            right: 14,
            child: _OverlaySize(
              onHeight: (height) => _overlayResized(top: height),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 8),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    KeSurface(
                      role: KeSurfaceRole.navigation,
                      borderRadius: BorderRadius.circular(24),
                      child: SizedBox(
                        width: 48,
                        height: 48,
                        child: KeIconButton(
                          tooltip: MaterialLocalizations.of(context)
                              .backButtonTooltip,
                          onPressed: () => Navigator.maybePop(context),
                          icon: Icons.chevron_left,
                        ),
                      ),
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: KeSurface(
                        role: KeSurfaceRole.navigation,
                        borderRadius: BorderRadius.circular(25),
                        child: ConstrainedBox(
                          constraints: const BoxConstraints(minHeight: 48),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 10,
                              vertical: 6,
                            ),
                            child: _buildAppBarTitle(context),
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 10),
                    KeSurface(
                      role: KeSurfaceRole.navigation,
                      borderRadius: BorderRadius.circular(24),
                      child: SizedBox(
                        width: 48,
                        height: 48,
                        child: KeMenuButton<String>(
                          tooltip: context.l10n.conversationOptions,
                          icon: const Icon(Icons.more_horiz),
                          enabled:
                              !_generating &&
                              !_loading &&
                              _conversation != null,
                          onSelected: (value) {
                            switch (value) {
                              case 'scene_state':
                                unawaited(_showSceneState());
                              case 'prompt_preview':
                                unawaited(_showPromptPreview());
                              case 'settings':
                                unawaited(_showConversationProfile());
                              case 'export':
                                unawaited(_exportConversation());
                              case 'tavern':
                                _composerFocus.unfocus();
                                setState(() => _tavernVisible = true);
                            }
                          },
                          itemBuilder: (context) => [
                            KeMenuItem(
                              value: 'tavern',
                              child: Row(
                                children: [
                                  const Icon(Icons.web_asset, size: 20),
                                  const SizedBox(width: 12),
                                  Expanded(
                                    child: Text(context.l10n.tavernHelper),
                                  ),
                                ],
                              ),
                            ),
                            KeMenuItem(
                              value: 'scene_state',
                              child: Row(
                                children: [
                                  const Icon(
                                    Icons.wb_twilight_outlined,
                                    size: 20,
                                  ),
                                  const SizedBox(width: 12),
                                  Expanded(
                                    child: Text(context.l10n.sceneState),
                                  ),
                                ],
                              ),
                            ),
                            KeMenuItem(
                              value: 'prompt_preview',
                              child: Row(
                                children: [
                                  const Icon(Icons.preview_outlined, size: 20),
                                  const SizedBox(width: 12),
                                  Expanded(
                                    child: Text(context.l10n.promptPreview),
                                  ),
                                ],
                              ),
                            ),
                            KeMenuItem(
                              value: 'settings',
                              child: Row(
                                children: [
                                  const Icon(Icons.settings_outlined, size: 20),
                                  const SizedBox(width: 12),
                                  Expanded(
                                    child: Text(
                                      context.l10n.conversationSettings,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            KeMenuItem(
                              value: 'export',
                              child: Row(
                                children: [
                                  const Icon(Icons.ios_share, size: 20),
                                  const SizedBox(width: 12),
                                  Expanded(
                                    child: Text(
                                      context.l10n.exportConversation,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
          if (!_isNearBottom)
            Positioned(
              right: 16,
              bottom: _bottomOverlayHeight + 12,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (!_isNearTop) ...[
                    KeIconButton(
                      onPressed: _scrollToTopManual,
                      tooltip: context.l10n.scrollToTop,
                      icon: Icons.arrow_upward,
                      color: context.keTokens.colors.onAccent,
                      backgroundColor: context.keTokens.colors.accent,
                    ),
                    const SizedBox(height: 8),
                  ],
                  KeIconButton(
                    onPressed: _scrollToBottomManual,
                    tooltip: context.l10n.scrollToBottom,
                    icon: Icons.arrow_downward,
                    color: context.keTokens.colors.onAccent,
                    backgroundColor: context.keTokens.colors.accent,
                  ),
                ],
              ),
            ),
          Positioned(
            key: const ValueKey('chat_composer_overlay'),
            bottom: 0,
            left: 14,
            right: 14,
            child: _OverlaySize(
              onHeight: (height) => _overlayResized(bottom: height),
              child: Padding(
                padding: EdgeInsets.only(top: 8, bottom: bottomInset + 8),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (!_generating)
                      if (displayedTasks?.suggestions case final suggestions?)
                        if (_messages.isNotEmpty &&
                            _messages.last.id == suggestions.anchorMessageId)
                          ChatSuggestionChips(
                            key: ValueKey(suggestions.anchorMessageId),
                            suggestions: suggestions.suggestions,
                            composer: _composer,
                            status: suggestions.status,
                          ),
                    if (_availableDraftId != null)
                      KeButton(
                        onPressed: _insertDraft,
                        role: KeButtonRole.plain,
                        label: context.l10n.insertDraft,
                      ),
                    if (!_generating && displayedTasks?.busy == true)
                      const KeActivityIndicator(),
                    if (!_generating && displayedTasks?.error != null)
                      Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 16),
                        child: Text(
                          displayedTasks!.error!,
                          style: TextStyle(
                            color: Theme.of(context).colorScheme.error,
                          ),
                        ),
                      ),
                    ChatComposer(
                      composer: _composer,
                      composerFocus: _composerFocus,
                      isEditing: _editingMessageId != null,
                      isGenerating: _generating,
                      isLoading: _loading,
                      retainedAssets: _retainedAssets,
                      pendingImagePaths: _pendingImagePaths,
                      onPickImages: _pickImages,
                      onCancelEdit: _cancelEditing,
                      onSaveEditOnly: () => _submitEdit(regenerate: false),
                      onSaveEditAndRegenerate: () =>
                          _submitEdit(regenerate: true),
                      onSendMessage: _sendMessage,
                      onCancelGeneration: _cancelGeneration,
                      onImpersonate: _impersonate,
                      onRemoveRetainedAsset: (i) {
                        setState(() {
                          _retainedAssets.removeAt(i);
                        });
                      },
                      onRemovePendingImage: (i) {
                        setState(() {
                          _pendingImagePaths.removeAt(i);
                        });
                      },
                      onMenuVisibilityChanged: (open) {
                        if (_composerMenuOpen != open) {
                          setState(() => _composerMenuOpen = open);
                        }
                      },
                    ),
                  ],
                ),
              ),
            ),
          ),
          if (Platform.isAndroid && _conversation != null)
            Positioned(
              top: _tavernVisible ? 0 : topInset + _topOverlayHeight,
              bottom: _tavernVisible ? 0 : _bottomOverlayHeight,
              left: 0,
              right: 0,
              child: BlockSemantics(
                blocking: _tavernVisible,
                child: Offstage(
                  offstage: !_tavernVisible && !_tavernDisplayEnabled,
                  child: TavernPage(
                    key: _tavernKey,
                    core: widget.core,
                    conversation: _conversation!,
                    helperVisible: _tavernVisible,
                    onDisplayEnabled: _setTavernDisplay,
                    onMessageDetails: _showTavernMessageDetails,
                    onDismiss: () => setState(() => _tavernVisible = false),
                    onTriggerStarted: () => _composer.clear(),
                    onMessagesChanged: () => unawaited(
                      _reloadMessages(projectionEpoch: _projectionEpoch),
                    ),
                    onError: _showError,
                    onDiscard: () => unawaited(_leaveChat(discard: true)),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
    return PopScope(
      canPop:
          _allowPop ||
          _conversation == null ||
          (!Platform.isAndroid && !_composerMenuOpen),
      onPopInvokedWithResult: (didPop, result) {
        // An open composer menu closes on this same gesture; the chat stays.
        if (!didPop && !_composerMenuOpen) unawaited(_leaveChat());
      },
      child: scaffold,
    );
  }

  Widget _edgeFade(BuildContext context, {required bool fromTop}) {
    final color = context.keTokens.colors.page;
    return IgnorePointer(
      child: DecoratedBox(
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: fromTop ? Alignment.topCenter : Alignment.bottomCenter,
            end: fromTop ? Alignment.bottomCenter : Alignment.topCenter,
            colors: [color.withValues(alpha: 0.9), color.withValues(alpha: 0)],
          ),
        ),
      ),
    );
  }
}

// Report layout changes, including TextField growth, without measuring messages.
class _OverlaySize extends SingleChildRenderObjectWidget {
  const _OverlaySize({required this.onHeight, required super.child});

  final ValueChanged<double> onHeight;

  @override
  RenderObject createRenderObject(BuildContext context) =>
      _RenderOverlaySize(onHeight);

  @override
  void updateRenderObject(
    BuildContext context,
    _RenderOverlaySize renderObject,
  ) {
    renderObject.onHeight = onHeight;
  }
}

class _RenderOverlaySize extends RenderProxyBox {
  _RenderOverlaySize(this.onHeight);

  ValueChanged<double> onHeight;
  double? _height;

  @override
  void performLayout() {
    super.performLayout();
    if (_height == size.height) return;
    _height = size.height;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (attached) onHeight(size.height);
    });
  }
}
