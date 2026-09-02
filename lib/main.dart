import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:kevera_next/frame_event_coalescer.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/src/rust/frb_generated.dart';
import 'package:path_provider/path_provider.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  try {
    await RustLib.init();
    final dataDirectory = await getApplicationSupportDirectory();
    final core = await KeveraCore.open(dataDirectory: dataDirectory.path);
    runApp(KeveraApp(core: core));
  } on Object {
    runApp(const KeveraBootstrapFailure());
  }
}

class KeveraApp extends StatelessWidget {
  const KeveraApp({required this.core, super.key});

  final KeveraCore core;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Kevera Next',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        colorScheme: ColorScheme.fromSeed(seedColor: const Color(0xff6750a4)),
        useMaterial3: true,
      ),
      home: ChatPage(core: core),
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

class ChatPage extends StatefulWidget {
  const ChatPage({required this.core, super.key});

  final KeveraCore core;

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
  String? _generationId;
  String? _assistantMessageId;
  String _liveReasoning = '';
  String _liveText = '';
  String? _liveError;
  bool _loading = true;
  bool _generating = false;
  int _projectionEpoch = 0;
  int _reloadRevision = 0;

  @override
  void initState() {
    super.initState();
    _eventCoalescer = FrameEventCoalescer<GenerationEvent>(
      onFlush: _applyGenerationEvents,
    );
    unawaited(_loadInitialConversation());
  }

  @override
  void dispose() {
    final generationId = _generationId;
    if (generationId != null) {
      unawaited(widget.core.cancelGeneration(generationId: generationId));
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
      final conversation = conversations.first;
      final messages = await widget.core.loadMessages(
        conversationId: conversation.id,
      );
      if (!mounted || projectionEpoch != _projectionEpoch) {
        return;
      }
      setState(() {
        _conversations = conversations;
        _conversation = conversation;
        _messages = messages;
        _loading = false;
      });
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
        _clearLiveProjection();
      });
      _scrollAfterLayout();
    } on Object {
      if (projectionEpoch == _projectionEpoch) {
        _showError('Could not load that conversation.');
      }
    }
  }

  void _sendMessage() {
    final conversation = _conversation;
    final text = _composer.text.trim();
    if (conversation == null || text.isEmpty || _generating) {
      return;
    }
    _composer.clear();
    _composerFocus.requestFocus();
    final projectionEpoch = ++_projectionEpoch;
    setState(() {
      _generating = true;
      _clearLiveProjection();
    });
    final events = widget.core.sendMessage(
      conversationId: conversation.id,
      text: text,
    );
    _generationSubscription = events.listen(
      _eventCoalescer.add,
      onError: (Object error, StackTrace stackTrace) {
        if (!mounted || projectionEpoch != _projectionEpoch) {
          return;
        }
        setState(() {
          _generating = false;
          _liveError = error is CoreError
              ? error.userMessage
              : 'Could not continue generation.';
        });
      },
    );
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
          _liveError = null;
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
    _liveError = null;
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
          PopupMenuButton<String>(
            enabled: !_generating && !_loading,
            tooltip: 'Conversations',
            onSelected: (value) {
              if (value == '__new__') {
                unawaited(_createConversation());
              } else {
                unawaited(_selectConversation(value));
              }
            },
            itemBuilder: (context) => [
              for (final item in _conversations)
                PopupMenuItem(value: item.id, child: Text(item.title)),
              const PopupMenuDivider(),
              const PopupMenuItem(value: '__new__', child: Text('New chat')),
            ],
            icon: const Icon(Icons.chat_bubble_outline),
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
    return ListView.builder(
      controller: _scrollController,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 16),
      itemCount: _messages.length,
      itemBuilder: (context, index) => _MessageBubble(
        message: _messages[index],
        liveAssistantId: _assistantMessageId,
        liveReasoning: _liveReasoning,
        liveText: _liveText,
        liveError: _liveError,
      ),
    );
  }

  Widget _buildComposer() {
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 12),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.end,
        children: [
          Expanded(
            child: TextField(
              controller: _composer,
              focusNode: _composerFocus,
              enabled: !_loading,
              minLines: 1,
              maxLines: 5,
              textInputAction: TextInputAction.newline,
              decoration: const InputDecoration(
                hintText: 'Message',
                border: OutlineInputBorder(),
              ),
            ),
          ),
          const SizedBox(width: 8),
          IconButton.filled(
            tooltip: _generating ? 'Stop' : 'Send',
            onPressed: _generating ? _cancelGeneration : _sendMessage,
            icon: Icon(_generating ? Icons.stop : Icons.arrow_upward),
          ),
        ],
      ),
    );
  }
}

class _MessageBubble extends StatelessWidget {
  const _MessageBubble({
    required this.message,
    required this.liveAssistantId,
    required this.liveReasoning,
    required this.liveText,
    required this.liveError,
  });

  final MessageView message;
  final String? liveAssistantId;
  final String liveReasoning;
  final String liveText;
  final String? liveError;

  @override
  Widget build(BuildContext context) {
    final isUser = message.role == MessageRoleView.user;
    final isLive = message.id == liveAssistantId;
    final parts = <Widget>[
      for (final part in message.parts) _buildPart(context, part),
      if (isLive && liveReasoning.isNotEmpty)
        _ReasoningPart(text: liveReasoning),
      if (isLive && liveText.isNotEmpty) SelectableText(liveText),
      if (isLive && liveError != null) _ErrorPart(text: liveError!),
      if (isLive && liveReasoning.isEmpty && liveText.isEmpty)
        const SizedBox(
          width: 18,
          height: 18,
          child: CircularProgressIndicator(strokeWidth: 2),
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
      MessagePartKindView.image ||
      MessagePartKindView.file ||
      MessagePartKindView.reference => Text(
        part.name ?? part.reference ?? 'Attachment',
        style: Theme.of(context).textTheme.bodySmall,
      ),
      MessagePartKindView.toolCall || MessagePartKindView.toolResult => Text(
        part.name ?? 'Tool',
        style: Theme.of(context).textTheme.bodySmall,
      ),
    };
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
