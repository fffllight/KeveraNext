import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_photo_viewer.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/navigation/ke_app_bar.dart';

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
  final Map<String, Uint8List> _thumbCache = {};

  @override
  void initState() {
    super.initState();
    _loadPhotos();
  }

  Future<void> _loadPhotos() async {
    try {
      final photos = await widget.repository.loadPhotos(
        widget.bucket.characterId,
      );
      if (!mounted) return;
      setState(() {
        _photos = photos;
        _loading = false;
      });
    } catch (_) {
      if (!mounted) return;
      setState(() => _loading = false);
    }
  }

  Future<Uint8List?> _loadThumbnail(String assetId) async {
    if (_thumbCache.containsKey(assetId)) {
      return _thumbCache[assetId];
    }
    try {
      final bytes = await widget.repository.loadPhotoBytes(assetId);
      _thumbCache[assetId] = bytes;
      return bytes;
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

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return Scaffold(
      appBar: KeAppBar(title: widget.bucket.characterName),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _photos.isEmpty
          ? const Center(child: Text('No photos in this album.'))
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
                  child: ClipRRect(
                    borderRadius: BorderRadius.circular(tokens.radii.sm),
                    child: Stack(
                      fit: StackFit.expand,
                      children: [
                        Container(color: tokens.colors.surfaceElevated),
                        FutureBuilder<Uint8List?>(
                          future: _loadThumbnail(photo.assetId),
                          builder: (context, snapshot) {
                            if (snapshot.hasData && snapshot.data != null) {
                              return Image.memory(
                                snapshot.data!,
                                fit: BoxFit.cover,
                                errorBuilder: (_, _, _) => const Center(
                                  child: Icon(Icons.broken_image, size: 24),
                                ),
                              );
                            }
                            return const Center(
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
