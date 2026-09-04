import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/chat/widgets/character_avatar.dart';
import 'package:kevera_next/moments/moment_compose_dialog.dart';
import 'package:kevera_next/moments/moment_jobs_page.dart';
import 'package:kevera_next/moments/moment_repository.dart';
import 'package:kevera_next/moments/moment_settings_page.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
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
    _repository.clearForegroundPresentation();
    _repository.dispose();
    _commentController.dispose();
    _commentFocusNode.dispose();
    super.dispose();
  }

  Future<void> _loadData() async {
    setState(() => _loading = true);
    await Future.wait([
      _loadFeed(silent: true),
      _loadCharacters(),
      _checkActiveJobs(),
    ]);
    if (mounted) setState(() => _loading = false);
  }

  Future<void> _loadFeed({bool silent = false}) async {
    if (!silent && mounted) setState(() => _loading = true);
    try {
      final feed = await _repository.fetchFeed();
      if (mounted) {
        setState(() {
          _posts = feed;
          if (!silent) _loading = false;
        });
      }
    } catch (e) {
      if (mounted && !silent) {
        setState(() => _loading = false);
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('加载动态失败: $e')));
      }
    }
  }

  Future<void> _loadCharacters() async {
    try {
      final chars = await widget.core.listCharacters();
      if (mounted) {
        setState(() => _characters = chars);
      }
    } catch (_) {}
  }

  Future<void> _checkActiveJobs() async {
    try {
      final jobs = await _repository.listJobs();
      final count = jobs
          .where((j) => j.state == 'queued' || j.state == 'running')
          .length;
      if (mounted && _activeJobsCount != count) {
        setState(() => _activeJobsCount = count);
      }
    } catch (_) {}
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
      await _repository.addUserComment(
        momentId: _targetMomentId!,
        body: text,
        replyToId: _replyToId,
      );
      _cancelComment();
      await _loadFeed(silent: true);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('发表评论失败: $e')));
      }
    } finally {
      if (mounted) setState(() => _submittingComment = false);
    }
  }

  String _formatTime(int ms) {
    final date = DateTime.fromMillisecondsSinceEpoch(ms);
    final now = DateTime.now();
    final diff = now.difference(date);

    if (diff.inMinutes < 1) return '刚刚';
    if (diff.inMinutes < 60) return '${diff.inMinutes}分钟前';
    if (diff.inHours < 24) return '${diff.inHours}小时前';
    if (diff.inDays < 7) return '${diff.inDays}天前';
    return '${date.month}月${date.day}日';
  }

  String _authorName(MomentAuthorView author) {
    return author.when(character: (id, name, _) => name, user: (name) => name);
  }

  Future<AssetView?> _loadAsset(String assetId) {
    return _assetLoads.putIfAbsent(
      assetId,
      () => _repository.getAsset(assetId),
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
        builder: (ctx, setDialogState) => AlertDialog(
          title: const Text('邀请角色互动'),
          content: SingleChildScrollView(
            child: Wrap(
              spacing: 8,
              runSpacing: 4,
              children: _characters.map((c) {
                final isSelected = selectedIds.contains(c.id);
                return FilterChip(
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
            TextButton(
              onPressed: () => Navigator.of(ctx).pop(),
              child: const Text('取消'),
            ),
            KeButton(
              label: '邀请 (${selectedIds.length})',
              role: KeButtonRole.primary,
              onPressed: selectedIds.isEmpty
                  ? null
                  : () async {
                      Navigator.of(ctx).pop();
                      try {
                        await _repository.inviteReactions(
                          momentId: momentId,
                          audienceIds: selectedIds.toList(),
                        );
                        _checkActiveJobs();
                      } catch (e) {
                        if (mounted) {
                          ScaffoldMessenger.of(
                            context,
                          ).showSnackBar(SnackBar(content: Text('邀请互动失败: $e')));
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
        title: '朋友圈',
        actions: [
          Stack(
            alignment: Alignment.center,
            children: [
              KeIconButton(
                icon: Icons.list_alt_outlined,
                tooltip: '任务队列',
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
                        fontSize: 10,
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
            tooltip: '发表动态',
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
            tooltip: '朋友圈设置',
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
              ? const Center(child: CircularProgressIndicator())
              : _posts.isEmpty
              ? Center(
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: [
                      Icon(
                        Icons.bubble_chart_outlined,
                        size: 64,
                        color: tokens.colors.textTertiary,
                      ),
                      const SizedBox(height: 16),
                      Text(
                        '还没有任何朋友圈动态',
                        style: tokens.typography.body.copyWith(
                          color: tokens.colors.textSecondary,
                        ),
                      ),
                      const SizedBox(height: 12),
                      KeButton(
                        label: '发第一条动态',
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
                    ],
                  ),
                )
              : RefreshIndicator(
                  onRefresh: () async {
                    final s = await _repository.getSettings();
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
                            '回复 $_replyToAuthorName:',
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
                          child: TextField(
                            controller: _commentController,
                            focusNode: _commentFocusNode,
                            decoration: InputDecoration(
                              hintText: _replyToAuthorName != null
                                  ? '回复内容...'
                                  : '评论动态...',
                              border: const OutlineInputBorder(),
                              contentPadding: const EdgeInsets.symmetric(
                                horizontal: 12,
                                vertical: 10,
                              ),
                            ),
                            onSubmitted: (_) => _sendComment(),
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
                      fontSize: 10,
                    ),
                  ),
                ),
              PopupMenuButton<String>(
                icon: const Icon(Icons.more_horiz),
                onSelected: (val) async {
                  if (val == 'invite') {
                    _showInviteDialog(post.id);
                  } else if (val == 'banter') {
                    try {
                      await _repository.startBanter(post.id);
                      _checkActiveJobs();
                    } catch (e) {
                      if (mounted) {
                        ScaffoldMessenger.of(
                          context,
                        ).showSnackBar(SnackBar(content: Text('发起搭话失败: $e')));
                      }
                    }
                  } else if (val == 'outreach' && characterId != null) {
                    try {
                      await _repository.startOutreach(
                        momentId: post.id,
                        characterId: characterId,
                      );
                      _checkActiveJobs();
                      if (mounted) {
                        ScaffoldMessenger.of(context).showSnackBar(
                          const SnackBar(content: Text('已触发主动私聊，前往聊天列表查看')),
                        );
                      }
                    } catch (e) {
                      if (mounted) {
                        ScaffoldMessenger.of(
                          context,
                        ).showSnackBar(SnackBar(content: Text('私聊搭话失败: $e')));
                      }
                    }
                  }
                },
                itemBuilder: (ctx) => [
                  const PopupMenuItem(value: 'invite', child: Text('邀请角色互动')),
                  const PopupMenuItem(value: 'banter', child: Text('角色互相搭话')),
                  if (isCharacter && characterId != null)
                    const PopupMenuItem(
                      value: 'outreach',
                      child: Text('发起私聊 (Outreach)'),
                    ),
                ],
              ),
            ],
          ),
          const SizedBox(height: 12),

          // Post Body
          SelectableText(
            post.body,
            style: tokens.typography.body.copyWith(height: 1.45),
          ),

          if (post.images.isNotEmpty) ...[
            const SizedBox(height: 10),
            _buildImageGrid(post.images),
          ],

          // Image Prompt Badge if generated
          if (post.imagePrompt != null) ...[
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.all(8),
              decoration: BoxDecoration(
                color: tokens.colors.surfaceElevated,
                borderRadius: BorderRadius.circular(6),
              ),
              child: Row(
                children: [
                  Icon(
                    Icons.image_outlined,
                    size: 16,
                    color: tokens.colors.textSecondary,
                  ),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Text(
                      post.imagePrompt!,
                      style: tokens.typography.caption.copyWith(
                        fontStyle: FontStyle.italic,
                        color: tokens.colors.textSecondary,
                      ),
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                ],
              ),
            ),
          ],

          const SizedBox(height: 10),

          // Action row (Like & Comment)
          Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              InkWell(
                borderRadius: BorderRadius.circular(4),
                onTap: () async {
                  await _repository.toggleLike(post.id);
                  _loadFeed(silent: true);
                },
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 8,
                    vertical: 4,
                  ),
                  child: Row(
                    children: [
                      Icon(
                        post.userLiked ? Icons.favorite : Icons.favorite_border,
                        size: 18,
                        color: post.userLiked
                            ? Colors.redAccent
                            : tokens.colors.textSecondary,
                      ),
                      const SizedBox(width: 4),
                      Text(
                        post.likes.isEmpty ? '赞' : '${post.likes.length}',
                        style: tokens.typography.subheadline.copyWith(
                          color: post.userLiked
                              ? Colors.redAccent
                              : tokens.colors.textSecondary,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              const SizedBox(width: 8),
              InkWell(
                borderRadius: BorderRadius.circular(4),
                onTap: () => _startComment(momentId: post.id),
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
                            ? '评论'
                            : '${post.comments.length}',
                        style: tokens.typography.subheadline.copyWith(
                          color: tokens.colors.textSecondary,
                        ),
                      ),
                    ],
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
                  const Icon(Icons.favorite, size: 14, color: Colors.redAccent),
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

                  return InkWell(
                    onTap: () {
                      _startComment(
                        momentId: post.id,
                        replyToId: comment.id,
                        replyToName: cAuthorName,
                      );
                    },
                    onLongPress: isCharComment
                        ? () {
                            showModalBottomSheet(
                              context: context,
                              builder: (ctx) => SafeArea(
                                child: Column(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    ListTile(
                                      leading: const Icon(
                                        Icons.refresh_outlined,
                                      ),
                                      title: const Text('重新生成该评论'),
                                      onTap: () async {
                                        Navigator.of(ctx).pop();
                                        try {
                                          await _repository.regenerateReaction(
                                            comment.id,
                                          );
                                          _checkActiveJobs();
                                        } catch (e) {
                                          if (mounted) {
                                            ScaffoldMessenger.of(context)
                                                .showSnackBar(
                                                  SnackBar(
                                                    content: Text('重新生成失败: $e'),
                                                  ),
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
                        : null,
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
                                text: ' 回复 ',
                                style: TextStyle(
                                  color: tokens.colors.textSecondary,
                                ),
                              ),
                              TextSpan(
                                text: comment.replyToAuthorName!,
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
    final columns = images.length == 1
        ? 1
        : images.length == 4
        ? 2
        : 3;
    return LayoutBuilder(
      builder: (context, constraints) {
        final width = images.length == 1
            ? constraints.maxWidth.clamp(0, 320).toDouble()
            : constraints.maxWidth;
        return SizedBox(
          width: width,
          child: GridView.builder(
            shrinkWrap: true,
            physics: const NeverScrollableScrollPhysics(),
            gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
              crossAxisCount: columns,
              crossAxisSpacing: 4,
              mainAxisSpacing: 4,
            ),
            itemCount: images.length,
            itemBuilder: (context, index) {
              final image = images[index];
              return InkWell(
                onTap: () => _openImages(images, index),
                child: FutureBuilder<AssetView?>(
                  future: _loadAsset(image.assetId),
                  builder: (context, snapshot) {
                    final asset = snapshot.data;
                    if (asset == null) {
                      return ColoredBox(
                        color: context.keTokens.colors.surfaceElevated,
                        child: const Center(child: Icon(Icons.image_outlined)),
                      );
                    }
                    return Image.file(
                      File(asset.displayPath),
                      fit: BoxFit.cover,
                      errorBuilder: (_, _, _) => const Center(
                        child: Icon(Icons.broken_image_outlined),
                      ),
                    );
                  },
                ),
              );
            },
          ),
        );
      },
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
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(saved ? '已保存到相册' : '保存失败')));
      }
    } catch (error) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('保存失败: $error')));
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: Colors.black,
      appBar: AppBar(
        backgroundColor: Colors.black,
        foregroundColor: Colors.white,
        title: Text('${_index + 1}/${widget.assets.length}'),
        actions: [
          IconButton(
            tooltip: '保存到相册',
            onPressed: _saveCurrent,
            icon: const Icon(Icons.download_outlined),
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
    );
  }
}
