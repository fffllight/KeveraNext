import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/conversations/format_time.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/rp/album/lru_cache.dart';
import 'package:kevera_next/src/rust/api/core.dart';

class AlbumPhotoViewer extends StatefulWidget {
  AlbumPhotoViewer({
    required this.repository,
    required this.photos,
    this.initialIndex = 0,
    this.onNavigateToMessage,
    DocumentPlatformBridge? documentBridge,
    super.key,
  }) : documentBridge = documentBridge ?? DocumentPlatformBridge.instance;

  final AlbumRepository repository;
  final List<AlbumPhotoView> photos;
  final int initialIndex;
  final void Function(String conversationId, String messageId)?
  onNavigateToMessage;
  final DocumentPlatformBridge documentBridge;

  @override
  State<AlbumPhotoViewer> createState() => _AlbumPhotoViewerState();
}

class _AlbumPhotoViewerState extends State<AlbumPhotoViewer> {
  late final PageController _pageController;
  late int _currentIndex;
  late List<AlbumPhotoView> _photos;
  final LruCache<String, String> _pathCache = LruCache(10);

  @override
  void initState() {
    super.initState();
    _photos = List.of(widget.photos);
    _currentIndex = widget.initialIndex.clamp(
      0,
      _photos.isEmpty ? 0 : _photos.length - 1,
    );
    _pageController = PageController(initialPage: _currentIndex);
    _preloadCurrent();
  }

  @override
  void dispose() {
    _pageController.dispose();
    super.dispose();
  }

  void _preloadCurrent() {
    if (_photos.isEmpty) return;
    _loadPath(_photos[_currentIndex].assetId);
    if (_currentIndex + 1 < _photos.length) {
      _loadPath(_photos[_currentIndex + 1].assetId);
    }
    if (_currentIndex - 1 >= 0) {
      _loadPath(_photos[_currentIndex - 1].assetId);
    }
  }

  Future<String?> _loadPath(String assetId) async {
    final cached = _pathCache.get(assetId);
    if (cached != null) {
      return cached;
    }
    try {
      final asset = await widget.repository.getAsset(assetId);
      final path = asset?.displayPath;
      if (path == null || path.isEmpty) {
        return null;
      }
      _pathCache.put(assetId, path);
      return path;
    } catch (_) {
      return null;
    }
  }

  Future<void> _saveToGallery() async {
    if (_photos.isEmpty) return;
    final photo = _photos[_currentIndex];
    try {
      final asset = await widget.repository.getAsset(photo.assetId);
      if (asset == null) {
        _showSnackBar('未找到该图片资源');
        return;
      }

      final ext = asset.mimeType == 'image/jpeg'
          ? 'jpg'
          : asset.mimeType == 'image/webp'
          ? 'webp'
          : 'png';
      final filename =
          'kevera_${photo.assetId.substring(0, 8.clamp(0, photo.assetId.length))}.$ext';

      final saved = await widget.documentBridge.saveImageToGallery(
        sourcePath: asset.displayPath,
        filename: filename,
        mimeType: asset.mimeType,
      );

      if (saved) {
        _showSnackBar('已保存到相册');
      } else {
        // Fallback to SAF document picker
        final docSaved = await widget.documentBridge.saveDocument(
          sourcePath: asset.displayPath,
          suggestedName: filename,
          mimeType: asset.mimeType,
        );
        if (docSaved) {
          _showSnackBar('图片已保存');
        }
      }
    } catch (e) {
      _showSnackBar('保存失败: $e');
    }
  }

  Future<void> _toggleFavoriteCurrent() async {
    if (_photos.isEmpty) return;
    final photo = _photos[_currentIndex];
    final newFavorite = !photo.isFavorite;
    try {
      await widget.repository.setFavorite(photo.assetId, newFavorite);
      if (!mounted) return;
      final index = _photos.indexWhere((item) => item.assetId == photo.assetId);
      if (index < 0) return;
      HapticFeedback.lightImpact();
      _showSnackBar(newFavorite ? '已添加到收藏' : '已取消收藏');
      setState(() {
        _photos[index] = AlbumPhotoView(
          assetId: photo.assetId,
          conversationId: photo.conversationId,
          messageId: photo.messageId,
          takenAtMs: photo.takenAtMs,
          origin: photo.origin,
          width: photo.width,
          height: photo.height,
          byteSize: photo.byteSize,
          isFavorite: newFavorite,
        );
      });
    } catch (e) {
      _showSnackBar('操作失败: $e');
    }
  }

  Future<void> _hideCurrentPhoto() async {
    if (_photos.isEmpty) return;
    final photo = _photos[_currentIndex];
    try {
      await widget.repository.setHidden(photo.assetId, true);
      if (!mounted) return;
      final index = _photos.indexWhere((item) => item.assetId == photo.assetId);
      if (index < 0) return;
      _showSnackBar('照片已隐藏');
      setState(() {
        _photos.removeAt(index);
        if (index < _currentIndex) _currentIndex--;
        if (_currentIndex >= _photos.length && _photos.isNotEmpty) {
          _currentIndex = _photos.length - 1;
        }
      });
      if (_photos.isEmpty) {
        Navigator.of(context).pop();
      } else {
        _pageController.jumpToPage(_currentIndex);
        _preloadCurrent();
      }
    } catch (e) {
      _showSnackBar('隐藏失败: $e');
    }
  }

