import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_detail_page.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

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
  bool _loading = true;
  bool _scanning = false;
  final Map<String, Uint8List> _coverCache = {};

  @override
  void initState() {
    super.initState();
    _loadBuckets();
  }

  Future<void> _loadBuckets() async {
    try {
      final buckets = await widget.repository.loadBuckets();
      if (!mounted) return;
      setState(() {
        _buckets = buckets;
        _loading = false;
      });
    } catch (_) {
      if (!mounted) return;
      setState(() => _loading = false);
    }
  }

  Future<Uint8List?> _loadCover(String coverAssetId) async {
    if (_coverCache.containsKey(coverAssetId)) {
      return _coverCache[coverAssetId];
    }
    try {
      final bytes = await widget.repository.loadPhotoBytes(coverAssetId);
      _coverCache[coverAssetId] = bytes;
      return bytes;
    } catch (_) {
      return null;
    }
  }

  Future<void> _scanLegacy() async {
    if (_scanning) return;
    setState(() => _scanning = true);
    try {
      final count = await widget.repository.scanUnmaterializedImages();
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            count > 0
                ? 'Recovered $count generated photos.'
                : 'No legacy photos found.',
          ),
        ),
      );
      await _loadBuckets();
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('Failed to scan: $e')));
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

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    if (_loading) {
      return const Center(child: CircularProgressIndicator());
    }

    return Column(
      children: [
        Padding(
          padding: EdgeInsets.symmetric(
            horizontal: tokens.spacing.md,
            vertical: tokens.spacing.xs,
          ),
          child: Row(
            children: [
              Text(
                'Albums',
                style: TextStyle(
                  fontSize: 16,
                  fontWeight: FontWeight.w600,
                  color: tokens.colors.textPrimary,
                ),
              ),
              const Spacer(),
              if (_scanning)
                const SizedBox(
                  width: 16,
                  height: 16,
                  child: CircularProgressIndicator(strokeWidth: 2),
                )
              else
                IconButton(
                  icon: const Icon(Icons.sync_outlined, size: 20),
                  tooltip: 'Scan legacy photos',
                  onPressed: _scanLegacy,
                ),
            ],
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
                        color: tokens.colors.textSecondary.withAlpha(120),
                      ),
                      const SizedBox(height: 12),
                      Text(
                        'No photos in album yet.',
                        style: TextStyle(
                          fontSize: 15,
                          color: tokens.colors.textSecondary,
                        ),
                      ),
                      const SizedBox(height: 4),
                      Text(
                        'Photos in chats will be organized here by character.',
                        style: TextStyle(
                          fontSize: 12,
                          color: tokens.colors.textSecondary.withAlpha(150),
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
                    tokens.sizes.tabHeight + 36,
                  ),
                  gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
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
                                  top: Radius.circular(tokens.radii.card),
                                ),
                                child: Stack(
                                  fit: StackFit.expand,
                                  children: [
                                    Container(
                                      color: tokens.colors.surfaceElevated,
                                    ),
                                    FutureBuilder<Uint8List?>(
                                      future: _loadCover(bucket.coverAssetId),
                                      builder: (context, snapshot) {
                                        if (snapshot.hasData &&
                                            snapshot.data != null) {
                                          return Image.memory(
                                            snapshot.data!,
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
                                            child: CircularProgressIndicator(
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
                              padding: EdgeInsets.all(tokens.spacing.sm),
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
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
                                    '${bucket.photoCount} ${bucket.photoCount == 1 ? "photo" : "photos"}',
                                    style: TextStyle(
                                      fontSize: 12,
                                      color: tokens.colors.textSecondary,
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
    );
  }
}
