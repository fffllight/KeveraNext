import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_photo_viewer.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/rp/album/lru_cache.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/navigation/ke_app_bar.dart';
import 'package:kevera_next/ui_kit/feedback/ke_empty_state.dart';

class AlbumDetailPage extends StatefulWidget {
  const AlbumDetailPage({
    required this.repository,
    required this.bucket,
    this.onNavigateToMessage,
    this.documentBridge,
    super.key,
  });

  final AlbumRepository repository;
  final AlbumBucketView bucket;
  final void Function(String conversationId, String messageId)?
  onNavigateToMessage;
  final DocumentPlatformBridge? documentBridge;

  @override
  State<AlbumDetailPage> createState() => _AlbumDetailPageState();
}

class _AlbumDetailPageState extends State<AlbumDetailPage> {
  List<AlbumPhotoView> _photos = [];
  bool _loading = true;
  bool _loadFailed = false;
  bool _includeUploads = false;
  int _loadEpoch = 0;
  final LruCache<String, String> _thumbnailPathCache = LruCache(100);

  @override
  void initState() {
    super.initState();
    _loadPhotos();
  }

  Future<void> _loadPhotos() async {
    // Guard against out-of-order completions when the include-uploads filter
    // is toggled rapidly: only the most recent request may update state.
    final epoch = ++_loadEpoch;
    setState(() {
      _loading = _loading || _loadFailed;
      _loadFailed = false;
    });
    try {
      final isFavorites = widget.bucket.characterId == '__favorites__';
      final photos = isFavorites
          ? await widget.repository.loadFavoritePhotos(
              includeUploads: _includeUploads,
            )
          : await widget.repository.loadPhotos(
              widget.bucket.characterId,
              includeUploads: _includeUploads,
            );
      if (!mounted || epoch != _loadEpoch) return;
      setState(() {
        _photos = photos;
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

  Future<String?> _loadThumbnailPath(String assetId) async {
    final cached = _thumbnailPathCache.get(assetId);
    if (cached != null) {
      return cached;
    }
    try {
      final asset = await widget.repository.getAsset(assetId);
      final path = asset?.displayPath;
      if (path == null || path.isEmpty) {
        return null;
      }
      _thumbnailPathCache.put(assetId, path);
      return path;
    } catch (_) {
      return null;
    }
  }

  void _openPhoto(int index) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => AlbumPhotoViewer(
          repository: widget.repository,
          photos: _photos,
          initialIndex: index,
          onNavigateToMessage: widget.onNavigateToMessage,
          documentBridge: widget.documentBridge,
        ),
      ),
    );
    if (mounted) {
      _loadPhotos();
    }
  }

  void _showPhotoActionMenu(AlbumPhotoView photo) {
    showModalBottomSheet<void>(
      context: context,
      builder: (bottomSheetContext) {
        return SafeArea(
          child: Wrap(
            children: [
              ListTile(
                leading: Icon(
                  photo.isFavorite ? Icons.favorite : Icons.favorite_border,
                  color: photo.isFavorite ? Colors.redAccent : null,
                ),
                title: Text(photo.isFavorite ? '取消收藏' : '收藏照片'),
                onTap: () async {
                  Navigator.of(bottomSheetContext).pop();
                  try {
                    await widget.repository.setFavorite(
                      photo.assetId,
                      !photo.isFavorite,
                    );
                    if (mounted) {
                      ScaffoldMessenger.of(context).showSnackBar(
                        SnackBar(
                          content: Text(photo.isFavorite ? '已取消收藏' : '已添加到收藏'),
                        ),
                      );
                      _loadPhotos();
                    }
                  } catch (e) {
                    if (mounted) {
                      ScaffoldMessenger.of(context)
                          .showSnackBar(SnackBar(content: Text('操作失败: $e')));
                    }
                  }
                },
              ),
              ListTile(
                leading: const Icon(Icons.download_outlined),
                title: const Text('保存到相册'),
                onTap: () async {
                  Navigator.of(bottomSheetContext).pop();
                  try {
                    final asset = await widget.repository.getAsset(
                      photo.assetId,
                    );
                    if (asset == null) {
                      if (mounted) {
                        ScaffoldMessenger.of(context).showSnackBar(
                          const SnackBar(content: Text('未找到该图片资源')),
                        );
                      }
                      return;
                    }
                    final ext = asset.mimeType == 'image/jpeg'
                        ? 'jpg'
                        : asset.mimeType == 'image/webp'
                        ? 'webp'
                        : 'png';
                    final filename =
                        'kevera_${photo.assetId.substring(0, 8.clamp(0, photo.assetId.length))}.$ext';
                    final bridge =
                        widget.documentBridge ??
                        DocumentPlatformBridge.instance;
                    final saved = await bridge.saveImageToGallery(
                      sourcePath: asset.displayPath,
                      filename: filename,
                      mimeType: asset.mimeType,
                    );
                    if (saved && mounted) {
                      ScaffoldMessenger.of(
                        context,
                      ).showSnackBar(const SnackBar(content: Text('已保存到相册')));
                    }
                  } catch (e) {
                    if (mounted) {
                      ScaffoldMessenger.of(context)
                          .showSnackBar(SnackBar(content: Text('保存失败: $e')));
                    }
                  }
                },
              ),
              ListTile(
                leading: const Icon(Icons.visibility_off_outlined),
                title: const Text('隐藏照片'),
                onTap: () async {
                  Navigator.of(bottomSheetContext).pop();
                  try {
                    await widget.repository.setHidden(photo.assetId, true);
                    if (mounted) {
                      ScaffoldMessenger.of(context)
                          .showSnackBar(const SnackBar(content: Text('照片已隐藏')));
                      _loadPhotos();
                    }
                  } catch (_) {
                    if (mounted) {
                      ScaffoldMessenger.of(
                        context,
                      ).showSnackBar(const SnackBar(content: Text('隐藏失败，请重试')));
                    }
                  }
                },
              ),
              if (widget.onNavigateToMessage != null)
                ListTile(
                  leading: const Icon(Icons.chat_bubble_outline),
                  title: const Text('跳转至消息'),
                  onTap: () {
                    Navigator.of(bottomSheetContext).pop();
                    Navigator.of(context).pop();
                    widget.onNavigateToMessage!(
                      photo.conversationId,
                      photo.messageId,
                    );
                  },
                ),
            ],
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      appBar: KeAppBar(
        title: widget.bucket.characterName,
        actions: [
          Padding(
            padding: const EdgeInsets.only(right: 8),
            child: FilterChip(
              label: const Text('包含我发送的图片', style: TextStyle(fontSize: 11)),
              selected: _includeUploads,
              onSelected: (val) {
                setState(() => _includeUploads = val);
                _loadPhotos();
              },
            ),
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
                onPressed: _loadPhotos,
                child: const Text('重试'),
              ),
            )
          : _photos.isEmpty
          ? Center(
              child: Text(
                widget.bucket.characterId == '__favorites__'
                    ? '暂无收藏照片'
                    : '该相册暂无照片',
              ),
            )
          : GridView.builder(
              padding: EdgeInsets.fromLTRB(
                tokens.spacing.sm,
                tokens.spacing.sm,
                tokens.spacing.sm,
                tokens.sizes.tabHeight + 24,
              ),
              gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
                crossAxisCount: 3,
                crossAxisSpacing: 4,
                mainAxisSpacing: 4,
              ),
              itemCount: _photos.length,
              itemBuilder: (context, index) {
                final photo = _photos[index];
                return GestureDetector(
                  key: ValueKey('photo_tile_${photo.assetId}'),
                  onTap: () => _openPhoto(index),
                  onLongPress: () => _showPhotoActionMenu(photo),
                  child: ClipRRect(
                    borderRadius: BorderRadius.circular(tokens.radii.sm),
                    child: Stack(
                      fit: StackFit.expand,
                      children: [
                        Container(color: tokens.colors.surfaceElevated),
                        FutureBuilder<String?>(
                          future: _loadThumbnailPath(photo.assetId),
                          builder: (context, snapshot) {
                            if (snapshot.hasData && snapshot.data != null) {
                              return Image.file(
                                File(snapshot.data!),
                                cacheWidth: 300,
                                fit: BoxFit.cover,
                                errorBuilder: (_, _, _) => const Center(
                                  child: Icon(Icons.broken_image, size: 24),
                                ),
                              );
                            }
                            return snapshot.connectionState ==
                                    ConnectionState.done
                                ? const Center(
                                    child: Icon(Icons.broken_image, size: 24),
                                  )
                                : const Center(
                                    child: SizedBox(
                                      width: 20,
                                      height: 20,
                                      child: CircularProgressIndicator(
                                        strokeWidth: 2,
                                      ),
                                    ),
                                  );
                          },
                        ),
                        if (photo.isFavorite)
                          Positioned(
                            top: 4,
                            left: 4,
                            child: Container(
                              padding: const EdgeInsets.all(3),
                              decoration: BoxDecoration(
                                color: Colors.black.withAlpha(150),
                                shape: BoxShape.circle,
                              ),
                              child: const Icon(
                                Icons.favorite,
                                color: Colors.redAccent,
                                size: 12,
                              ),
                            ),
                          ),
                        if (photo.origin == 'generated')
                          Positioned(
                            top: 4,
                            right: 4,
                            child: Container(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 4,
                                vertical: 1,
                              ),
                              decoration: BoxDecoration(
                                color: Colors.black.withAlpha(150),
                                borderRadius: BorderRadius.circular(3),
                              ),
                              child: const Text(
                                'AI',
                                style: TextStyle(
                                  color: Colors.white,
                                  fontSize: 9,
                                  fontWeight: FontWeight.bold,
                                ),
                              ),
                            ),
                          ),
                      ],
                    ),
                  ),
                );
              },
            ),
    );
  }
}
