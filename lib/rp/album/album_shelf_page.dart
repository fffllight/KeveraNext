import 'dart:typed_data';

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
  bool _scanning = false;
  bool _includeUploads = false;
  int _loadEpoch = 0;
  final LruCache<String, Uint8List> _coverCache = LruCache(50);

  @override
  void initState() {
    super.initState();
    _loadBuckets();
  }

  Future<void> _loadBuckets() async {
    // Guard against out-of-order completions when the include-uploads filter
    // is toggled rapidly: only the most recent request may update state.
    final epoch = ++_loadEpoch;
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
      setState(() => _loading = false);
    }
  }

  Future<Uint8List?> _loadCover(String coverAssetId) async {
    final cached = _coverCache.get(coverAssetId);
    if (cached != null) {
      return cached;
    }
    try {
      final bytes = await widget.repository.loadPhotoBytes(coverAssetId);
      _coverCache.put(coverAssetId, bytes);
      return bytes;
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
          : Column(
              children: [
                Padding(
                  padding: EdgeInsets.fromLTRB(
                    tokens.spacing.md,
                    MediaQuery.viewPaddingOf(context).top +
                        tokens.sizes.navHeight +
                        8,
                    tokens.spacing.md,
                    tokens.spacing.xs,
                  ),
                  child: Row(
                    children: [
                      FilterChip(
                        label: const Text(
                          '包含我发送的图片',
                          style: TextStyle(fontSize: 12),
                        ),
                        selected: _includeUploads,
                        onSelected: (val) {
                          setState(() => _includeUploads = val);
                          _loadBuckets();
                        },
                      ),
                    ],
                  ),
                ),
                Padding(
                  padding: EdgeInsets.fromLTRB(
                    tokens.spacing.md,
                    0,
                    tokens.spacing.md,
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
                              color: Colors.redAccent.withAlpha(25),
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
                                    child: FutureBuilder<Uint8List?>(
                                      future: _loadCover(
                                        _favoriteBucket!.coverAssetId,
                                      ),
                                      builder: (context, snapshot) {
                                        if (snapshot.hasData &&
                                            snapshot.data != null) {
                                          return Image.memory(
                                            snapshot.data!,
                                            cacheWidth: 150,
                                            fit: BoxFit.cover,
                                          );
                                        }
                                        return const Center(
                                          child: Icon(
                                            Icons.favorite,
                                            color: Colors.redAccent,
                                            size: 24,
                                          ),
                                        );
                                      },
                                    ),
                                  )
                                : const Center(
                                    child: Icon(
                                      Icons.favorite,
                                      color: Colors.redAccent,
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
                                  style: TextStyle(
                                    fontSize: 15,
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
                                  style: TextStyle(
                                    fontSize: 12,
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
                      ? Center(
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Icon(
                                Icons.photo_library_outlined,
                                size: 48,
                                color: tokens.colors.textSecondary.withAlpha(
                                  120,
                                ),
                              ),
                              const SizedBox(height: 12),
                              Text(
                                '相册中暂无照片',
                                style: TextStyle(
                                  fontSize: 15,
                                  color: tokens.colors.textSecondary,
                                ),
                              ),
                              const SizedBox(height: 4),
                              Text(
                                '聊天中生成的照片将按角色整理在此处',
                                style: TextStyle(
                                  fontSize: 12,
                                  color: tokens.colors.textSecondary.withAlpha(
                                    150,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        )
                      : GridView.builder(
                          padding: EdgeInsets.fromLTRB(
                            tokens.spacing.md,
                            tokens.spacing.xs,
                            tokens.spacing.md,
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
                                            FutureBuilder<Uint8List?>(
                                              future: _loadCover(
                                                bucket.coverAssetId,
                                              ),
                                              builder: (context, snapshot) {
                                                if (snapshot.hasData &&
                                                    snapshot.data != null) {
                                                  return Image.memory(
                                                    snapshot.data!,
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
                                                return const Center(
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
