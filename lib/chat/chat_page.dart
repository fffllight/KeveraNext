import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:image_picker/image_picker.dart';
import 'package:kevera_next/chat/chat_composer.dart';
import 'package:kevera_next/chat/chat_timeline.dart';
import 'package:kevera_next/chat/conversation_export_dialog.dart';
import 'package:kevera_next/chat/frame_event_coalescer.dart';
import 'package:kevera_next/chat/generation_presentation.dart';
import 'package:kevera_next/chat/swipe_variant_info.dart';
import 'package:kevera_next/platform/generation_platform_bridge.dart';
import 'package:kevera_next/rp/conversation_profile_dialog.dart';
import 'package:kevera_next/rp/prompt_preview_page.dart';
import 'package:kevera_next/settings/mcp_settings_dialog.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/settings/provider_settings_dialog.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/ui_kit/navigation/ke_app_bar.dart';

class _PendingSubmission {
  const _PendingSubmission({
    required this.draftText,
    required this.draftImagePaths,
    this.wasEditing = false,
  });

  final String draftText;
  final List<String> draftImagePaths;
  final bool wasEditing;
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

class _ChatPageState extends State<ChatPage> {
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
  GenerationPresentation? _currentPresentation;
  int _projectionEpoch = 0;
  int _reloadRevision = 0;
  String? _highlightedMessageId;

