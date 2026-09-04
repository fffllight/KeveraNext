import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_detail_page.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

import 'package:kevera_next/rp/album/lru_cache.dart';

class AlbumShelfPage extends StatefulWidget {
  const AlbumShelfPage({
    required this.repository,
    this.onNavigateToMessage,
    this.documentBridge,
    super.key,
  });

  final AlbumRepository repository;
  final void Function(String conversationId, String messageId)?
  onNavigateToMessage;
  final DocumentPlatformBridge? documentBridge;

  @override
  State<AlbumShelfPage> createState() => _AlbumShelfPageState();
}

class _AlbumShelfPageState extends State<AlbumShelfPage> {
  List<AlbumBucketView> _buckets = [];
  AlbumBucketView? _favoriteBucket;
  bool _loading = true;
  bool _loadFailed = false;
  bool _scanning = false;
  bool _includeUploads = false;
  int _loadEpoch = 0;
  final LruCache<String, String> _coverPathCache = LruCache(50);

  @override
  void initState() {
    super.initState();
    _loadBuckets();
  }

  Future<void> _loadBuckets() async {
    // Guard against out-of-order completions when the include-uploads filter
    // is toggled rapidly: only the most recent request may update state.
    final epoch = ++_loadEpoch;
    setState(() {
      _loading = _loading || _loadFailed;
      _loadFailed = false;
    });
    try {
      final bucketsFuture = widget.repository.loadBuckets(
        includeUploads: _includeUploads,
      );
      final favFuture = widget.repository.loadFavoriteBucket(
        includeUploads: _includeUploads,
      );
      final results = await Future.wait([bucketsFuture, favFuture]);
      if (!mounted || epoch != _loadEpoch) return;
      setState(() {
        _buckets = results[0] as List<AlbumBucketView>;
        _favoriteBucket = results[1] as AlbumBucketView?;
        _loading = false;
      });
    } catch (_) {
      if (!mounted || epoch != _loadEpoch) return;
      setState(() {
        _loading = false;
        _loadFailed = true;
      });
    }
  }

  Future<String?> _loadCoverPath(String coverAssetId) async {
    final cached = _coverPathCache.get(coverAssetId);
    if (cached != null) {
      return cached;
    }
    try {
      final asset = await widget.repository.getAsset(coverAssetId);
      final path = asset?.displayPath;
      if (path == null || path.isEmpty) {
        return null;
      }
      _coverPathCache.put(coverAssetId, path);
      return path;
    } catch (_) {
      return null;
    }
  }

