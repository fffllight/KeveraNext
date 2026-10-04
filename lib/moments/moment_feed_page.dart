import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/moments/moment_compose_dialog.dart';
import 'package:kevera_next/moments/moment_jobs_page.dart';
import 'package:kevera_next/moments/moment_repository.dart';
import 'package:kevera_next/moments/moment_settings_page.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/src/rust/moments/domain.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class MomentFeedPage extends StatefulWidget {
  const MomentFeedPage({
    super.key,
    required this.core,
    required this.credentialStore,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;

  @override
  State<MomentFeedPage> createState() => _MomentFeedPageState();
}

class _MomentFeedPageState extends State<MomentFeedPage> {
  late final MomentRepository _repository;
  List<MomentPostView> _posts = [];
  List<CharacterView> _characters = [];
  bool _loading = true;
  int _activeJobsCount = 0;
  int _feedEpoch = 0;
  int _jobsEpoch = 0;
  final Map<String, Future<AssetView?>> _assetLoads = {};

  StreamSubscription<int>? _revisionSub;
  Timer? _jobsPollTimer;

  // Active commenting state
  String? _targetMomentId;
  String? _replyToId;
  String? _replyToAuthorName;
  final TextEditingController _commentController = TextEditingController();
  final FocusNode _commentFocusNode = FocusNode();
  bool _submittingComment = false;

  @override
  void initState() {
    super.initState();
    _repository = MomentRepository(core: widget.core);
    _repository.startWatching();

    _loadData();

    _revisionSub = _repository.revisionStream.listen((_) {
      _loadFeed(silent: true);
      _checkActiveJobs();
    });

    _jobsPollTimer = Timer.periodic(const Duration(seconds: 4), (_) {
      _checkActiveJobs();
    });
  }

  @override
  void dispose() {
    _revisionSub?.cancel();
    _jobsPollTimer?.cancel();
    _repository.dispose();
    _commentController.dispose();
    _commentFocusNode.dispose();
    super.dispose();
  }

  Future<void> _loadData() async {
    setState(() => _loading = true);
    await Future.wait([_loadFeed(), _loadCharacters(), _checkActiveJobs()]);
    if (mounted) setState(() => _loading = false);
  }

  Future<void> _loadFeed({bool silent = false}) async {
    final epoch = ++_feedEpoch;
    if (!silent && mounted) setState(() => _loading = true);
    try {
      final feed = await _repository.core.momentFeed();
      if (mounted && epoch == _feedEpoch) {
        setState(() {
          _posts = feed;
          _loading = false;
        });
      }
    } catch (e) {
      if (mounted && epoch == _feedEpoch) {
        setState(() => _loading = false);
        if (!silent) {
          showKeNotice(
            context,
            e is CoreError
                ? coreErrorMessage(context.l10n, e)
                : context.l10n.loadMomentsFailed,
          );
        }
      }
    }
  }

  Future<void> _loadCharacters() async {
    try {
      final chars = await widget.core.listCharacters();
      if (mounted) {
        setState(() => _characters = chars);
      }
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled('Moments characters', error, stack);
    }
  }

  Future<void> _checkActiveJobs() async {
    final epoch = ++_jobsEpoch;
    try {
      final jobs = await _repository.core.listMomentJobs();
      final count = jobs
          .where((j) => j.state == 'queued' || j.state == 'running')
          .length;
      if (mounted && epoch == _jobsEpoch && _activeJobsCount != count) {
        setState(() => _activeJobsCount = count);
      }
    } on Object catch (error, stack) {
      ApplicationLogCapture.captureHandled('Moments jobs', error, stack);
    }
  }

  void _startComment({
    required String momentId,
    String? replyToId,
    String? replyToName,
  }) {
    setState(() {
      _targetMomentId = momentId;
      _replyToId = replyToId;
      _replyToAuthorName = replyToName;
    });
    _commentFocusNode.requestFocus();
  }

  void _cancelComment() {
    setState(() {
      _targetMomentId = null;
      _replyToId = null;
      _replyToAuthorName = null;
      _commentController.clear();
    });
    _commentFocusNode.unfocus();
  }

  Future<void> _sendComment() async {
    final text = _commentController.text.trim();
    if (text.isEmpty || _targetMomentId == null) return;

    setState(() => _submittingComment = true);
    try {
      await _repository.core.addUserMomentComment(
        momentId: _targetMomentId!,
        body: text,
        replyToId: _replyToId,
      );
      _cancelComment();
      await _loadFeed(silent: true);
    } catch (e) {
      if (mounted) {
        showKeNotice(
          context,
          e is CoreError
              ? coreErrorMessage(context.l10n, e)
              : context.l10n.publishCommentFailed,
        );
      }
    } finally {
      if (mounted) setState(() => _submittingComment = false);
    }
  }

  String _formatTime(int ms) {
    final date = DateTime.fromMillisecondsSinceEpoch(ms);
    final now = DateTime.now();
    final diff = now.difference(date);

    if (diff.inMinutes < 1) return context.l10n.justNow;
    if (diff.inMinutes < 60) return context.l10n.minutesAgo(diff.inMinutes);
    if (diff.inHours < 24) return context.l10n.hoursAgo(diff.inHours);
    if (diff.inDays < 7) return context.l10n.daysAgo(diff.inDays);
    return context.l10n.monthDay(date.month, date.day);
  }

  String _authorName(MomentAuthorView author) {
    return author.when(
      character: (id, name, _) => _displayName(name),
      user: (name) => name,
    );
  }

  String _displayName(String name) =>
      name.isEmpty ? context.l10n.deletedCharacter : name;

  Future<AssetView?> _loadAsset(String assetId) {
    return _assetLoads.putIfAbsent(
      assetId,
      () => _repository.core.getAsset(id: assetId),
    );
  }

  Future<void> _openImages(
    List<MomentImageView> images,
    int initialIndex,
  ) async {
    final targetId = images[initialIndex].assetId;
    final assets = (await Future.wait(
      images.map((image) => _loadAsset(image.assetId)),
    )).whereType<AssetView>().toList();
    if (!mounted || assets.isEmpty) return;
    final targetIndex = assets.indexWhere((asset) => asset.id == targetId);
    await Navigator.of(context).push(
      MaterialPageRoute(
        builder: (_) => _MomentImageViewer(
          assets: assets,
          initialIndex: targetIndex < 0 ? 0 : targetIndex,
        ),
      ),
    );
  }

  void _showInviteDialog(String momentId) {
    final selectedIds = <String>{};
    showDialog(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setDialogState) => KeDialog(
          title: Text(context.l10n.inviteCharacterInteraction),
          content: SingleChildScrollView(
            child: Wrap(
              spacing: 8,
              runSpacing: 4,
              children: _characters.map((c) {
                final isSelected = selectedIds.contains(c.id);
                return KeChip(
                  label: Text(c.name),
                  selected: isSelected,
                  onSelected: (val) {
                    setDialogState(() {
                      if (val) {
                        selectedIds.add(c.id);
                      } else {
                        selectedIds.remove(c.id);
                      }
                    });
                  },
                );
              }).toList(),
            ),
          ),
          actions: [
            KeButton(
              onPressed: () => Navigator.of(ctx).pop(),
              role: KeButtonRole.plain,
              label: context.l10n.cancel,
            ),
            KeButton(
              label: context.l10n.inviteCount(selectedIds.length),
              role: KeButtonRole.primary,
              onPressed: selectedIds.isEmpty
                  ? null
                  : () async {
                      Navigator.of(ctx).pop();
                      try {
                        await _repository.core.inviteMomentReactions(
                          momentId: momentId,
                          audienceIds: selectedIds.toList(),
                        );
                        _checkActiveJobs();
                      } catch (e) {
                        if (mounted) {
                          showKeNotice(
                            context,
                            e is CoreError
                                ? coreErrorMessage(context.l10n, e)
                                : context.l10n.inviteInteractionFailed,
                          );
                        }
                      }
                    },
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: context.l10n.momentsTitle,
        actions: [
          Stack(
            alignment: Alignment.center,
            children: [
              KeIconButton(
                icon: Icons.list_alt_outlined,
                tooltip: context.l10n.momentJobQueue,
                onPressed: () {
                  Navigator.of(context).push(
                    MaterialPageRoute(
                      builder: (_) => MomentJobsPage(repository: _repository),
                    ),
                  );
                },
              ),
              if (_activeJobsCount > 0)
                Positioned(
                  top: 6,
                  right: 6,
                  child: Container(
                    padding: const EdgeInsets.all(4),
                    decoration: BoxDecoration(
                      color: tokens.colors.accent,
                      shape: BoxShape.circle,
                    ),
                    constraints: const BoxConstraints(
                      minWidth: 16,
                      minHeight: 16,
                    ),
                    child: Text(
                      '$_activeJobsCount',
                      style: const TextStyle(
                        color: Colors.white,
                        fontWeight: FontWeight.bold,
                      ),
                      textAlign: TextAlign.center,
                    ),
                  ),
                ),
            ],
          ),
          KeIconButton(
            icon: Icons.add_circle_outline,
            tooltip: context.l10n.publishMoment,
            onPressed: () async {
              final ok = await MomentComposeDialog.show(
                context,
                repository: _repository,
                characters: _characters,
              );
              if (ok == true) {
                _loadFeed(silent: true);
                _checkActiveJobs();
              }
            },
          ),
          KeIconButton(
            icon: Icons.settings_outlined,
            tooltip: context.l10n.momentSettings,
            onPressed: () {
              Navigator.of(context).push(
                MaterialPageRoute(
                  builder: (_) => MomentSettingsPage(
                    repository: _repository,
                    credentialStore: widget.credentialStore,
                  ),
                ),
              );
            },
          ),
        ],
      ),
      body: Stack(
        children: [
          _loading
              ? const Center(child: KeActivityIndicator())
              : _posts.isEmpty
              ? Padding(
                  padding: EdgeInsets.only(
                    top:
                        MediaQuery.viewPaddingOf(context).top +
                        tokens.sizes.navHeight,
                  ),
                  child: KeEmptyState(
                    icon: Icons.bubble_chart_outlined,
                    title: context.l10n.noMoments,
                    message: context.l10n.noMomentsHint,
                    action: KeButton(
                      label: context.l10n.publishFirstMoment,
                      role: KeButtonRole.primary,
                      onPressed: () async {
                        final ok = await MomentComposeDialog.show(
                          context,
                          repository: _repository,
                          characters: _characters,
                        );
                        if (ok == true) {
                          _loadFeed(silent: true);
                        }
                      },
                    ),
                  ),
                )
              : KeRefresh(
                  onRefresh: () async {
                    final s = await _repository.core.getMomentSettings();
                    if (!mounted) return;
                    if (s.pullToPost && context.mounted) {
                      await MomentComposeDialog.show(
                        context,
                        repository: _repository,
                        characters: _characters,
                      );
                    }
                    await _loadFeed(silent: true);
                  },
                  topInset:
                      MediaQuery.viewPaddingOf(context).top +
                      tokens.sizes.navHeight,
                  child: ListView.separated(
                    padding: EdgeInsets.fromLTRB(
                      16,
                      MediaQuery.viewPaddingOf(context).top +
                          tokens.sizes.navHeight +
                          12,
                      16,
                      _targetMomentId != null ? 100 : 32,
                    ),
                    itemCount: _posts.length,
                    separatorBuilder: (_, _) => const SizedBox(height: 16),
                    itemBuilder: (context, index) {
                      return _buildPostCard(_posts[index]);
                    },
                  ),
                ),

          // Bottom Comment Composer Bar
          if (_targetMomentId != null)
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              child: Container(
                padding: EdgeInsets.fromLTRB(
                  16,
                  8,
                  16,
                  MediaQuery.viewPaddingOf(context).bottom + 8,
                ),
                decoration: BoxDecoration(
                  color: tokens.colors.surface,
                  boxShadow: [
                    BoxShadow(
                      color: Colors.black.withValues(alpha: 0.08),
                      blurRadius: 8,
                      offset: const Offset(0, -2),
                    ),
                  ],
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (_replyToAuthorName != null)
                      Row(
                        children: [
                          Text(
                            context.l10n.replyToAuthor(
                              _displayName(_replyToAuthorName!),
                            ),
                            style: tokens.typography.caption.copyWith(
                              color: tokens.colors.accent,
                            ),
                          ),
                          const Spacer(),
                          GestureDetector(
                            onTap: _cancelComment,
                            child: Icon(
                              Icons.close,
                              size: 16,
                              color: tokens.colors.textTertiary,
                            ),
                          ),
                        ],
                      ),
                    Row(
                      children: [
                        Expanded(
                          child: KeTextField(
                            controller: _commentController,
                            focusNode: _commentFocusNode,
                            onSubmitted: (_) => _sendComment(),
                            hintText: _replyToAuthorName != null
                                ? context.l10n.replyContentHint
                                : context.l10n.commentMomentHint,
                          ),
                        ),
                        const SizedBox(width: 8),
                        KeIconButton(
                          icon: _submittingComment
                              ? Icons.hourglass_top
                              : Icons.send,
                          onPressed: _submittingComment ? null : _sendComment,
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildPostCard(MomentPostView post) {
    final tokens = context.keTokens;

    final isCharacter = post.author.when(
      character: (_, _, _) => true,
      user: (_) => false,
    );
    final characterId = post.author.when(
      character: (id, _, _) => id,
      user: (_) => null,
    );
    final avatarAssetId = post.author.when(
      character: (_, _, aid) => aid,
      user: (_) => null,
    );
    final authorName = _authorName(post.author);

    return KeCard(
      padding: const EdgeInsets.all(14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Author header
          Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              CharacterAvatar(
                core: widget.core,
                assetId: avatarAssetId,
                name: authorName,
                size: 40,
                isAssistant: isCharacter,
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      authorName,
                      style: tokens.typography.headline.copyWith(
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                    Text(
                      _formatTime(post.createdAtMs.toInt()),
                      style: tokens.typography.caption.copyWith(
                        color: tokens.colors.textTertiary,
                      ),
                    ),
                  ],
                ),
              ),
              if (post.model != null)
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 2,
                  ),
                  decoration: BoxDecoration(
                    color: tokens.colors.surfaceElevated,
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: Text(
                    post.model!,
                    style: tokens.typography.caption.copyWith(
                      color: tokens.colors.textSecondary,
                    ),
                  ),
                ),
              KeMenuButton<String>(
                icon: const Icon(Icons.more_horiz),
                onSelected: (val) async {
                  if (val == 'invite') {
                    _showInviteDialog(post.id);
                  } else if (val == 'banter') {
                    try {
                      await _repository.core.startMomentBanter(
                        momentId: post.id,
                      );
                      _checkActiveJobs();
                    } catch (e) {
                      if (mounted) {
                        showKeNotice(
                          context,
                          e is CoreError
                              ? coreErrorMessage(context.l10n, e)
                              : context.l10n.startBanterFailed,
                        );
                      }
                    }
                  } else if (val == 'outreach' && characterId != null) {
                    try {
                      await _repository.core.startMomentOutreach(
                        momentId: post.id,
                        characterId: characterId,
                      );
                      _checkActiveJobs();
                      if (mounted) {
                        showKeNotice(context, context.l10n.outreachStarted);
                      }
                    } catch (e) {
                      if (mounted) {
                        showKeNotice(
                          context,
                          e is CoreError
                              ? coreErrorMessage(context.l10n, e)
                              : context.l10n.startOutreachFailed,
                        );
                      }
                    }
                  }
                },
                itemBuilder: (ctx) => [
                  KeMenuItem(
                    value: 'invite',
                    child: Text(context.l10n.inviteCharacterInteraction),
                  ),
                  KeMenuItem(
                    value: 'banter',
                    child: Text(context.l10n.characterBanter),
                  ),
                  if (isCharacter && characterId != null)
                    KeMenuItem(
                      value: 'outreach',
                      child: Text(context.l10n.startOutreach),
                    ),
                ],
              ),
            ],
          ),
          const SizedBox(height: 12),

          // Post Body
          SelectableText(
            selectionControls: cupertinoTextSelectionHandleControls,
            contextMenuBuilder: KeSelectionToolbar.editable,
            magnifierConfiguration: KeSelectionToolbar.magnifierConfiguration,

            post.body,
            style: tokens.typography.body.copyWith(height: 1.45),
          ),

          if (post.images.isNotEmpty) ...[
            const SizedBox(height: 10),
            _buildImageGrid(post.images),
          ],

          const SizedBox(height: 10),

          // Action row (Like & Comment)
          Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              KePressable(
                borderRadius: BorderRadius.circular(4),
                onPressed: () async {
                  await _repository.core.toggleUserMomentLike(
                    momentId: post.id,
                  );
                  _loadFeed(silent: true);
                },
                child: ConstrainedBox(
                  constraints: BoxConstraints(
                    minHeight: context.keTokens.sizes.tapTarget,
                  ),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 4,
                    ),
                    child: Row(
                      children: [
                        Icon(
                          post.userLiked
                              ? Icons.favorite
                              : Icons.favorite_border,
                          size: 18,
                          color: post.userLiked
                              ? tokens.colors.accent
                              : tokens.colors.textSecondary,
                        ),
                        const SizedBox(width: 4),
                        Text(
                          post.likes.isEmpty
                              ? context.l10n.like
                              : '${post.likes.length}',
                          style: tokens.typography.subheadline.copyWith(
                            color: post.userLiked
                                ? tokens.colors.accent
                                : tokens.colors.textSecondary,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              KePressable(
                borderRadius: BorderRadius.circular(4),
                onPressed: () => _startComment(momentId: post.id),
                child: ConstrainedBox(
                  constraints: BoxConstraints(
                    minHeight: context.keTokens.sizes.tapTarget,
                  ),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 4,
                    ),
                    child: Row(
                      children: [
                        Icon(
                          Icons.chat_bubble_outline,
                          size: 18,
                          color: tokens.colors.textSecondary,
                        ),
                        const SizedBox(width: 4),
                        Text(
                          post.comments.isEmpty
                              ? context.l10n.comment
                              : '${post.comments.length}',
                          style: tokens.typography.subheadline.copyWith(
                            color: tokens.colors.textSecondary,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ],
          ),

          // Likes List
          if (post.likes.isNotEmpty) ...[
            const SizedBox(height: 8),
            Container(
              width: double.maxFinite,
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              decoration: BoxDecoration(
                color: tokens.colors.surfaceElevated.withValues(alpha: 0.6),
                borderRadius: BorderRadius.circular(6),
              ),
              child: Row(
                children: [
                  Icon(Icons.favorite, size: 14, color: tokens.colors.accent),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Text(
                      post.likes.map((a) => _authorName(a)).join(', '),
                      style: tokens.typography.subheadline.copyWith(
                        color: tokens.colors.accent,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ],

          // Comments List
          if (post.comments.isNotEmpty) ...[
            const SizedBox(height: 8),
            Container(
              width: double.maxFinite,
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
              decoration: BoxDecoration(
                color: tokens.colors.surfaceElevated.withValues(alpha: 0.6),
                borderRadius: BorderRadius.circular(6),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: post.comments.map((comment) {
                  final cAuthorName = _authorName(comment.author);
                  final isCharComment = comment.author.when(
                    character: (_, _, _) => true,
                    user: (_) => false,
                  );

                  return KePressable(
                    onLongPress: isCharComment
                        ? () {
                            showKeSheet(
                              context: context,
                              builder: (ctx) => SafeArea(
                                child: Column(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    KeListRow(
                                      leading: const Icon(
                                        Icons.refresh_outlined,
                                      ),
                                      onTap: () async {
                                        Navigator.of(ctx).pop();
                                        try {
                                          await _repository.core
                                              .regenerateMomentReaction(
                                                reactionId: comment.id,
                                              );
                                          _checkActiveJobs();
                                        } catch (e) {
                                          if (mounted) {
                                            showKeNotice(
                                              context,
                                              e is CoreError
                                                  ? coreErrorMessage(
                                                      context.l10n,
                                                      e,
                                                    )
                                                  : context
                                                        .l10n
                                                        .regenerateCommentFailed,
                                            );
                                          }
                                        }
                                      },
                                      titleWidget: Text(
                                        context.l10n.regenerateComment,
                                      ),
                                      showChevron: false,
                                    ),
                                  ],
                                ),
                              ),
                            );
                          }
                        : null,
                    onPressed: () {
                      _startComment(
                        momentId: post.id,
                        replyToId: comment.id,
                        replyToName: cAuthorName,
                      );
                    },
                    child: ConstrainedBox(
                      constraints: BoxConstraints(
                        minHeight: context.keTokens.sizes.tapTarget,
                      ),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(vertical: 3),
                        child: RichText(
                          text: TextSpan(
                            style: tokens.typography.subheadline.copyWith(
                              color: tokens.colors.textPrimary,
                              height: 1.35,
                            ),
                            children: [
                              TextSpan(
                                text: cAuthorName,
                                style: TextStyle(
                                  color: tokens.colors.accent,
                                  fontWeight: FontWeight.bold,
                                ),
                              ),
                              if (comment.replyToAuthorName != null) ...[
                                TextSpan(
                                  text: context.l10n.replyConnector,
                                  style: TextStyle(
                                    color: tokens.colors.textSecondary,
                                  ),
                                ),
                                TextSpan(
                                  text: _displayName(
                                    comment.replyToAuthorName!,
                                  ),
                                  style: TextStyle(
                                    color: tokens.colors.accent,
                                    fontWeight: FontWeight.bold,
                                  ),
                                ),
                              ],
                              const TextSpan(text: ': '),
                              TextSpan(text: comment.body),
                            ],
                          ),
                        ),
                      ),
                    ),
                  );
                }).toList(),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildImageGrid(List<MomentImageView> images) {
    Widget preview(int index) {
      final image = images[index];
      return KePressable(
        onPressed: () => _openImages(images, index),
        child: ConstrainedBox(
          constraints: BoxConstraints(
            minHeight: context.keTokens.sizes.tapTarget,
          ),
          child: FutureBuilder<AssetView?>(
            future: _loadAsset(image.assetId),
            builder: (context, snapshot) {
              final asset = snapshot.data;
              if (asset == null) {
                return ColoredBox(
                  color: context.keTokens.colors.surfaceElevated,
                  child: const SizedBox(
                    height: 160,
                    child: Center(child: Icon(Icons.image_outlined)),
                  ),
                );
              }
              return Image.file(
                File(asset.displayPath),
                width: double.infinity,
                fit: BoxFit.contain,
                errorBuilder: (_, _, _) =>
                    const Center(child: Icon(Icons.broken_image_outlined)),
              );
            },
          ),
        ),
      );
    }

    if (images.length == 1) {
      return ConstrainedBox(
        constraints: const BoxConstraints(maxHeight: 480),
        child: preview(0),
      );
    }
    return GridView.builder(
      shrinkWrap: true,
      physics: const NeverScrollableScrollPhysics(),
      gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
        crossAxisCount: images.length <= 4 ? 2 : 3,
        crossAxisSpacing: 4,
        mainAxisSpacing: 4,
      ),
      itemCount: images.length,
      itemBuilder: (context, index) => preview(index),
    );
  }
}

class _MomentImageViewer extends StatefulWidget {
  const _MomentImageViewer({required this.assets, required this.initialIndex});

  final List<AssetView> assets;
  final int initialIndex;

  @override
  State<_MomentImageViewer> createState() => _MomentImageViewerState();
}

class _MomentImageViewerState extends State<_MomentImageViewer> {
  late final PageController _controller;
  late int _index;

  @override
  void initState() {
    super.initState();
    _index = widget.initialIndex;
    _controller = PageController(initialPage: _index);
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  Future<void> _saveCurrent() async {
    final asset = widget.assets[_index];
    final extension = switch (asset.mimeType) {
      'image/jpeg' => 'jpg',
      'image/webp' => 'webp',
      'image/gif' => 'gif',
      _ => 'png',
    };
    try {
      final saved = await DocumentPlatformBridge.instance.saveImageToGallery(
        sourcePath: asset.displayPath,
        filename: 'kevera_moment_${asset.id}.$extension',
        mimeType: asset.mimeType,
      );
      if (mounted) {
        showKeNotice(
          context,
          saved
              ? context.l10n.savedToGallery
              : context.l10n.saveToGalleryFailed,
        );
      }
    } catch (error) {
      if (mounted) {
        showKeNotice(context, context.l10n.saveToGalleryFailed);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    return Theme(
      data: KeveraTheme.dark(),
      child: Scaffold(
        backgroundColor: Colors.black,
        appBar: KeAppBar(
          title: '${_index + 1}/${widget.assets.length}',
          actions: [
            KeIconButton(
              tooltip: context.l10n.saveToGallery,
              onPressed: _saveCurrent,
              icon: Icons.download_outlined,
            ),
          ],
        ),
        body: PageView.builder(
          controller: _controller,
          itemCount: widget.assets.length,
          onPageChanged: (index) => setState(() => _index = index),
          itemBuilder: (context, index) => InteractiveViewer(
            minScale: 0.8,
            maxScale: 5,
            child: Center(
              child: Image.file(
                File(widget.assets[index].displayPath),
                fit: BoxFit.contain,
                errorBuilder: (_, _, _) => const Icon(
                  Icons.broken_image_outlined,
                  color: Colors.white70,
                  size: 48,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
