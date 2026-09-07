import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:image_picker/image_picker.dart';
import 'package:kevera_next/chat/chat_composer.dart';
import 'package:kevera_next/chat/chat_model_tasks.dart';
import 'package:kevera_next/chat/chat_timeline.dart';
import 'package:kevera_next/chat/conversation_export_dialog.dart';
import 'package:kevera_next/chat/frame_event_coalescer.dart';
import 'package:kevera_next/chat/generation_presentation.dart';
import 'package:kevera_next/chat/swipe_variant_info.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/chat/widgets/chat_suggestion_chips.dart';
import 'package:kevera_next/chat/widgets/model_quick_switch_sheet.dart';
import 'package:kevera_next/chat/widgets/prompt_context_quick_switch_sheet.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/rp/conversation_profile_dialog.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/scene_state/scene_state_page.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_profiles_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

class _PendingSubmission {
  const _PendingSubmission({
    required this.draftText,
    required this.draftImagePaths,
    this.editingMessageId,
    this.retainedAssets = const [],
  });

  final String draftText;
  final List<String> draftImagePaths;
  final String? editingMessageId;
  final List<RetainedAsset> retainedAssets;
}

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
  final _composer = TextEditingController();
  final _composerFocus = FocusNode();
  final _scrollController = ScrollController();

  late final FrameEventCoalescer<GenerationEvent> _eventCoalescer;
  StreamSubscription<GenerationEvent>? _generationSubscription;
  List<MessageView> _messages = const [];
  ConversationView? _conversation;
  String? _characterName;
  String? _characterAssetId;
  String? _generationId;
  String? _assistantMessageId;
  String _liveReasoning = '';
  String _liveText = '';
  String? _liveToolName;
  ToolStateView? _liveToolState;
  String? _liveError;
  BigInt? _liveInputTokens;
  BigInt? _liveOutputTokens;
  BigInt? _liveTotalTokens;
  bool _isNearBottom = true;
  bool _impersonating = false;
  Map<String, SwipeVariantInfo> _swipeInfo = const {};
  final List<String> _pendingImagePaths = [];
  String? _editingMessageId;
  List<RetainedAsset> _retainedAssets = [];
  bool _loading = true;
  bool _generating = false;
  _PendingSubmission? _pendingSubmission;
  final _presentationProjector = const GenerationPresentationProjector();
  final Object _cancelHandlerOwner = Object();
  GenerationPresentation? _currentPresentation;
  int _projectionEpoch = 0;
  int _reloadRevision = 0;
  int _sceneStateRefreshEpoch = 0;
  final _messageAnchorKey = GlobalKey();
  String? _highlightedMessageId;
  String? _selectedMessageId;
  List<ProviderProfileView> _providerProfiles = const [];
  ProviderProfileView? _activeProfile;
  double _lastBottomInset = 0.0;
  double _topOverlayHeight = 64;
  double _bottomOverlayHeight = 80;

  void _overlayResized({double? top, double? bottom}) {
    if (!mounted) return;
    final followBottom = _isNearBottom;
    setState(() {
      if (top != null) _topOverlayHeight = top;
      if (bottom != null) _bottomOverlayHeight = bottom;
    });
    if (followBottom) _scrollAfterLayout();
  }

  late final ChatModelTasks _modelTasks;

  @override
  void initState() {
    super.initState();
    _modelTasks = ChatModelTasks(widget.core, widget.credentialStore);
    _modelTasks.addListener(_tasksChanged);
    WidgetsBinding.instance.addObserver(this);
    _scrollController.addListener(_onScroll);
    _eventCoalescer = FrameEventCoalescer<GenerationEvent>(
      onFlush: _applyGenerationEvents,
    );
    GenerationPlatformBridge.instance.setCancelHandler(
      owner: _cancelHandlerOwner,
      handler: (generationId) {
        if (_generationId == generationId) {
          unawaited(widget.core.cancelGeneration(generationId: generationId));
        }
      },
    );
    unawaited(_loadInitialConversation());
  }

  @override
  void didChangeMetrics() {
    super.didChangeMetrics();
    final views = WidgetsBinding.instance.platformDispatcher.views;
    if (views.isNotEmpty) {
      final bottomInset = views.first.viewInsets.bottom;
      if (bottomInset > _lastBottomInset && _isNearBottom) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted && _scrollController.hasClients) {
            _scrollController.animateTo(
              _scrollController.position.maxScrollExtent,
              duration: const Duration(milliseconds: 200),
              curve: Curves.easeOutCubic,
            );
          }
        });
      }
      _lastBottomInset = bottomInset;
    }
  }

  void _onScroll() {
    if (!_scrollController.hasClients) return;
    final maxScroll = _scrollController.position.maxScrollExtent;
    final current = _scrollController.offset;
    final isNear = (maxScroll - current) <= 100.0;
    if (isNear != _isNearBottom) {
      setState(() {
        _isNearBottom = isNear;
      });
    }
  }

  @override
  void dispose() {
    _modelTasks.removeListener(_tasksChanged);
    _modelTasks.dispose();
    WidgetsBinding.instance.removeObserver(this);
    _scrollController.removeListener(_onScroll);
    GenerationPlatformBridge.instance.setCancelHandler(
      owner: _cancelHandlerOwner,
    );
    final generationId = _generationId;
    if (generationId != null) {
      unawaited(widget.core.cancelGeneration(generationId: generationId));
      unawaited(
        GenerationPlatformBridge.instance.clearPresentation(generationId),
      );
    } else if (_generating && _conversation != null) {
      unawaited(
        widget.core.cancelConversationGeneration(
          conversationId: _conversation!.id,
        ),
      );
    }
    unawaited(_generationSubscription?.cancel());
    _eventCoalescer.dispose();
    _composer.dispose();
    _composerFocus.dispose();
    _scrollController.dispose();
    super.dispose();
  }

  Future<void> _loadInitialConversation() async {
    final projectionEpoch = _projectionEpoch;
    try {
      var conversations = await widget.core.listConversations();
      if (conversations.isEmpty) {
        await widget.core.createConversation(title: 'New chat');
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
        } on Object {
          // ignore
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
        _liveInputTokens = null;
        _liveOutputTokens = null;
        _liveTotalTokens = null;
        _loading = false;
      });
      if (widget.initialMessageId != null) {
        final targetIndex = messages.indexWhere(
          (m) => m.id == widget.initialMessageId,
        );
        if (targetIndex != -1) {
          _isNearBottom = false;
          _highlightedMessageId = widget.initialMessageId;
          Timer(const Duration(seconds: 2), () {
            if (mounted && _highlightedMessageId == widget.initialMessageId) {
              setState(() {
                _highlightedMessageId = null;
              });
            }
          });
        }
      }
      _scrollAfterLayout();
      await _modelTasks.load(conversation.id);
      await _loadProviderProfiles();
    } on Object {
      if (!mounted || projectionEpoch != _projectionEpoch) {
        return;
      }
      setState(() {
        _loading = false;
        _liveError = 'Could not load local conversations.';
      });
    }
  }

  Future<void> _pickImages() async {
    if (_generating || _loading) {
      return;
    }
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
    } on Object catch (e) {
      _showError('Could not select images: $e');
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
    final bool hasActivity;
    try {
      hasActivity = await _checkToolActivity(conversationId, fromMessageId);
    } on Object catch (error) {
      _showError(
        error is CoreError ? error.userMessage : 'Could not verify external tool activity. The change was not applied.',
      );
      return false;
    }
    if (!hasActivity || !mounted) {
      return true;
    }
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('External Tools Warning'),
        content: const Text(
          'This operation replaces conversation history that executed external tools. Past tool actions and external side effects will not be rolled back. Do you wish to proceed?',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Proceed'),
          ),
        ],
      ),
    );
    return confirmed == true;
  }

  void _subscribeToGeneration(
    Stream<GenerationEvent> events,
    int projectionEpoch,
  ) {
    _generationSubscription?.cancel();
    var streamStarted = false;
    _generationSubscription = events.listen(
      (event) {
        if (event.whenOrNull(started: (_, _) => true) ?? false) {
          streamStarted = true;
          _pendingSubmission = null;
        }
        _handlePresentationEvent(event);
        _eventCoalescer.add(event);
      },
      onError: (Object error, StackTrace stackTrace) {
        if (!mounted || projectionEpoch != _projectionEpoch) {
          return;
        }
        final pending = _pendingSubmission;
        _pendingSubmission = null;
        final errorMessage = error is CoreError
            ? error.userMessage
            : 'Could not continue generation.';
        final needsStandaloneError =
            !streamStarted && _assistantMessageId == null;
        final generationId = _generationId;
        if (generationId != null) {
          unawaited(
            GenerationPlatformBridge.instance.clearPresentation(generationId),
          );
        }
        setState(() {
          _generating = false;
          _liveError = errorMessage;
          if (pending != null) {
            if (_composer.text.isEmpty) {
              _composer.text = pending.draftText;
              _pendingImagePaths
                ..clear()
                ..addAll(pending.draftImagePaths);
            }
            if (pending.editingMessageId != null) {
              _editingMessageId = pending.editingMessageId;
              _retainedAssets = List<RetainedAsset>.from(
                pending.retainedAssets,
              );
            }
          }
        });
        if (needsStandaloneError) {
          _showError(errorMessage);
        }
      },
    );
  }

  void _sendMessage() {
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
    _pendingSubmission = _PendingSubmission(
      draftText: text,
      draftImagePaths: imagePaths,
    );
    _composer.clear();
    _pendingImagePaths.clear();
    _composerFocus.requestFocus();
    _modelTasks.cancel();
    final projectionEpoch = ++_projectionEpoch;
    unawaited(
      GenerationPlatformBridge.instance.requestNotificationPermission(),
    );
    setState(() {
      _generating = true;
      _clearLiveProjection();
    });
    final events = widget.core.sendMessage(
      conversationId: conversation.id,
      text: text,
      imagePaths: imagePaths,
    );
    _subscribeToGeneration(events, projectionEpoch);
  }

  Future<void> _submitEdit({required bool regenerate}) async {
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
      _showError('Message cannot be empty.');
      return;
    }

    final confirmed = await _confirmToolSideEffects(conversation.id, editingId);
    if (!confirmed || !mounted) {
      return;
    }

    if (regenerate) {
      final Stream<GenerationEvent> events;
      try {
        events = widget.core.editUserMessageAndRegenerate(
          conversationId: conversation.id,
          userMessageId: editingId,
          text: text,
          retainedAssetIds: retainedIds,
          newImagePaths: newImagePaths,
        );
      } on Object catch (error) {
        _showError(
          error is CoreError
              ? error.userMessage
              : 'Could not regenerate message.',
        );
        return;
      }
      _pendingSubmission = _PendingSubmission(
        draftText: text,
        draftImagePaths: newImagePaths,
        editingMessageId: editingId,
        retainedAssets: List<RetainedAsset>.from(_retainedAssets),
      );
      _cancelEditing();
      _modelTasks.cancel();
      final projectionEpoch = ++_projectionEpoch;
      unawaited(
        GenerationPlatformBridge.instance.requestNotificationPermission(),
      );
      setState(() {
        _generating = true;
        _clearLiveProjection();
      });
      _subscribeToGeneration(events, projectionEpoch);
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
        await _reloadMessages(
          clearTerminalProjection: true,
          projectionEpoch: _projectionEpoch,
        );
      } on Object catch (error) {
        _showError(
          error is CoreError ? error.userMessage : 'Could not save edit.',
        );
      }
    }
  }

  Future<void> _regenerateAssistant(MessageView message) async {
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
    if (!confirmed || !mounted) {
      return;
    }
    if (_editingMessageId != null) {
      _cancelEditing();
    }
    HapticFeedback.lightImpact();
    _modelTasks.cancel();
    final projectionEpoch = ++_projectionEpoch;
    unawaited(
      GenerationPlatformBridge.instance.requestNotificationPermission(),
    );
    setState(() {
      _generating = true;
      _clearLiveProjection();
    });
    final events = widget.core.regenerateAssistant(
      conversationId: conversation.id,
      assistantMessageId: message.id,
    );
    _subscribeToGeneration(events, projectionEpoch);
  }

  Future<void> _retryGeneration(MessageView message) async {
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
    if (!confirmed || !mounted) {
      return;
    }
    if (_editingMessageId != null) {
      _cancelEditing();
    }
    HapticFeedback.lightImpact();
    _modelTasks.cancel();
    final projectionEpoch = ++_projectionEpoch;
    unawaited(
      GenerationPlatformBridge.instance.requestNotificationPermission(),
    );
    setState(() {
      _generating = true;
      _clearLiveProjection();
    });
    final events = widget.core.retryGeneration(
      conversationId: conversation.id,
      assistantMessageId: message.id,
    );
    _subscribeToGeneration(events, projectionEpoch);
  }

  Future<void> _continueGeneration(MessageView message) async {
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
    _modelTasks.cancel();
    final projectionEpoch = ++_projectionEpoch;
    unawaited(
      GenerationPlatformBridge.instance.requestNotificationPermission(),
    );
    setState(() {
      _generating = true;
      _clearLiveProjection();
    });
    final events = widget.core.continueGeneration(
      conversationId: conversation.id,
      assistantMessageId: message.id,
    );
    _subscribeToGeneration(events, projectionEpoch);
  }

  Future<void> _impersonate() async {
    if (_generating) {
      return;
    }
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    if (_editingMessageId != null) {
      _cancelEditing();
    }
    HapticFeedback.lightImpact();
    final draft = StringBuffer();
    setState(() {
      _generating = true;
      _impersonating = true;
      _clearLiveProjection();
    });
    final Stream<GenerationEvent> events;
    try {
      events = widget.core.impersonateNextUserMessage(
        conversationId: conversation.id,
      );
    } on Object catch (error) {
      setState(() {
        _generating = false;
        _impersonating = false;
      });
      _showError(
        error is CoreError ? error.userMessage : 'Could not draft a message.',
      );
      return;
    }
    _generationSubscription?.cancel();
    _generationSubscription = events.listen(
      (event) {
        if (!mounted) {
          return;
        }
        event.when(
          started: (generationId, _) {
            setState(() {
              _generationId = generationId;
            });
          },
          textDelta: (_, _, delta) {
            draft.write(delta);
            _composer.text = draft.toString();
          },
          reasoningDelta: (_, _, _) {},
          usageUpdated: (_, _, _, _) {},
          toolStateUpdated: (_, _, _, _) {},
          completed: (_, _) => _finishImpersonate(),
          cancelled: (_, _) => _finishImpersonate(),
          failed: (_, _, error) {
            _finishImpersonate();
            _showError(error.userMessage);
          },
        );
      },
      onDone: () {
        _finishImpersonate();
      },
      onError: (Object error, StackTrace stackTrace) {
        if (!mounted) {
          return;
        }
        _finishImpersonate();
        _showError(
          error is CoreError ? error.userMessage : 'Draft generation failed.',
        );
      },
    );
  }

  void _finishImpersonate() {
    if (!mounted || !_impersonating) {
      return;
    }
    setState(() {
      _generating = false;
      _impersonating = false;
      _generationId = null;
      _assistantMessageId = null;
    });
  }

  Future<void> _selectVariant(String messageId) async {
    _modelTasks.cancel();
    if (_generating) {
      return;
    }
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    try {
      await widget.core.selectVariant(
        conversationId: conversation.id,
        messageId: messageId,
      );
      HapticFeedback.selectionClick();
    } on Object catch (error) {
      _showError(
        error is CoreError ? error.userMessage : 'Could not switch variant.',
      );
      return;
    }
    if (!mounted) {
      return;
    }
    await _reloadMessages(
      clearTerminalProjection: false,
      projectionEpoch: _projectionEpoch,
    );
  }

  Future<void> _deleteMessageAndSubsequent(MessageView message) async {
    _modelTasks.cancel();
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
        error is CoreError ? error.userMessage : 'Could not verify external tool activity. The message was not deleted.',
      );
      return;
    }
    if (!mounted) {
      return;
    }
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Delete from here?'),
        content: Text(
          hasTools
              ? 'This will delete this message and everything after it.\n\nExternal tool actions that already happened will not be undone.'
              : 'Delete this message and all subsequent messages in the conversation?',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Delete'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) {
      return;
    }
    try {
      await widget.core.deleteMessageAndSubsequent(
        conversationId: conversation.id,
        messageId: message.id,
      );
      if (_editingMessageId != null) {
        _cancelEditing();
      }
      await _reloadMessages(
        clearTerminalProjection: true,
        projectionEpoch: _projectionEpoch,
      );
    } on Object catch (error) {
      _showError(
        error is CoreError ? error.userMessage : 'Could not delete messages.',
      );
    }
  }

  Future<void> _cancelGeneration() async {
    final generationId = _generationId;
    final conversation = _conversation;
    if (generationId == null && conversation == null) {
      return;
    }
    HapticFeedback.lightImpact();
    try {
      if (generationId != null) {
        await widget.core.cancelGeneration(generationId: generationId);
      } else {
        await widget.core.cancelConversationGeneration(
          conversationId: conversation!.id,
        );
      }
    } on Object {
      _showError('Could not stop generation.');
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
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Activated ${profile.displayName}')),
        );
      }
    } on Object catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              e is CoreError
                  ? e.userMessage
                  : 'Could not activate provider: $e',
            ),
          ),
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

  void _openPromptContextQuickSwitch() {
    final conversation = _conversation;
    if (conversation == null) return;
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
    setState(() {
      _conversation = updated;
    });
    if (updated.characterId != null) {
      unawaited(
        widget.core
            .getCharacter(id: updated.characterId!)
            .then((c) {
              if (mounted) {
                setState(() {
                  _characterName = c?.name;
                  _characterAssetId = c?.cardImageAssetId;
                });
              }
            })
            .catchError((_) {}),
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
    await handleConversationExport(
      context: context,
      core: widget.core,
      conversationId: conversation.id,
      onMessage: (message) {
        if (mounted) {
          ScaffoldMessenger.of(context)
              .showSnackBar(SnackBar(content: Text(message)));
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
      _showError('Conversation is currently generating. Please stop it first.');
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

  void _handlePresentationEvent(GenerationEvent event) {
    event.whenOrNull(
      started: (generationId, _) => _generationId = generationId,
    );
    final activeId = _generationId ?? event.whenOrNull(started: (id, _) => id);
    final nextPresentation = _presentationProjector.project(
      current: _currentPresentation,
      event: event,
      conversationTitle: _conversation?.title ?? 'Kevera Next',
      activeGenerationId: activeId,
    );
    if (nextPresentation != null &&
        (nextPresentation != _currentPresentation ||
            GenerationPlatformBridge
                    .instance
                    .lastSuccessfullySentPresentation !=
                nextPresentation)) {
      _currentPresentation = nextPresentation;
      unawaited(
        GenerationPlatformBridge.instance.updatePresentation(nextPresentation),
      );
    }
  }

  void _applyGenerationEvents(List<GenerationEvent> events) {
    if (!mounted) {
      return;
    }
    var shouldReloadMessages = false;
    var terminalReceived = false;
    String? completedAnchor;
    final projectionEpoch = _projectionEpoch;
    setState(() {
      for (final event in events) {
        event.when(
          started: (generationId, assistantMessageId) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _pendingSubmission = null;
            shouldReloadMessages = true;
          },
          textDelta: (generationId, assistantMessageId, delta) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _liveText += delta;
          },
          reasoningDelta: (generationId, assistantMessageId, delta) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _liveReasoning += delta;
          },
          usageUpdated: (generationId, inputTokens, outputTokens, totalTokens) {
            _generationId = generationId;
            _liveInputTokens = inputTokens;
            _liveOutputTokens = outputTokens;
            _liveTotalTokens = totalTokens;
          },
          toolStateUpdated: (generationId, toolRunId, toolName, status) {
            _generationId = generationId;
            _liveToolName = toolName;
            _liveToolState = status;
          },
          completed: (generationId, assistantMessageId) {
            completedAnchor = assistantMessageId;
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _generating = false;
            terminalReceived = true;
            shouldReloadMessages = true;
          },
          cancelled: (generationId, assistantMessageId) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _generating = false;
            terminalReceived = true;
            shouldReloadMessages = true;
          },
          failed: (generationId, assistantMessageId, error) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _generating = false;
            terminalReceived = true;
            _liveError = error.userMessage;
            shouldReloadMessages = true;
          },
        );
      }
    });
    if (shouldReloadMessages) {
      unawaited(
        _reloadMessages(
              clearTerminalProjection: terminalReceived,
              projectionEpoch: projectionEpoch,
            )
            .then((_) async {
              final conversation = _conversation;
              if (!mounted ||
                  projectionEpoch != _projectionEpoch ||
                  completedAnchor == null ||
                  conversation == null) {
                return;
              }
              await _modelTasks.run(conversation.id, completedAnchor!);
              if (!mounted || projectionEpoch != _projectionEpoch) return;
              final conversations = await widget.core.listConversations();
              if (!mounted || projectionEpoch != _projectionEpoch) return;
              setState(() {
                _conversation =
                    conversations
                        .where((c) => c.id == conversation.id)
                        .firstOrNull ??
                    _conversation;
                _sceneStateRefreshEpoch++;
              });
            })
            .catchError((Object _) {
              if (mounted) _showError('Could not refresh model task results.');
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
      );
    }
    return swipeInfo;
  }

  Future<void> _reloadMessages({
    required bool clearTerminalProjection,
    required int projectionEpoch,
  }) async {
    final conversation = _conversation;
    if (conversation == null) {
      return;
    }
    final reloadRevision = ++_reloadRevision;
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
        if (clearTerminalProjection) {
          _generationId = null;
          _assistantMessageId = null;
          _liveReasoning = '';
          _liveText = '';
          _liveToolName = null;
          _liveToolState = null;
          _liveError = null;
          _currentPresentation = null;
        }
      });
      await _modelTasks.load(conversation.id);
      _scrollAfterLayout();
    } on Object {
      _showError('Could not refresh local messages.');
    }
  }

  void _tasksChanged() {
    if (mounted) setState(() {});
  }

  void _clearLiveProjection() {
    _generationId = null;
    _assistantMessageId = null;
    _liveReasoning = '';
    _liveText = '';
    _liveToolName = null;
    _liveToolState = null;
    _liveError = null;
    _currentPresentation = null;
    _liveInputTokens = null;
    _liveOutputTokens = null;
    _liveTotalTokens = null;
    _isNearBottom = true;
  }

  void _showError(String message) {
    if (!mounted) {
      return;
    }
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }

  String? _tokenUsageText() {
    if (_liveTotalTokens != null) {
      if (_liveInputTokens != null && _liveOutputTokens != null) {
        return '$_liveTotalTokens tokens ($_liveInputTokens in · $_liveOutputTokens out)';
      }
      return '$_liveTotalTokens tokens';
    }
    return null;
  }

  void _quoteMessage(String text) {
    if (text.isNotEmpty) {
      final quoted = text.split('\n').map((line) => '> $line').join('\n');
      _composer.text = '$quoted\n\n${_composer.text}';
      _composerFocus.requestFocus();
      HapticFeedback.lightImpact();
    }
  }

  void _scrollAfterLayout() {
    SchedulerBinding.instance.addPostFrameCallback((_) {
      if (!_scrollController.hasClients || !_isNearBottom) {
        return;
      }
      _scrollController.animateTo(
        _scrollController.position.maxScrollExtent,
        duration: const Duration(milliseconds: 180),
        curve: Curves.easeOut,
      );
    });
  }

  void _scrollToBottomManual() {
    if (!_scrollController.hasClients) return;
    setState(() => _isNearBottom = true);
    _scrollController.animateTo(
      _scrollController.position.maxScrollExtent,
      duration: const Duration(milliseconds: 250),
      curve: Curves.easeOut,
    );
    HapticFeedback.selectionClick();
  }

  Widget _buildAppBarTitle(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;
    final conversation = _conversation;
    final modelLabel = _activeProfile != null
        ? '${_activeProfile!.model}${_activeProfile!.reasoningEffort != null ? ' · ${_activeProfile!.reasoningEffort}' : ''}'
        : 'Select a provider';
    final hasCharacter =
        _characterName != null && _characterName!.trim().isNotEmpty;
    final convTitle = conversation?.title ?? 'Kevera Next';

    return Column(
      mainAxisSize: MainAxisSize.min,
      mainAxisAlignment: MainAxisAlignment.center,
      children: [
        InkWell(
          borderRadius: BorderRadius.circular(tokens.radii.sm),
          onTap: (!_generating && !_loading && conversation != null)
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
                      'Default Assistant',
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
        InkWell(
          borderRadius: BorderRadius.circular(tokens.radii.sm),
          onTap: (!_generating && !_loading) ? _openModelQuickSwitch : null,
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

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final topInset = MediaQuery.viewPaddingOf(context).top;
    final bottomInset = MediaQuery.viewInsetsOf(context).bottom > 0
        ? 0.0
        : MediaQuery.viewPaddingOf(context).bottom;
    return Scaffold(
      body: Stack(
        children: [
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
                anchorMessageId: widget.initialMessageId,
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
                liveReasoning: _liveReasoning,
                liveText: _liveText,
                liveToolName: _liveToolName,
                liveToolState: _liveToolState,
                liveError: _liveError,
                highlightedMessageId: _highlightedMessageId,
                core: widget.core,
                characterName: _characterName,
                characterAssetId: _characterAssetId,
                tokenUsageText: _tokenUsageText(),
                sceneStateRefreshEpoch: _sceneStateRefreshEpoch,
                onQuote: _quoteMessage,
                onEdit: _startEditing,
                onRegenerate: _regenerateAssistant,
                onRetry: _retryGeneration,
                onDelete: _deleteMessageAndSubsequent,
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
                    KeGlassSurface(
                      role: KeGlassRole.navigation,
                      borderRadius: BorderRadius.circular(24),
                      child: SizedBox(
                        width: 48,
                        height: 48,
                        child: IconButton(
                          tooltip: MaterialLocalizations.of(context)
                              .backButtonTooltip,
                          onPressed: () => Navigator.maybePop(context),
                          icon: const Icon(Icons.chevron_left),
                        ),
                      ),
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: KeGlassSurface(
                        role: KeGlassRole.navigation,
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
                    KeGlassSurface(
                      role: KeGlassRole.navigation,
                      borderRadius: BorderRadius.circular(24),
                      child: SizedBox(
                        width: 48,
                        height: 48,
                        child: PopupMenuButton<String>(
                          tooltip: 'Conversation options',
                          icon: const Icon(Icons.more_horiz),
                          enabled:
                              !_generating &&
                              !_loading &&
                              _conversation != null,
                          shape: RoundedRectangleBorder(
                            borderRadius: BorderRadius.circular(
                              tokens.radii.card,
                            ),
                          ),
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
                            }
                          },
                          itemBuilder: (context) => const [
                            PopupMenuItem(
                              value: 'scene_state',
                              child: Row(
                                children: [
                                  Icon(Icons.wb_twilight_outlined, size: 20),
                                  SizedBox(width: 12),
                                  Expanded(child: Text('Scene State')),
                                ],
                              ),
                            ),
                            PopupMenuItem(
                              value: 'prompt_preview',
                              child: Row(
                                children: [
                                  Icon(Icons.preview_outlined, size: 20),
                                  SizedBox(width: 12),
                                  Expanded(child: Text('Prompt Preview')),
                                ],
                              ),
                            ),
                            PopupMenuItem(
                              value: 'settings',
                              child: Row(
                                children: [
                                  Icon(Icons.settings_outlined, size: 20),
                                  SizedBox(width: 12),
                                  Expanded(
                                    child: Text('Conversation Settings'),
                                  ),
                                ],
                              ),
                            ),
                            PopupMenuItem(
                              value: 'export',
                              child: Row(
                                children: [
                                  Icon(Icons.ios_share, size: 20),
                                  SizedBox(width: 12),
                                  Expanded(child: Text('Export Conversation')),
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
              child: FloatingActionButton.small(
                heroTag: 'chat_scroll_to_bottom',
                onPressed: _scrollToBottomManual,
                tooltip: 'Scroll to bottom',
                child: const Icon(Icons.arrow_downward, size: 18),
              ),
            ),
          Positioned(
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
                      if (_modelTasks.suggestions case final suggestions?)
                        if (_messages.isNotEmpty &&
                            _messages.last.id == suggestions.anchorMessageId)
                          ChatSuggestionChips(
                            key: ValueKey(suggestions.anchorMessageId),
                            suggestions: suggestions.suggestions,
                            composer: _composer,
                            status: suggestions.status,
                          ),
                    if (!_generating && _modelTasks.busy)
                      const LinearProgressIndicator(minHeight: 2),
                    if (!_generating && _modelTasks.error != null)
                      Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 16),
                        child: Text(
                          _modelTasks.error!,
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
                    ),
                  ],
                ),
              ),
            ),
          ),
        ],
      ),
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
