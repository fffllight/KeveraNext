import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:image_picker/image_picker.dart';
import 'package:kevera_next/conversation_list_page.dart';
import 'package:kevera_next/conversation_profile_dialog.dart';
import 'package:kevera_next/document_platform_bridge.dart';
import 'package:kevera_next/frame_event_coalescer.dart';
import 'package:kevera_next/generation_platform_bridge.dart';
import 'package:kevera_next/generation_presentation.dart';
import 'package:kevera_next/provider_credentials.dart';
import 'package:kevera_next/rp_library_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/src/rust/frb_generated.dart';
import 'package:path_provider/path_provider.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  try {
    await RustLib.init();
    final dataDirectory = await getApplicationSupportDirectory();
    final core = await KeveraCore.open(
      dataDirectory: dataDirectory.path,
      enableDebugTools: kDebugMode,
    );
    final credentialStore = ProviderCredentialStore();
    try {
      final selected = await credentialStore.readSelectedKind();
      final saved = await credentialStore.read(selected);
      if (saved != null) {
        switch (selected) {
          case StoredProviderKind.openAiCompatible:
            await core.configureOpenAiCompatible(
              baseUrl: saved.baseUrl,
              apiKey: saved.apiKey,
              model: saved.model,
              allowInsecureHttp: saved.allowInsecureHttp,
            );
          case StoredProviderKind.gemini:
            await core.configureGemini(
              apiKey: saved.apiKey,
              model: saved.model,
            );
          case StoredProviderKind.mock:
            break;
        }
      }
    } on Object {
      // Secure-storage failure must not prevent access to local conversations.
    }
    runApp(KeveraApp(core: core, credentialStore: credentialStore));
  } on Object {
    runApp(const KeveraBootstrapFailure());
  }
}

class KeveraApp extends StatelessWidget {
  const KeveraApp({
    required this.core,
    required this.credentialStore,
    super.key,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Kevera Next',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        colorScheme: ColorScheme.fromSeed(seedColor: const Color(0xff6750a4)),
        useMaterial3: true,
      ),
      home: ConversationListPage(core: core, credentialStore: credentialStore),
    );
  }
}

class KeveraBootstrapFailure extends StatelessWidget {
  const KeveraBootstrapFailure({super.key});