  @override
  void initState() {
    super.initState();
    _scrollController.addListener(_onScroll);
    _eventCoalescer = FrameEventCoalescer<GenerationEvent>(
      onFlush: _applyGenerationEvents,
    );
    GenerationPlatformBridge.instance.setCancelHandler((generationId) {
      if (_generationId == generationId) {
        unawaited(widget.core.cancelGeneration(generationId: generationId));
      }
    });
    unawaited(_loadInitialConversation());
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
    _scrollController.removeListener(_onScroll);
    GenerationPlatformBridge.instance.setCancelHandler(null);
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
      final mcpStatus = await widget.core.mcpStatus();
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
        _loading = false;
      });
      if (mcpStatus.enabled) {
        unawaited(_restoreMcpConnection());
      }
      if (widget.initialMessageId != null) {
        final targetIndex = messages.indexWhere(
          (m) => m.id == widget.initialMessageId,
        );
        if (targetIndex != -1) {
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
    _generationSubscription = events.listen(
      (event) {
        _handlePresentationEvent(event);
        _eventCoalescer.add(event);
      },
      onError: (Object error, StackTrace stackTrace) {
        if (!mounted || projectionEpoch != _projectionEpoch) {
          return;
        }
        final pending = _pendingSubmission;
        _pendingSubmission = null;
        final generationId = _generationId;
        if (generationId != null) {
          unawaited(
            GenerationPlatformBridge.instance.clearPresentation(generationId),
          );
        }
        setState(() {
          _generating = false;
          _liveError = error is CoreError
              ? error.userMessage
              : 'Could not continue generation.';
          if (pending != null && _composer.text.isEmpty) {
            _composer.text = pending.draftText;
            _pendingImagePaths
              ..clear()
              ..addAll(pending.draftImagePaths);
          }
        });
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
    _pendingSubmission = _PendingSubmission(
      draftText: text,
      draftImagePaths: imagePaths,
    );
    _composer.clear();
    _pendingImagePaths.clear();
    _composerFocus.requestFocus();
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
        wasEditing: true,
      );
      _cancelEditing();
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

  Future<void> _showProviderSettings() async {
    if (_generating) {
      return;
    }
    try {
      final current = await widget.core.providerSummary();
      final storedOpenAi = await widget.credentialStore.read(
        StoredProviderKind.openAiCompatible,
      );
      final storedGemini = await widget.credentialStore.read(
        StoredProviderKind.gemini,
      );
      if (!mounted) {
        return;
      }
      final input = await showDialog<ProviderSettingsInput>(
        context: context,
        builder: (context) => ProviderSettingsDialog(
          current: current,
          storedOpenAi: storedOpenAi,
          storedGemini: storedGemini,
        ),
      );
      if (input == null) {
        return;
      }
      final savedForKind = switch (input.kind) {
        ProviderKindView.openAiCompatible => storedOpenAi,
        ProviderKindView.gemini => storedGemini,
        ProviderKindView.mock => null,
      };
      final apiKey = input.apiKey.isNotEmpty
          ? input.apiKey
          : (savedForKind?.apiKey ?? '');
      switch (input.kind) {
        case ProviderKindView.mock:
          await widget.core.useMockProvider();
        case ProviderKindView.openAiCompatible:
          await widget.core.configureOpenAiCompatible(
            baseUrl: input.baseUrl,
            apiKey: apiKey,
            model: input.model,
            allowInsecureHttp: input.allowInsecureHttp,
          );
        case ProviderKindView.gemini:
          await widget.core.configureGemini(apiKey: apiKey, model: input.model);
      }
      await widget.core.configurePromptBudget(
        contextWindowTokens: input.contextWindowTokens != null
            ? BigInt.from(input.contextWindowTokens!)
            : null,
        responseReserveTokens: input.responseReserveTokens != null
            ? BigInt.from(input.responseReserveTokens!)
            : null,
      );
      if (input.kind == ProviderKindView.mock) {
        await widget.credentialStore.select(StoredProviderKind.mock);
      } else {
        await widget.credentialStore.write(
          StoredProviderConfig(
            kind: input.kind == ProviderKindView.gemini
                ? StoredProviderKind.gemini
                : StoredProviderKind.openAiCompatible,
            baseUrl: input.baseUrl,
            apiKey: apiKey,
            model: input.model,
            allowInsecureHttp: input.allowInsecureHttp,
            contextWindowTokens: input.contextWindowTokens,
            responseReserveTokens: input.responseReserveTokens,
          ),
        );
      }
      if (!mounted) {
        return;
      }
    } on Object catch (error) {
      _showError(
        error is CoreError
            ? error.userMessage
            : 'Could not update the provider configuration.',
      );
    }
  }

  Future<void> _restoreMcpConnection() async {
    try {
      await widget.core.connectMcp();
    } on Object {
      // ignore
    }
  }

  Future<void> _showMcpSettings() async {
    if (_generating) {
      return;
    }
    try {
      final current = await widget.core.mcpStatus();
      if (!mounted) {
        return;
      }
      final input = await showDialog<McpSettingsInput>(
        context: context,
        builder: (context) => McpSettingsDialog(current: current),
      );
      if (input == null) {
        return;
      }
      if (input.disconnect) {
        await widget.core.disconnectMcp();
      } else {
        await widget.core.configureMcp(
          enabled: input.enabled,
          serverUrl: input.serverUrl,
          allowInsecureHttp: input.allowInsecureHttp,
        );
        if (input.enabled) {
          await widget.core.connectMcp();
        }
      }
    } on Object catch (error) {
      _showError(
        error is CoreError
            ? error.userMessage
            : 'Could not update the MCP connection.',
      );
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
        onProfileUpdated: (updated) {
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
        },
      ),
    );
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
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _generating = false;
            shouldReloadMessages = true;
          },
          cancelled: (generationId, assistantMessageId) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _generating = false;
            shouldReloadMessages = true;
          },
          failed: (generationId, assistantMessageId, error) {
            _generationId = generationId;
            _assistantMessageId = assistantMessageId;
            _generating = false;
            _liveError = error.userMessage;
            shouldReloadMessages = true;
          },
        );
      }
    });
    if (shouldReloadMessages) {
      unawaited(
        _reloadMessages(
          clearTerminalProjection: !_generating,
          projectionEpoch: projectionEpoch,
        ),
      );
    }
    _scrollAfterLayout();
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
      final swipeGroups = await widget.core.listSwipeGroups(
        conversationId: conversation.id,
      );
      if (!mounted ||
          _conversation?.id != conversation.id ||
          projectionEpoch != _projectionEpoch ||
          reloadRevision != _reloadRevision) {
        return;
      }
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
      if (widget.initialMessageId != null) {
        final targetIndex = messages.indexWhere(
          (m) => m.id == widget.initialMessageId,
        );
        if (targetIndex != -1) {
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
    } on Object {
      _showError('Could not refresh local messages.');
    }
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

  @override
  Widget build(BuildContext context) {
    final conversation = _conversation;
    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: conversation?.title ?? 'Kevera Next',
        subtitle: _characterName,
        actions: [
          PopupMenuButton<String>(
            enabled: !_generating && !_loading && _conversation != null,
            tooltip: 'More options',
            icon: const Icon(Icons.more_vert),
            onSelected: (value) {
              switch (value) {
                case '__profile__':
                  unawaited(_showConversationProfile());
                case '__prompt_preview__':
                  unawaited(_showPromptPreview());
                case '__export__':
                  unawaited(_exportConversation());
                case '__provider__':
                  unawaited(_showProviderSettings());
                case '__mcp__':
                  unawaited(_showMcpSettings());
              }
            },
            itemBuilder: (context) => const [
              PopupMenuItem(
                value: '__profile__',
                child: Row(
                  children: [
                    Icon(Icons.badge_outlined, size: 18),
                    SizedBox(width: 8),
                    Expanded(child: Text('Conversation profile')),
                  ],
                ),
              ),
              PopupMenuItem(
                value: '__prompt_preview__',
                child: Row(
                  children: [
                    Icon(Icons.preview_outlined, size: 18),
                    SizedBox(width: 8),
                    Expanded(child: Text('Prompt preview')),
                  ],
                ),
              ),
              PopupMenuItem(
                value: '__export__',
                child: Row(
                  children: [
                    Icon(Icons.ios_share, size: 18),
                    SizedBox(width: 8),
                    Expanded(child: Text('Export')),
                  ],
                ),
              ),
              PopupMenuItem(
                value: '__provider__',
                child: Row(
                  children: [
                    Icon(Icons.tune_outlined, size: 18),
                    SizedBox(width: 8),
                    Expanded(child: Text('Provider settings')),
                  ],
                ),
              ),
              PopupMenuItem(
                value: '__mcp__',
                child: Row(
                  children: [
                    Icon(Icons.hub_outlined, size: 18),
                    SizedBox(width: 8),
                    Expanded(child: Text('MCP tools')),
                  ],
                ),
              ),
            ],
          ),
        ],
      ),
      body: Stack(
        children: [
          Column(
            children: [
              Expanded(
                child: ChatTimeline(
                  scrollController: _scrollController,
                  messages: _messages,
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
                onSaveEditAndRegenerate: () => _submitEdit(regenerate: true),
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
          if (!_isNearBottom)
            Positioned(
              right: 16,
              bottom: 80,
              child: FloatingActionButton.small(
                heroTag: 'chat_scroll_to_bottom',
                onPressed: _scrollToBottomManual,
                tooltip: 'Scroll to bottom',
                child: const Icon(Icons.arrow_downward, size: 18),
              ),
            ),
        ],
      ),
    );
  }
}