  void _showSnackBar(String message) {
    if (!mounted) return;
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }

  @override
  Widget build(BuildContext context) {
    if (_photos.isEmpty) {
      return const Scaffold(
        backgroundColor: Colors.black,
        body: Center(
          child: Text('暂无照片', style: TextStyle(color: Colors.white)),
        ),
      );
    }

    final currentPhoto = _photos[_currentIndex];

    return Scaffold(
      backgroundColor: Colors.black,
      appBar: AppBar(
        backgroundColor: Colors.black.withAlpha(180),
        foregroundColor: Colors.white,
        title: Text('${_currentIndex + 1} / ${_photos.length}'),
        actions: [
          IconButton(
            key: const ValueKey('photo_viewer_favorite_button'),
            icon: Icon(
              currentPhoto.isFavorite ? Icons.favorite : Icons.favorite_border,
              color: currentPhoto.isFavorite ? Colors.redAccent : Colors.white,
            ),
            tooltip: currentPhoto.isFavorite ? '取消收藏' : '收藏',
            onPressed: _toggleFavoriteCurrent,
          ),
          if (widget.onNavigateToMessage != null)
            IconButton(
              icon: const Icon(Icons.chat_bubble_outline),
              tooltip: '跳转至消息',
              onPressed: () {
                widget.onNavigateToMessage!(
                  currentPhoto.conversationId,
                  currentPhoto.messageId,
                );
              },
            ),
          PopupMenuButton<String>(
            icon: const Icon(Icons.more_vert),
            onSelected: (value) {
              if (value == 'favorite') {
                _toggleFavoriteCurrent();
              } else if (value == 'save') {
                _saveToGallery();
              } else if (value == 'hide') {
                _hideCurrentPhoto();
              }
            },
            itemBuilder: (context) => [
              PopupMenuItem(
                value: 'favorite',
                child: Row(
                  children: [
                    Icon(
                      currentPhoto.isFavorite
                          ? Icons.favorite
                          : Icons.favorite_border,
                      size: 20,
                      color: currentPhoto.isFavorite ? Colors.redAccent : null,
                    ),
                    const SizedBox(width: 8),
                    Text(currentPhoto.isFavorite ? '取消收藏' : '收藏照片'),
                  ],
                ),
              ),
              const PopupMenuItem(
                value: 'save',
                child: Row(
                  children: [
                    Icon(Icons.save_alt, size: 20),
                    SizedBox(width: 8),
                    Text('保存到相册'),
                  ],
                ),
              ),
              const PopupMenuItem(
                value: 'hide',
                child: Row(
                  children: [
                    Icon(Icons.visibility_off_outlined, size: 20),
                    SizedBox(width: 8),
                    Text('隐藏照片'),
                  ],
                ),
              ),
            ],
          ),
        ],
      ),
      body: Stack(
        children: [
          PageView.builder(
            controller: _pageController,
            itemCount: _photos.length,
            onPageChanged: (index) {
              setState(() {
                _currentIndex = index;
              });
              _preloadCurrent();
            },
            itemBuilder: (context, index) {
              final photo = _photos[index];
              final path = _pathCache.get(photo.assetId);
              if (path == null) {
                return FutureBuilder<String?>(
                  future: _loadPath(photo.assetId),
                  builder: (context, snapshot) {
                    if (snapshot.hasData && snapshot.data != null) {
                      return _buildImage(snapshot.data!);
                    }
                    return snapshot.connectionState == ConnectionState.done
                        ? const Center(
                            child: Icon(
                              Icons.broken_image,
                              color: Colors.white54,
                              size: 48,
                            ),
                          )
                        : const Center(
                            child: CircularProgressIndicator(
                              color: Colors.white70,
                            ),
                          );
                  },
                );
              }
              return _buildImage(path);
            },
          ),
          Positioned(
            left: 0,
            right: 0,
            bottom: 0,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
              color: Colors.black.withAlpha(180),
              child: Row(
                children: [
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 6,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: currentPhoto.origin == 'generated'
                          ? Colors.purple.withAlpha(100)
                          : Colors.blueGrey.withAlpha(100),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(
                      currentPhoto.origin == 'generated' ? 'AI生成' : '发送图片',
                      style: const TextStyle(color: Colors.white, fontSize: 11),
                    ),
                  ),
                  const SizedBox(width: 10),
                  Text(
                    formatActivityTime(currentPhoto.takenAtMs),
                    style: const TextStyle(color: Colors.white70, fontSize: 12),
                  ),
                  const Spacer(),
                  if (currentPhoto.width > 0 && currentPhoto.height > 0)
                    Text(
                      '${currentPhoto.width} × ${currentPhoto.height}',
                      style: const TextStyle(
                        color: Colors.white54,
                        fontSize: 11,
                      ),
                    ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildImage(String path) {
    return InteractiveViewer(
      minScale: 0.8,
      maxScale: 4.0,
      child: Center(
        child: Image.file(
          File(path),
          fit: BoxFit.contain,
          errorBuilder: (_, _, _) => const Center(
            child: Icon(Icons.broken_image, color: Colors.white54, size: 48),
          ),
        ),
      ),
    );
  }
}