  @override
  Widget build(BuildContext context) {
    return const MaterialApp(
      home: Scaffold(
        body: SafeArea(
          child: Center(
            child: Padding(
              padding: EdgeInsets.all(24),
              child: Text(
                'Kevera could not open local storage. Restart the app to try again.',
                textAlign: TextAlign.center,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _RetainedAsset {
  const _RetainedAsset({required this.assetId, required this.displayPath});

  final String assetId;
  final String displayPath;
}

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
    super.key,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;
  final String? initialConversationId;

  @override
  State<ChatPage> createState() => _ChatPageState();
}

class _ChatPageState extends State<ChatPage> {
  final _composer = TextEditingController();
  final _composerFocus = FocusNode();
  final _scrollController = ScrollController();

  late final FrameEventCoalescer<GenerationEvent> _eventCoalescer;
  StreamSubscription<GenerationEvent>? _generationSubscription;
  List<ConversationView> _conversations = const [];
  List<MessageView> _messages = const [];
  ConversationView? _conversation;
  ProviderSummaryView? _providerSummary;
  McpStatusView? _mcpStatus;
  String? _generationId;
  String? _assistantMessageId;
  String _liveReasoning = '';
  String _liveText = '';
  String? _liveToolName;
  ToolStateView? _liveToolState;
  String? _liveError;
  final List<String> _pendingImagePaths = [];
  String? _editingMessageId;
  List<_RetainedAsset> _retainedAssets = [];
  bool _loading = true;
  bool _generating = false;
  _PendingSubmission? _pendingSubmission;
  final _presentationProjector = const GenerationPresentationProjector();
  GenerationPresentation? _currentPresentation;
  int _projectionEpoch = 0;
  int _reloadRevision = 0;

  @override
  void initState() {
    super.initState();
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

  @override
  void dispose() {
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
      final providerSummary = await widget.core.providerSummary();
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
      if (!mounted || projectionEpoch != _projectionEpoch) {
        return;
      }
      setState(() {
        _conversations = conversations;
        _conversation = conversation;
        _providerSummary = providerSummary;
        _mcpStatus = mcpStatus;
        _messages = messages;
        _loading = false;
      });
      if (mcpStatus.enabled) {
        unawaited(_restoreMcpConnection());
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

  Future<void> _createConversation() async {
    if (_generating) {
      return;
    }
    final projectionEpoch = ++_projectionEpoch;
    try {
      final conversation = await widget.core.createConversation(
        title: 'New chat',
      );
      final conversations = await widget.core.listConversations();
      if (!mounted || projectionEpoch != _projectionEpoch) {
        return;
      }
      setState(() {
        _conversations = conversations;
        _conversation = conversation;
        _messages = const [];
        _loading = false;
        _editingMessageId = null;
        _retainedAssets = [];
        _pendingImagePaths.clear();
        _composer.clear();
        _clearLiveProjection();
      });
    } on Object {
      if (projectionEpoch == _projectionEpoch) {
        _showError('Could not create a conversation.');
      }
    }
  }

  Future<void> _selectConversation(String id) async {
    if (_generating || _conversation?.id == id) {
      return;
    }
    final conversation = _conversations.firstWhere((item) => item.id == id);
    final projectionEpoch = ++_projectionEpoch;
    try {
      final messages = await widget.core.loadMessages(conversationId: id);
      if (!mounted || projectionEpoch != _projectionEpoch) {
        return;
      }
      setState(() {
        _conversation = conversation;
        _messages = messages;
        _editingMessageId = null;
        _retainedAssets = [];
        _pendingImagePaths.clear();
        _composer.clear();
        _clearLiveProjection();
      });
      _scrollAfterLayout();
    } on Object {
      if (projectionEpoch == _projectionEpoch) {
        _showError('Could not load that conversation.');
      }
    }
  }

  Future<void> _deleteCurrentConversation() async {
    final conversation = _conversation;
    if (conversation == null || _generating) {
      return;
    }
    final bool hasTools;
    try {
      hasTools = await _checkToolActivity(conversation.id, null);
    } on Object catch (error) {
      _showError(
        error is CoreError ? error.userMessage : 'Could not verify external tool activity. The conversation was not deleted.',
      );
      return;
    }
    if (!mounted) {
      return;
    }
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Delete conversation?'),
        content: Text(
          hasTools
              ? 'This will delete the conversation and all of its associated attachments.\n\nExternal tool actions that already happened will not be undone.'
              : 'This will delete the conversation and all of its associated attachments.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          TextButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(
              'Delete',
              style: TextStyle(color: Theme.of(context).colorScheme.error),
            ),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) {
      return;
    }
    try {
      await widget.core.deleteConversation(conversationId: conversation.id);
      final list = await widget.core.listConversations();
      if (!mounted) {
        return;
      }
      setState(() {
        _conversations = list;
        _editingMessageId = null;
        _retainedAssets = [];
        _pendingImagePaths.clear();
        _composer.clear();
      });
      if (list.isNotEmpty) {
        await _selectConversation(list.first.id);
      } else {
        await _createConversation();
      }
    } on Object catch (e) {
      _showError('Could not delete conversation: $e');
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
    final retained = <_RetainedAsset>[];
    var text = '';
    for (final part in message.parts) {
      if (part.kind == MessagePartKindView.text && part.text != null) {
        text = part.text!;
      } else if (part.kind == MessagePartKindView.image &&
          part.assetId != null &&
          part.reference != null) {
        retained.add(
          _RetainedAsset(assetId: part.assetId!, displayPath: part.reference!),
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
      final input = await showDialog<_ProviderSettingsInput>(
        context: context,
        builder: (context) => _ProviderSettingsDialog(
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
      final summary = switch (input.kind) {
        ProviderKindView.mock => await widget.core.useMockProvider(),
        ProviderKindView.openAiCompatible =>
          await widget.core.configureOpenAiCompatible(
            baseUrl: input.baseUrl,
            apiKey: apiKey,
            model: input.model,
            allowInsecureHttp: input.allowInsecureHttp,
          ),
        ProviderKindView.gemini => await widget.core.configureGemini(
          apiKey: apiKey,
          model: input.model,
        ),
      };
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
          ),
        );
      }
      if (!mounted) {
        return;
      }
      setState(() => _providerSummary = summary);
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
      final status = await widget.core.connectMcp();
      if (mounted) {
        setState(() => _mcpStatus = status);
      }
    } on Object {
      final status = await widget.core.mcpStatus();
      if (mounted) {
        setState(() => _mcpStatus = status);
      }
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
      final input = await showDialog<_McpSettingsInput>(
        context: context,
        builder: (context) => _McpSettingsDialog(current: current),
      );
      if (input == null) {
        return;
      }
      McpStatusView status;
      if (input.disconnect) {
        status = await widget.core.disconnectMcp();
      } else {
        status = await widget.core.configureMcp(
          enabled: input.enabled,
          serverUrl: input.serverUrl,
          allowInsecureHttp: input.allowInsecureHttp,
        );
        if (input.enabled) {
          status = await widget.core.connectMcp();
        }
      }
      if (mounted) {
        setState(() => _mcpStatus = status);
      }
    } on Object catch (error) {
      final status = await widget.core.mcpStatus();
      if (mounted) {
        setState(() => _mcpStatus = status);
      }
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

    final format = await showDialog<ExportFormatView>(
      context: context,
      builder: (context) => SimpleDialog(
        title: const Text('Export conversation'),
        children: [
          SimpleDialogOption(
            onPressed: () =>
                Navigator.of(context).pop(ExportFormatView.markdown),
            child: const Padding(
              padding: EdgeInsets.symmetric(vertical: 8),
              child: Row(
                children: [
                  Icon(Icons.description_outlined),
                  SizedBox(width: 12),
                  Text('Markdown (.md)'),
                ],
              ),
            ),
          ),
          SimpleDialogOption(
            onPressed: () => Navigator.of(context).pop(ExportFormatView.json),
            child: const Padding(
              padding: EdgeInsets.symmetric(vertical: 8),
              child: Row(
                children: [
                  Icon(Icons.data_object_outlined),
                  SizedBox(width: 12),
                  Text('JSON (.json)'),
                ],
              ),
            ),
          ),
        ],
      ),
    );

    if (format == null || !mounted) return;

    PreparedExportView? prepared;
    try {
      prepared = await widget.core.prepareConversationExport(
        conversationId: conversation.id,
        format: format,
      );

      final saved = await DocumentPlatformBridge.instance.saveDocument(
        sourcePath: prepared.localPath,
        suggestedName: prepared.suggestedFilename,
        mimeType: prepared.mimeType,
      );

      if (saved && mounted) {
        ScaffoldMessenger.of(
          context,
        ).showSnackBar(const SnackBar(content: Text('Conversation exported')));
      }
    } on CoreError catch (e) {
      if (!mounted) return;
      if (e.kind == CoreErrorKind.conversationBusy) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text('A generation is running. Stop it before exporting.'),
          ),
        );
      } else {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Could not export conversation: ${e.userMessage}'),
          ),
        );
      }
    } on Object catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text('Could not export conversation: $e')),
      );
    } finally {
      if (prepared != null) {
        unawaited(
          widget.core.cleanupPreparedFile(localPath: prepared.localPath),
        );
      }
    }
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
            final index = _conversations.indexWhere((c) => c.id == updated.id);
            if (index != -1) {
              _conversations[index] = updated;
            }
          });
        },
      ),
    );
  }

  Future<void> _showRpLibrary() async {
    FocusManager.instance.primaryFocus?.unfocus();
    await Navigator.of(context).push<void>(
      MaterialPageRoute(builder: (context) => RpLibraryPage(core: widget.core)),
    );
    if (!mounted) {
      return;
    }
    final conversations = await widget.core.listConversations();
    if (!mounted) {
      return;
    }
    setState(() {
      _conversations = conversations;
      if (_conversation != null) {
        _conversation = conversations.firstWhere(
          (c) => c.id == _conversation!.id,
          orElse: () => _conversation!,
        );
      }
    });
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
      if (!mounted ||
          _conversation?.id != conversation.id ||
          projectionEpoch != _projectionEpoch ||
          reloadRevision != _reloadRevision) {
        return;
      }
      setState(() {
        _messages = messages;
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
  }

  void _showError(String message) {
    if (!mounted) {
      return;
    }
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }

  void _scrollAfterLayout() {
    SchedulerBinding.instance.addPostFrameCallback((_) {
      if (!_scrollController.hasClients) {
        return;
      }
      _scrollController.animateTo(
        _scrollController.position.maxScrollExtent,
        duration: const Duration(milliseconds: 180),
        curve: Curves.easeOut,
      );
    });
  }

  @override
  Widget build(BuildContext context) {
    final conversation = _conversation;
    return Scaffold(
      appBar: AppBar(
        title: Text(conversation?.title ?? 'Kevera Next'),
        actions: [
          IconButton(
            tooltip: 'Conversation profile',
            onPressed: _generating ? null : _showConversationProfile,
            icon: const Icon(Icons.badge_outlined),
          ),
          IconButton(
            tooltip: 'RP Library',
            onPressed: _showRpLibrary,
            icon: const Icon(Icons.auto_stories_outlined),
          ),
          IconButton(
            tooltip: _mcpTooltip,
            onPressed: _generating ? null : _showMcpSettings,
            icon: const Icon(Icons.hub_outlined),
          ),
          IconButton(
            tooltip: _providerSummary == null
                ? 'Provider Settings'
                : (_providerSummary!.kind == ProviderKindView.mock
                      ? 'Provider: Mock'
                      : 'Provider: ${_providerSummary!.model}'),
            onPressed: _generating ? null : _showProviderSettings,
            icon: const Icon(Icons.settings_outlined),
          ),
          PopupMenuButton<String>(
            enabled: !_generating && !_loading,
            tooltip: 'Conversations',
            onSelected: (value) {
              if (value == '__new__') {
                unawaited(_createConversation());
              } else if (value == '__delete__') {
                unawaited(_deleteCurrentConversation());
              } else {
                unawaited(_selectConversation(value));
              }
            },
            itemBuilder: (context) => [
              for (final item in _conversations)
                PopupMenuItem(
                  value: item.id,
                  child: Row(
                    children: [
                      if (item.id == _conversation?.id)
                        const Icon(Icons.check, size: 16)
                      else
                        const SizedBox(width: 16),
                      const SizedBox(width: 8),
                      Expanded(child: Text(item.title)),
                    ],
                  ),
                ),
              const PopupMenuDivider(),
              const PopupMenuItem(value: '__new__', child: Text('New chat')),
              if (_conversation != null) ...[
                const PopupMenuDivider(),
                PopupMenuItem(
                  value: '__delete__',
                  child: Text(
                    'Delete chat',
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.error,
                    ),
                  ),
                ),
              ],
            ],
            icon: const Icon(Icons.chat_bubble_outline),
          ),
          PopupMenuButton<String>(
            enabled: !_generating && !_loading && _conversation != null,
            tooltip: 'More options',
            icon: const Icon(Icons.more_vert),
            onSelected: (value) {
              if (value == '__export__') {
                unawaited(_exportConversation());
              }
            },
            itemBuilder: (context) => [
              const PopupMenuItem(
                value: '__export__',
                child: Row(
                  children: [
                    Icon(Icons.ios_share, size: 18),
                    SizedBox(width: 8),
                    Text('Export'),
                  ],
                ),
              ),
            ],
          ),
        ],
      ),
      body: SafeArea(
        child: Column(
          children: [
            Expanded(child: _buildMessages()),
            const Divider(height: 1),
            _buildComposer(),
          ],
        ),
      ),
    );
  }

  Widget _buildMessages() {
    if (_loading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (_messages.isEmpty && !_generating && _liveError == null) {
      return const Center(
        child: Padding(
          padding: EdgeInsets.all(24),
          child: Text(
            'Send a message to exercise the Rust generation and persistence loop.',
            textAlign: TextAlign.center,
          ),
        ),
      );
    }
    final actionsEnabled = !_generating && !_loading;
    return ListView.builder(
      controller: _scrollController,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 16),
      itemCount: _messages.length,
      itemBuilder: (context, index) {
        final message = _messages[index];
        return _MessageBubble(
          message: message,
          liveAssistantId: _assistantMessageId,
          liveReasoning: _liveReasoning,
          liveText: _liveText,
          liveToolName: _liveToolName,
          liveToolState: _liveToolState,
          liveError: _liveError,
          actionsEnabled: actionsEnabled,
          onEdit: message.role == MessageRoleView.user
              ? () => _startEditing(message)
              : null,
          onRegenerate: message.role == MessageRoleView.assistant
              ? () => _regenerateAssistant(message)
              : null,
          onRetry: message.role == MessageRoleView.assistant
              ? () => _retryGeneration(message)
              : null,
          onDelete: () => _deleteMessageAndSubsequent(message),
        );
      },
    );
  }

  Widget _buildComposer() {
    final isEditing = _editingMessageId != null;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (isEditing)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
            color: Theme.of(context).colorScheme.surfaceContainerHigh,
            child: Row(
              children: [
                const Icon(Icons.edit_outlined, size: 16),
                const SizedBox(width: 8),
                const Expanded(
                  child: Text(
                    'Editing message',
                    style: TextStyle(fontSize: 13, fontWeight: FontWeight.bold),
                  ),
                ),
                TextButton(
                  onPressed: _generating ? null : _cancelEditing,
                  child: const Text('Cancel'),
                ),
                if (!_generating)
                  TextButton(
                    onPressed: () => _submitEdit(regenerate: false),
                    child: const Text('Save only'),
                  ),
              ],
            ),
          ),
        if (_retainedAssets.isNotEmpty || _pendingImagePaths.isNotEmpty)
          Container(
            height: 76,
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
            child: ListView(
              scrollDirection: Axis.horizontal,
              children: [
                for (int i = 0; i < _retainedAssets.length; i++) ...[
                  _buildThumbnail(
                    file: File(_retainedAssets[i].displayPath),
                    onRemove: () {
                      setState(() {
                        _retainedAssets.removeAt(i);
                      });
                    },
                  ),
                  const SizedBox(width: 8),
                ],
                for (int i = 0; i < _pendingImagePaths.length; i++) ...[
                  _buildThumbnail(
                    file: File(_pendingImagePaths[i]),
                    onRemove: () {
                      setState(() {
                        _pendingImagePaths.removeAt(i);
                      });
                    },
                  ),
                  const SizedBox(width: 8),
                ],
              ],
            ),
          ),
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 4, 12, 12),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              IconButton(
                tooltip: 'Attach images',
                onPressed: _generating || _loading ? null : _pickImages,
                icon: const Icon(Icons.add_photo_alternate_outlined),
              ),
              const SizedBox(width: 4),
              Expanded(
                child: TextField(
                  controller: _composer,
                  focusNode: _composerFocus,
                  enabled: !_loading,
                  minLines: 1,
                  maxLines: 5,
                  textInputAction: TextInputAction.newline,
                  decoration: InputDecoration(
                    hintText: isEditing ? 'Edit message…' : 'Message',
                    border: const OutlineInputBorder(),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              IconButton.filled(
                tooltip: _generating
                    ? 'Stop'
                    : isEditing
                    ? 'Save & Regenerate'
                    : 'Send',
                onPressed: _generating
                    ? _cancelGeneration
                    : isEditing
                    ? () => _submitEdit(regenerate: true)
                    : _sendMessage,
                icon: Icon(
                  _generating
                      ? Icons.stop
                      : isEditing
                      ? Icons.check
                      : Icons.arrow_upward,
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _buildThumbnail({required File file, required VoidCallback onRemove}) {
    return Stack(
      clipBehavior: Clip.none,
      children: [
        ClipRRect(
          borderRadius: BorderRadius.circular(8),
          child: Image.file(
            file,
            width: 64,
            height: 64,
            fit: BoxFit.cover,
            errorBuilder: (_, _, _) => Container(
              width: 64,
              height: 64,
              color: Theme.of(context).colorScheme.surfaceContainerHighest,
              child: const Icon(Icons.broken_image, size: 24),
            ),
          ),
        ),
        Positioned(
          top: -6,
          right: -6,
          child: GestureDetector(
            onTap: onRemove,
            child: Container(
              decoration: BoxDecoration(
                color: Theme.of(context).colorScheme.surface,
                shape: BoxShape.circle,
                border: Border.all(
                  color: Theme.of(context).colorScheme.outlineVariant,
                ),
              ),
              padding: const EdgeInsets.all(2),
              child: Icon(
                Icons.close,
                size: 14,
                color: Theme.of(context).colorScheme.onSurface,
              ),
            ),
          ),
        ),
      ],
    );
  }

  String get _mcpTooltip {
    final status = _mcpStatus;
    if (status == null || !status.enabled) {
      return 'MCP: Disabled';
    }
    return switch (status.state) {
      McpConnectionStateView.connected =>
        'MCP: Connected — ${status.toolCount} tools',
      McpConnectionStateView.connecting => 'MCP: Connecting',
      McpConnectionStateView.error => 'MCP: Error',
      McpConnectionStateView.disconnected => 'MCP: Disconnected',
      McpConnectionStateView.disabled => 'MCP: Disabled',
    };
  }
}

class _McpSettingsInput {
  const _McpSettingsInput({
    required this.enabled,
    required this.serverUrl,
    required this.disconnect,
    this.allowInsecureHttp = false,
  });

  final bool enabled;
  final String serverUrl;
  final bool disconnect;
  final bool allowInsecureHttp;
}

class _McpSettingsDialog extends StatefulWidget {
  const _McpSettingsDialog({required this.current});

  final McpStatusView current;

  @override
  State<_McpSettingsDialog> createState() => _McpSettingsDialogState();
}

class _McpSettingsDialogState extends State<_McpSettingsDialog> {
  late bool _enabled;
  late final TextEditingController _serverUrl;
  late bool _allowInsecureHttp;

  @override
  void initState() {
    super.initState();
    _enabled = widget.current.enabled;
    _serverUrl = TextEditingController(text: widget.current.serverUrl);
    _allowInsecureHttp = widget.current.allowInsecureHttp;
  }

  @override
  void dispose() {
    _serverUrl.dispose();
    super.dispose();
  }

  String get _statusText => switch (widget.current.state) {
    McpConnectionStateView.disabled => 'Disabled',
    McpConnectionStateView.disconnected => 'Disconnected',
    McpConnectionStateView.connecting => 'Connecting…',
    McpConnectionStateView.connected =>
      'Connected — ${widget.current.toolCount} tools${widget.current.protocolVersion == null ? '' : ' — MCP ${widget.current.protocolVersion}'}',
    McpConnectionStateView.error => widget.current.error ?? 'Connection failed',
  };

  @override
  Widget build(BuildContext context) {
    final canSave = !_enabled || _serverUrl.text.trim().isNotEmpty;
    return AlertDialog(
      title: const Text('MCP'),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: const Text('Enabled'),
              value: _enabled,
              onChanged: (value) => setState(() => _enabled = value),
            ),
            const SizedBox(height: 8),
            TextField(
              controller: _serverUrl,
              enabled: _enabled,
              keyboardType: TextInputType.url,
              autocorrect: false,
              onChanged: (_) => setState(() {}),
              decoration: const InputDecoration(
                labelText: 'Streamable HTTP server URL',
                hintText: 'http://10.0.2.2:8000/mcp',
                border: OutlineInputBorder(),
              ),
            ),
            if (_enabled)
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                dense: true,
                title: const Text('Allow insecure HTTP'),
                subtitle: _allowInsecureHttp
                    ? Text(
                        'MCP traffic will not be encrypted.',
                        style: TextStyle(
                          color: Theme.of(context).colorScheme.error,
                        ),
                      )
                    : null,
                value: _allowInsecureHttp,
                onChanged: (v) =>
                    setState(() => _allowInsecureHttp = v ?? false),
              ),
            const SizedBox(height: 12),
            Text(_statusText, style: Theme.of(context).textTheme.bodySmall),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
        if (widget.current.state == McpConnectionStateView.connected)
          TextButton(
            onPressed: () => Navigator.pop(
              context,
              _McpSettingsInput(
                enabled: widget.current.enabled,
                serverUrl: widget.current.serverUrl,
                disconnect: true,
              ),
            ),
            child: const Text('Disconnect'),
          ),
        FilledButton(
          onPressed: canSave
              ? () => Navigator.pop(
                  context,
                  _McpSettingsInput(
                    enabled: _enabled,
                    serverUrl: _serverUrl.text.trim(),
                    disconnect: false,
                    allowInsecureHttp: _allowInsecureHttp,
                  ),
                )
              : null,
          child: Text(_enabled ? 'Save & connect' : 'Save'),
        ),
      ],
    );
  }
}

class _ProviderSettingsInput {
  const _ProviderSettingsInput({
    required this.kind,
    required this.baseUrl,
    required this.apiKey,
    required this.model,
    this.allowInsecureHttp = false,
  });

  final ProviderKindView kind;
  final String baseUrl;
  final String apiKey;
  final String model;
  final bool allowInsecureHttp;
}

class _ProviderSettingsDialog extends StatefulWidget {
  const _ProviderSettingsDialog({
    required this.current,
    required this.storedOpenAi,
    required this.storedGemini,
  });

  final ProviderSummaryView current;
  final StoredProviderConfig? storedOpenAi;
  final StoredProviderConfig? storedGemini;

  @override
  State<_ProviderSettingsDialog> createState() =>
      _ProviderSettingsDialogState();
}

class _ProviderSettingsDialogState extends State<_ProviderSettingsDialog> {
  late ProviderKindView _kind;
  late final TextEditingController _baseUrl;
  late final TextEditingController _apiKey;
  late final TextEditingController _model;
  bool _allowInsecureHttp = false;

  @override
  void initState() {
    super.initState();
    _kind = widget.current.kind;
    _baseUrl = TextEditingController(
      text:
          widget.current.baseUrl ??
          widget.storedOpenAi?.baseUrl ??
          ProviderCredentialStore.defaultOpenAiBaseUrl,
    );
    _apiKey = TextEditingController();
    _model = TextEditingController(
      text: switch (widget.current.kind) {
        ProviderKindView.openAiCompatible => widget.current.model,
        ProviderKindView.gemini => widget.current.model,
        ProviderKindView.mock => ProviderCredentialStore.defaultOpenAiModel,
      },
    );
    _allowInsecureHttp = widget.storedOpenAi?.allowInsecureHttp ?? false;
  }

  @override
  void dispose() {
    _baseUrl.dispose();
    _apiKey.dispose();
    _model.dispose();
    super.dispose();
  }

  StoredProviderConfig? get _storedForKind => switch (_kind) {
    ProviderKindView.openAiCompatible => widget.storedOpenAi,
    ProviderKindView.gemini => widget.storedGemini,
    ProviderKindView.mock => null,
  };

  bool get _canSave {
    if (_kind == ProviderKindView.mock) {
      return true;
    }
    final endpointReady =
        _kind != ProviderKindView.openAiCompatible ||
        _baseUrl.text.trim().isNotEmpty;
    return endpointReady &&
        (_apiKey.text.trim().isNotEmpty || _storedForKind != null) &&
        _model.text.trim().isNotEmpty;
  }

  void _selectKind(ProviderKindView kind) {
    final stored = switch (kind) {
      ProviderKindView.openAiCompatible => widget.storedOpenAi,
      ProviderKindView.gemini => widget.storedGemini,
      ProviderKindView.mock => null,
    };
    setState(() {
      _kind = kind;
      _apiKey.clear();
      if (kind == ProviderKindView.openAiCompatible) {
        _baseUrl.text =
            stored?.baseUrl ?? ProviderCredentialStore.defaultOpenAiBaseUrl;
        _model.text =
            stored?.model ?? ProviderCredentialStore.defaultOpenAiModel;
      } else if (kind == ProviderKindView.gemini) {
        _model.text =
            stored?.model ?? ProviderCredentialStore.defaultGeminiModel;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Provider'),
      content: SingleChildScrollView(
        child: SizedBox(
          width: 420,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SegmentedButton<ProviderKindView>(
                segments: const [
                  ButtonSegment(
                    value: ProviderKindView.mock,
                    label: Text('Mock'),
                  ),
                  ButtonSegment(
                    value: ProviderKindView.openAiCompatible,
                    label: Text('OpenAI'),
                  ),
                  ButtonSegment(
                    value: ProviderKindView.gemini,
                    label: Text('Gemini'),
                  ),
                ],
                selected: {_kind},
                onSelectionChanged: (selection) {
                  _selectKind(selection.single);
                },
              ),
              if (_kind == ProviderKindView.openAiCompatible) ...[
                const SizedBox(height: 16),
                TextField(
                  controller: _baseUrl,
                  keyboardType: TextInputType.url,
                  autocorrect: false,
                  onChanged: (_) => setState(() {}),
                  decoration: const InputDecoration(
                    labelText: 'API root',
                    hintText: 'https://api.openai.com/v1',
                    border: OutlineInputBorder(),
                  ),
                ),
                CheckboxListTile(
                  contentPadding: EdgeInsets.zero,
                  dense: true,
                  title: const Text('Allow insecure HTTP'),
                  subtitle: _allowInsecureHttp
                      ? Text(
                          'API key will be sent in cleartext.',
                          style: TextStyle(
                            color: Theme.of(context).colorScheme.error,
                          ),
                        )
                      : null,
                  value: _allowInsecureHttp,
                  onChanged: (v) =>
                      setState(() => _allowInsecureHttp = v ?? false),
                ),
              ],
              if (_kind != ProviderKindView.mock) ...[
                const SizedBox(height: 12),
                TextField(
                  controller: _apiKey,
                  obscureText: true,
                  autocorrect: false,
                  enableSuggestions: false,
                  onChanged: (_) => setState(() {}),
                  decoration: const InputDecoration(
                    labelText: 'API key (leave blank to keep saved key)',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 12),
                TextField(
                  controller: _model,
                  autocorrect: false,
                  onChanged: (_) => setState(() {}),
                  decoration: const InputDecoration(
                    labelText: 'Model',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 8),
                Text(
                  _kind == ProviderKindView.gemini
                      ? 'Gemini uses the native Interactions API. The key is kept in Android secure storage.'
                      : 'The API key is stored with Android secure storage and is never written to SQLite.',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              ],
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: _canSave
              ? () => Navigator.pop(
                  context,
                  _ProviderSettingsInput(
                    kind: _kind,
                    baseUrl: _baseUrl.text.trim(),
                    apiKey: _apiKey.text.trim(),
                    model: _model.text.trim(),
                    allowInsecureHttp: _allowInsecureHttp,
                  ),
                )
              : null,
          child: const Text('Use provider'),
        ),
      ],
    );
  }
}

@visibleForTesting
class MessageBubbleForTesting extends StatelessWidget {
  const MessageBubbleForTesting({
    required this.message,
    this.actionsEnabled = true,
    this.onEdit,
    this.onRegenerate,
    this.onRetry,
    this.onDelete,
    super.key,
  });

  final MessageView message;
  final bool actionsEnabled;
  final VoidCallback? onEdit;
  final VoidCallback? onRegenerate;
  final VoidCallback? onRetry;
  final VoidCallback? onDelete;

  @override
  Widget build(BuildContext context) {
    return _MessageBubble(
      message: message,
      liveAssistantId: null,
      liveReasoning: '',
      liveText: '',
      liveToolName: null,
      liveToolState: null,
      liveError: null,
      actionsEnabled: actionsEnabled,
      onEdit: onEdit,
      onRegenerate: onRegenerate,
      onRetry: onRetry,
      onDelete: onDelete,
    );
  }
}

class _MessageBubble extends StatelessWidget {
  const _MessageBubble({
    required this.message,
    required this.liveAssistantId,
    required this.liveReasoning,
    required this.liveText,
    required this.liveToolName,
    required this.liveToolState,
    required this.liveError,
    required this.actionsEnabled,
    this.onEdit,
    this.onRegenerate,
    this.onRetry,
    this.onDelete,
  });

  final MessageView message;
  final String? liveAssistantId;
  final String liveReasoning;
  final String liveText;
  final String? liveToolName;
  final ToolStateView? liveToolState;
  final String? liveError;
  final bool actionsEnabled;
  final VoidCallback? onEdit;
  final VoidCallback? onRegenerate;
  final VoidCallback? onRetry;
  final VoidCallback? onDelete;

  @override
  Widget build(BuildContext context) {
    final isUser = message.role == MessageRoleView.user;
    final isLive = message.id == liveAssistantId;
    final showActions = !isLive;
    final parts = <Widget>[
      for (final part in message.parts) _buildPart(context, part),
      if (isLive && liveReasoning.isNotEmpty)
        _ReasoningPart(text: liveReasoning),
      if (isLive && liveToolName != null && liveToolState != null)
        Text(
          'Tool: $liveToolName — ${switch (liveToolState!) {
            ToolStateView.running => 'Running…',
            ToolStateView.completed => 'Completed',
            ToolStateView.failed => 'Failed',
          }}',
          style: Theme.of(context).textTheme.bodySmall,
        ),
      if (isLive && liveText.isNotEmpty) SelectableText(liveText),
      if (isLive && liveError != null) _ErrorPart(text: liveError!),
      if (isLive &&
          liveReasoning.isEmpty &&
          liveText.isEmpty &&
          liveToolName == null)
        const SizedBox(
          width: 18,
          height: 18,
          child: CircularProgressIndicator(strokeWidth: 2),
        ),
      if (showActions)
        Padding(
          padding: const EdgeInsets.only(top: 4),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (isUser && onEdit != null)
                IconButton(
                  tooltip: 'Edit message',
                  visualDensity: VisualDensity.compact,
                  iconSize: 16,
                  padding: EdgeInsets.zero,
                  constraints: const BoxConstraints(
                    minWidth: 28,
                    minHeight: 28,
                  ),
                  onPressed: actionsEnabled ? onEdit : null,
                  icon: const Icon(Icons.edit_outlined),
                ),
              if (!isUser &&
                  message.status == MessageStatusView.complete &&
                  onRegenerate != null)
                IconButton(
                  tooltip: 'Regenerate',
                  visualDensity: VisualDensity.compact,
                  iconSize: 16,
                  padding: EdgeInsets.zero,
                  constraints: const BoxConstraints(
                    minWidth: 28,
                    minHeight: 28,
                  ),
                  onPressed: actionsEnabled ? onRegenerate : null,
                  icon: const Icon(Icons.refresh),
                ),
              if (!isUser &&
                  (message.status == MessageStatusView.failed ||
                      message.status == MessageStatusView.interrupted ||
                      message.status == MessageStatusView.cancelled) &&
                  onRetry != null)
                FilledButton.tonalIcon(
                  style: FilledButton.styleFrom(
                    visualDensity: VisualDensity.compact,
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 2,
                    ),
                    textStyle: const TextStyle(fontSize: 11),
                  ),
                  onPressed: actionsEnabled ? onRetry : null,
                  icon: const Icon(Icons.replay, size: 14),
                  label: const Text('Retry'),
                ),
              if (onDelete != null)
                IconButton(
                  tooltip: 'Delete from here',
                  visualDensity: VisualDensity.compact,
                  iconSize: 16,
                  padding: EdgeInsets.zero,
                  constraints: const BoxConstraints(
                    minWidth: 28,
                    minHeight: 28,
                  ),
                  onPressed: actionsEnabled ? onDelete : null,
                  icon: const Icon(Icons.delete_outline),
                ),
            ],
          ),
        ),
    ];
    return Align(
      alignment: isUser ? Alignment.centerRight : Alignment.centerLeft,
      child: Container(
        constraints: const BoxConstraints(maxWidth: 560),
        margin: const EdgeInsets.only(bottom: 10),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
        decoration: BoxDecoration(
          color: isUser
              ? Theme.of(context).colorScheme.primaryContainer
              : Theme.of(context).colorScheme.surfaceContainerHighest,
          borderRadius: BorderRadius.circular(18),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: parts,
        ),
      ),
    );
  }

  Widget _buildPart(BuildContext context, MessagePartView part) {
    return switch (part.kind) {
      MessagePartKindView.text => SelectableText(part.text ?? ''),
      MessagePartKindView.nativeReasoning ||
      MessagePartKindView.taggedDraft => _ReasoningPart(text: part.text ?? ''),
      MessagePartKindView.error => _ErrorPart(text: part.text ?? 'Error'),
      MessagePartKindView.image => _buildImagePart(context, part),
      MessagePartKindView.file || MessagePartKindView.reference => Text(
        part.name ?? part.reference ?? 'Attachment',
        style: Theme.of(context).textTheme.bodySmall,
      ),
      MessagePartKindView.toolCall || MessagePartKindView.toolResult => Text(
        part.name ?? 'Tool',
        style: Theme.of(context).textTheme.bodySmall,
      ),
    };
  }

  Widget _buildImagePart(BuildContext context, MessagePartView part) {
    final ref = part.reference;
    if (ref != null && File(ref).existsSync()) {
      return Padding(
        padding: const EdgeInsets.only(bottom: 8),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(12),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 320, maxHeight: 320),
            child: Image.file(
              File(ref),
              fit: BoxFit.cover,
              errorBuilder: (_, _, _) => const _ImageUnavailablePart(),
            ),
          ),
        ),
      );
    }
    return const _ImageUnavailablePart();
  }
}

class _ImageUnavailablePart extends StatelessWidget {
  const _ImageUnavailablePart();

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      margin: const EdgeInsets.only(bottom: 8),
      decoration: BoxDecoration(
        color: Theme.of(context).colorScheme.errorContainer
            .withValues(alpha: 0.4),
        borderRadius: BorderRadius.circular(8),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            Icons.broken_image_outlined,
            size: 18,
            color: Theme.of(context).colorScheme.error,
          ),
          const SizedBox(width: 6),
          Text(
            'Image unavailable',
            style: Theme.of(context).textTheme.bodySmall
                ?.copyWith(color: Theme.of(context).colorScheme.error),
          ),
        ],
      ),
    );
  }
}

class _ReasoningPart extends StatelessWidget {
  const _ReasoningPart({required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: Text(
        text,
        style: Theme.of(context).textTheme.bodySmall?.copyWith(
          color: Theme.of(context).colorScheme.onSurfaceVariant,
          fontStyle: FontStyle.italic,
        ),
      ),
    );
  }
}

class _ErrorPart extends StatelessWidget {
  const _ErrorPart({required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    return Text(
      text,
      style: TextStyle(color: Theme.of(context).colorScheme.error),
    );
  }
}