  Future<void> _scanLegacy() async {
    if (_scanning) return;
    setState(() => _scanning = true);
    try {
      final report = await widget.repository.scanUnmaterializedImages();
      if (!mounted) return;
      final msg = report.materializedImages > BigInt.zero
          ? '成功恢复 ${report.materializedImages} 张生成图片'
          : '未发现待恢复的历史图片';
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(msg)));
      await _loadBuckets();
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('扫描失败: $e')));
      }
    } finally {
      if (mounted) {
        setState(() => _scanning = false);
      }
    }
  }

  void _openBucket(AlbumBucketView bucket) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => AlbumDetailPage(
          repository: widget.repository,
          bucket: bucket,
          onNavigateToMessage: widget.onNavigateToMessage,
          documentBridge: widget.documentBridge,
        ),
      ),
    );
    if (mounted) {
      _loadBuckets();
    }
  }

  void _openFavorites() {
    final bucket =
        _favoriteBucket ??
        const AlbumBucketView(
          characterId: '__favorites__',
          characterName: '收藏夹',
          coverAssetId: '',
          photoCount: 0,
          latestPhotoAtMs: 0,
        );
    _openBucket(bucket);
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      extendBodyBehindAppBar: true,
      appBar: KeAppBar(
        title: '相册',
        actions: [
          if (_scanning)
            const Center(
              child: Padding(
                padding: EdgeInsets.symmetric(horizontal: 12),
                child: SizedBox(
                  width: 20,
                  height: 20,
                  child: CircularProgressIndicator(strokeWidth: 2),
                ),
              ),
            )
          else
            KeIconButton(
              icon: Icons.sync_outlined,
              tooltip: '扫描历史图片',
              onPressed: _scanLegacy,
            ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _loadFailed
          ? KeEmptyState(
              icon: Icons.error_outline,
              title: '相册加载失败',
              action: TextButton(
                onPressed: _loadBuckets,
                child: const Text('重试'),
              ),
            )
          : Column(
              children: [
                KeListGroup(
                  margin: EdgeInsets.fromLTRB(
                    tokens.spacing.lg,
                    MediaQuery.viewPaddingOf(context).top +
                        tokens.sizes.navHeight +
                        tokens.spacing.sm,
                    tokens.spacing.lg,
                    tokens.spacing.sm,
                  ),
                  children: [
                    KeListRow(
                      leading: Icon(
                        Icons.upload_outlined,
                        color: tokens.colors.textSecondary,
                      ),
                      title: '包含我发送的图片',
                      subtitle: '与生成图片一起按角色整理',
                      onTap: () {
                        setState(() => _includeUploads = !_includeUploads);
                        _loadBuckets();
                      },
                      trailing: KeSwitch(
                        value: _includeUploads,
                        semanticLabel: '包含我发送的图片',
                        onChanged: (val) {
                          setState(() => _includeUploads = val);
                          _loadBuckets();
                        },
                      ),
                    ),
                  ],
                ),
                Padding(
                  padding: EdgeInsets.fromLTRB(
                    tokens.spacing.lg,
                    0,
                    tokens.spacing.lg,
                    tokens.spacing.xs,
                  ),
                  child: GestureDetector(
                    key: const ValueKey('album_favorites_card'),
                    onTap: _openFavorites,
                    child: KeCard(
                      padding: EdgeInsets.all(tokens.spacing.sm),
                      child: Row(
                        children: [
                          Container(
                            width: 48,
                            height: 48,
                            decoration: BoxDecoration(
                              color: tokens.colors.danger.withValues(
                                alpha: 0.10,
                              ),
                              borderRadius: BorderRadius.circular(
                                tokens.radii.sm,
                              ),
                            ),
                            child:
                                _favoriteBucket != null &&
                                    _favoriteBucket!.coverAssetId.isNotEmpty
                                ? ClipRRect(
                                    borderRadius: BorderRadius.circular(
                                      tokens.radii.sm,
                                    ),
                                    child: FutureBuilder<String?>(
                                      future: _loadCoverPath(
                                        _favoriteBucket!.coverAssetId,
                                      ),
                                      builder: (context, snapshot) {
                                        if (snapshot.hasData &&
                                            snapshot.data != null) {
                                          return Image.file(
                                            File(snapshot.data!),
                                            cacheWidth: 150,
                                            fit: BoxFit.cover,
                                          );
                                        }
                                        return Center(
                                          child: Icon(
                                            Icons.favorite,
                                            color: tokens.colors.danger,
                                            size: 24,
                                          ),
                                        );
                                      },
                                    ),
                                  )
                                : Center(
                                    child: Icon(
                                      Icons.favorite,
                                      color: tokens.colors.danger,
                                      size: 24,
                                    ),
                                  ),
                          ),
                          SizedBox(width: tokens.spacing.md),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  '我的收藏',
                                  style: tokens.typography.bodyMedium.copyWith(
                                    fontWeight: FontWeight.w600,
                                    color: tokens.colors.textPrimary,
                                  ),
                                ),
                                const SizedBox(height: 2),
                                Text(
                                  _favoriteBucket != null &&
                                          _favoriteBucket!.photoCount > 0
                                      ? '${_favoriteBucket!.photoCount} 张照片'
                                      : '暂无收藏照片',
                                  style: tokens.typography.caption.copyWith(
                                    color: tokens.colors.textSecondary,
                                  ),
                                ),
                              ],
                            ),
                          ),
                          Icon(
                            Icons.chevron_right,
                            color: tokens.colors.textTertiary,
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
                Expanded(
                  child: _buckets.isEmpty
                      ? const KeEmptyState(
                          icon: Icons.photo_library_outlined,
                          title: '相册中暂无照片',
                          message: '聊天中生成的照片将按角色整理在此处。',
                        )
                      : GridView.builder(
                          padding: EdgeInsets.fromLTRB(
                            tokens.spacing.lg,
                            tokens.spacing.xs,
                            tokens.spacing.lg,
                            MediaQuery.viewPaddingOf(context).bottom + 24,
                          ),
                          gridDelegate:
                              const SliverGridDelegateWithFixedCrossAxisCount(
                                crossAxisCount: 2,
                                crossAxisSpacing: 12,
                                mainAxisSpacing: 12,
                                childAspectRatio: 0.8,
                              ),
                          itemCount: _buckets.length,
                          itemBuilder: (context, index) {
                            final bucket = _buckets[index];
                            return GestureDetector(
                              key: ValueKey(
                                'album_bucket_${bucket.characterId ?? "unbound"}',
                              ),
                              onTap: () => _openBucket(bucket),
                              child: KeCard(
                                padding: EdgeInsets.zero,
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Expanded(
                                      child: ClipRRect(
                                        borderRadius: BorderRadius.vertical(
                                          top: Radius.circular(
                                            tokens.radii.card,
                                          ),
                                        ),
                                        child: Stack(
                                          fit: StackFit.expand,
                                          children: [
                                            Container(
                                              color:
                                                  tokens.colors.surfaceElevated,
                                            ),
                                            FutureBuilder<String?>(
                                              future: _loadCoverPath(
                                                bucket.coverAssetId,
                                              ),
                                              builder: (context, snapshot) {
                                                if (snapshot.hasData &&
                                                    snapshot.data != null) {
                                                  return Image.file(
                                                    File(snapshot.data!),
                                                    cacheWidth: 300,
                                                    fit: BoxFit.cover,
                                                    errorBuilder: (_, _, _) =>
                                                        const Center(
                                                          child: Icon(
                                                            Icons.broken_image,
                                                            size: 28,
                                                          ),
                                                        ),
                                                  );
                                                }
                                                return snapshot
                                                            .connectionState ==
                                                        ConnectionState.done
                                                    ? const Center(
                                                        child: Icon(
                                                          Icons.broken_image,
                                                          size: 28,
                                                        ),
                                                      )
                                                    : const Center(
                                                        child: SizedBox(
                                                          width: 24,
                                                          height: 24,
                                                          child:
                                                              CircularProgressIndicator(
                                                                strokeWidth: 2,
                                                              ),
                                                        ),
                                                      );
                                              },
                                            ),
                                          ],
                                        ),
                                      ),
                                    ),
                                    Padding(
                                      padding: EdgeInsets.all(
                                        tokens.spacing.sm,
                                      ),
                                      child: Column(
                                        crossAxisAlignment:
                                            CrossAxisAlignment.start,
                                        children: [
                                          Text(
                                            bucket.characterName,
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: TextStyle(
                                              fontSize: 14,
                                              fontWeight: FontWeight.w600,
                                              color: tokens.colors.textPrimary,
                                            ),
                                          ),
                                          const SizedBox(height: 2),
                                          Text(
                                            '${bucket.photoCount} 张照片',
                                            style: TextStyle(
                                              fontSize: 12,
                                              color:
                                                  tokens.colors.textSecondary,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                            );
                          },
                        ),
                ),
              ],
            ),
    );
  }
}
