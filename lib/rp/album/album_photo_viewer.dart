import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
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
  final LruCache<String, Future<String?>> _pathCache = LruCache(50);
  final ScrollController _filmstripController = ScrollController();
  bool _controlsVisible = true;
  bool _zoomed = false;
  bool _favoriteBusy = false;
  bool _hideBusy = false;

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
    _syncFilmstrip();
  }

  @override
  void dispose() {
    _pageController.dispose();
    _filmstripController.dispose();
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

  Future<String?> _loadPath(String assetId) {
    final cached = _pathCache.get(assetId);
    if (cached != null) return cached;
    final future = () async {
      try {
        final asset = await widget.repository.getAsset(assetId);
        final path = asset?.displayPath;
        return path == null || path.isEmpty ? null : path;
      } catch (_) {
        return null;
      }
    }();
    _pathCache.put(assetId, future);
    return future;
  }

  void _syncFilmstrip() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_filmstripController.hasClients) return;
      final position = _filmstripController.position;
      final offset =
          (_currentIndex * 52.0 + 26 - position.viewportDimension / 2).clamp(
            0.0,
            position.maxScrollExtent,
          );
      _filmstripController.animateTo(
        offset,
        duration: const Duration(milliseconds: 180),
        curve: Curves.easeOut,
      );
    });
  }

  Future<void> _saveToGallery() async {
    if (_photos.isEmpty) return;
    final l10n = context.l10n;
    final photo = _photos[_currentIndex];
    try {
      final asset = await widget.repository.getAsset(photo.assetId);
      if (asset == null) {
        _showSnackBar(l10n.imageAssetNotFound);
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
        _showSnackBar(l10n.imageSaved);
      } else {
        // Fallback to SAF document picker
        final docSaved = await widget.documentBridge.saveDocument(
          sourcePath: asset.displayPath,
          suggestedName: filename,
          mimeType: asset.mimeType,
        );
        if (docSaved) {
          _showSnackBar(l10n.imageSaved);
        }
      }
    } catch (_) {
      _showSnackBar(l10n.saveImageFailed);
    }
  }

  Future<void> _toggleFavoriteCurrent() async {
    if (_photos.isEmpty || _favoriteBusy) return;
    final l10n = context.l10n;
    _favoriteBusy = true;
    final photo = _photos[_currentIndex];
    final newFavorite = !photo.isFavorite;
    try {
      await widget.repository.setFavorite(photo.assetId, newFavorite);
      if (!mounted) return;
      final index = _photos.indexWhere((item) => item.assetId == photo.assetId);
      if (index < 0) return;
      HapticFeedback.lightImpact();
      _showSnackBar(
        newFavorite ? l10n.addedToFavorites : l10n.removedFromFavorites,
      );
      setState(() {
        _photos[index] = AlbumPhotoView(
          assetId: photo.assetId,
          conversationId: photo.conversationId,
          messageId: photo.messageId,
          takenAtMs: photo.takenAtMs,
          displayTitle: photo.displayTitle,
          prompt: photo.prompt,
          width: photo.width,
          height: photo.height,
          byteSize: photo.byteSize,
          isFavorite: newFavorite,
        );
      });
    } catch (_) {
      _showSnackBar(l10n.photoActionFailed);
    } finally {
      _favoriteBusy = false;
    }
  }

  Future<void> _hideCurrentPhoto() async {
    if (_photos.isEmpty || _hideBusy) return;
    final l10n = context.l10n;
    _hideBusy = true;
    final photo = _photos[_currentIndex];
    try {
      await widget.repository.setHidden(photo.assetId, true);
      if (!mounted) return;
      final index = _photos.indexWhere((item) => item.assetId == photo.assetId);
      if (index < 0) return;
      _showSnackBar(l10n.photoHidden);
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
        _zoomed = false;
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (!mounted || !_pageController.hasClients) return;
          _pageController.jumpToPage(_currentIndex);
        });
        _preloadCurrent();
        _syncFilmstrip();
      }
    } catch (_) {
      _showSnackBar(l10n.hidePhotoFailed);
    } finally {
      _hideBusy = false;
    }
  }

  void _showSnackBar(String message) {
    if (!mounted) return;
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(message)));
  }

  String _photoTime(AlbumPhotoView photo) {
    final time = DateTime.fromMillisecondsSinceEpoch(photo.takenAtMs.toInt());
    String two(int value) => value.toString().padLeft(2, '0');
    return context.l10n.photoDateTime(
      time.year,
      time.month,
      time.day,
      '${two(time.hour)}:${two(time.minute)}',
    );
  }

  String _photoTitle(AlbumPhotoView photo) {
    // Preserve compatibility with titles persisted before localization support.
    if (photo.displayTitle.isEmpty || photo.displayTitle == '未命名图片') {
      return context.l10n.unnamedImage;
    }
    return photo.displayTitle;
  }

  void _showInfo(BuildContext context) {
    final photo = _photos[_currentIndex];
    showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: Colors.transparent,
      builder: (context) => KeGlassSurface(
        role: KeGlassRole.sheet,
        child: SafeArea(
          top: false,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              maxHeight: MediaQuery.sizeOf(context).height * .75,
            ),
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(24),
              child: SelectionArea(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Center(
                      child: Container(
                        width: 36,
                        height: 4,
                        margin: const EdgeInsets.only(bottom: 20),
                        decoration: BoxDecoration(
                          color: Colors.black26,
                          borderRadius: BorderRadius.circular(2),
                        ),
                      ),
                    ),
                    Text(
                      _photoTitle(photo),
                      style: const TextStyle(
                        fontSize: 22,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    const SizedBox(height: 12),
                    Text(_photoTime(photo)),
                    const SizedBox(height: 8),
                    Text(
                      context.l10n.photoMetadata(
                        photo.width.toString(),
                        photo.height.toString(),
                        photo.byteSize.toString(),
                      ),
                    ),
                    const Divider(height: 32),
                    Text(
                      context.l10n.promptLabel,
                      style: const TextStyle(fontWeight: FontWeight.w600),
                    ),
                    const SizedBox(height: 8),
                    Text(photo.prompt ?? context.l10n.noPromptRecorded),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _glass(Widget child) => KeGlassSurface(
    role: KeGlassRole.shortInteractionControls,
    borderRadius: BorderRadius.circular(30),
    child: child,
  );

  @override
  Widget build(BuildContext context) {
    // The photo canvas and its controls remain light regardless of app theme.
    return Theme(
      data: KeveraTheme.light(),
      child: Builder(
        builder: (context) {
          if (_photos.isEmpty) {
            return Scaffold(
              backgroundColor: Colors.white,
              body: Center(child: Text(context.l10n.noPhotos)),
            );
          }
          final photo = _photos[_currentIndex];
          return AnnotatedRegion<SystemUiOverlayStyle>(
            value: SystemUiOverlayStyle.dark.copyWith(
              statusBarColor: Colors.transparent,
              systemNavigationBarColor: Colors.white,
            ),
            child: Scaffold(
              backgroundColor: Colors.white,
              body: Stack(
                fit: StackFit.expand,
                children: [
                  PageView.builder(
                    controller: _pageController,
                    physics: _zoomed
                        ? const NeverScrollableScrollPhysics()
                        : null,
                    itemCount: _photos.length,
                    onPageChanged: (index) {
                      setState(() {
                        _currentIndex = index;
                        _zoomed = false;
                      });
                      _preloadCurrent();
                      _syncFilmstrip();
                    },
                    itemBuilder: (context, index) => _AlbumImagePage(
                      key: ValueKey(_photos[index].assetId),
                      path: _loadPath(_photos[index].assetId),
                      active: index == _currentIndex,
                      onTap: () =>
                          setState(() => _controlsVisible = !_controlsVisible),
                      onZoomChanged: (zoomed) {
                        if (index == _currentIndex && zoomed != _zoomed) {
                          setState(() => _zoomed = zoomed);
                        }
                      },
                    ),
                  ),
                  Positioned(
                    top: 0,
                    left: 0,
                    right: 0,
                    child: IgnorePointer(
                      ignoring: !_controlsVisible,
                      child: AnimatedOpacity(
                        opacity: _controlsVisible ? 1 : 0,
                        duration: const Duration(milliseconds: 180),
                        child: SafeArea(
                          bottom: false,
                          minimum: const EdgeInsets.fromLTRB(12, 8, 12, 0),
                          child: Row(
                            children: [
                              _glass(
                                IconButton(
                                  icon: const Icon(Icons.arrow_back_ios_new),
                                  tooltip: context.l10n.back,
                                  onPressed: () =>
                                      Navigator.of(context).maybePop(),
                                ),
                              ),
                              const SizedBox(width: 12),
                              Expanded(
                                child: KeGlassSurface(
                                  role: KeGlassRole.navigation,
                                  borderRadius: BorderRadius.circular(30),
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 16,
                                      vertical: 8,
                                    ),
                                    child: Column(
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        Text(
                                          _photoTitle(photo),
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: const TextStyle(
                                            fontSize: 15,
                                            fontWeight: FontWeight.w600,
                                          ),
                                        ),
                                        Text(
                                          _photoTime(photo),
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: const TextStyle(
                                            fontSize: 11,
                                            color: Colors.black54,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                              ),
                              const SizedBox(width: 12),
                              _glass(
                                PopupMenuButton<String>(
                                  icon: const Icon(Icons.more_horiz),
                                  tooltip: context.l10n.more,
                                  onSelected: (value) {
                                    if (value == 'hide') _hideCurrentPhoto();
                                    if (value == 'message') {
                                      widget.onNavigateToMessage?.call(
                                        photo.conversationId,
                                        photo.messageId,
                                      );
                                    }
                                  },
                                  itemBuilder: (_) => [
                                    if (widget.onNavigateToMessage != null)
                                      PopupMenuItem(
                                        value: 'message',
                                        child: Text(context.l10n.goToMessage),
                                      ),
                                    PopupMenuItem(
                                      value: 'hide',
                                      child: Text(context.l10n.hidePhoto),
                                    ),
                                  ],
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                  Positioned(
                    left: 0,
                    right: 0,
                    bottom: 0,
                    child: IgnorePointer(
                      ignoring: !_controlsVisible,
                      child: AnimatedOpacity(
                        opacity: _controlsVisible ? 1 : 0,
                        duration: const Duration(milliseconds: 180),
                        child: SafeArea(
                          top: false,
                          minimum: const EdgeInsets.fromLTRB(12, 0, 12, 12),
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              SizedBox(
                                height: 60,
                                child: ListView.builder(
                                  key: const ValueKey('photo_filmstrip'),
                                  controller: _filmstripController,
                                  scrollDirection: Axis.horizontal,
                                  itemExtent: 52,
                                  itemCount: _photos.length,
                                  itemBuilder: (context, index) => Semantics(
                                    selected: index == _currentIndex,
                                    button: true,
                                    label: context.l10n.photoSemantics(
                                      index + 1,
                                      _photoTitle(_photos[index]),
                                    ),
                                    child: GestureDetector(
                                      key: ValueKey(
                                        'photo_thumbnail_${_photos[index].assetId}',
                                      ),
                                      onTap: () =>
                                          _pageController.jumpToPage(index),
                                      child: AnimatedContainer(
                                        duration: const Duration(
                                          milliseconds: 180,
                                        ),
                                        margin: EdgeInsets.symmetric(
                                          horizontal: 2,
                                          vertical: index == _currentIndex
                                              ? 0
                                              : 6,
                                        ),
                                        padding: const EdgeInsets.all(2),
                                        decoration: BoxDecoration(
                                          color: Colors.white,
                                          borderRadius: BorderRadius.circular(
                                            8,
                                          ),
                                          border: Border.all(
                                            color: index == _currentIndex
                                                ? Colors.black87
                                                : Colors.transparent,
                                            width: 2,
                                          ),
                                        ),
                                        child: ClipRRect(
                                          borderRadius: BorderRadius.circular(
                                            4,
                                          ),
                                          child: FutureBuilder<String?>(
                                            future: _loadPath(
                                              _photos[index].assetId,
                                            ),
                                            builder: (context, snapshot) =>
                                                snapshot.data == null
                                                ? const ColoredBox(
                                                    color: Color(0xFFF2F2F2),
                                                    child: Icon(
                                                      Icons.image_outlined,
                                                      size: 20,
                                                      color: Colors.black38,
                                                    ),
                                                  )
                                                : Image.file(
                                                    File(snapshot.data!),
                                                    fit: BoxFit.cover,
                                                    cacheWidth:
                                                        (48 *
                                                                MediaQuery.devicePixelRatioOf(
                                                                  context,
                                                                ))
                                                            .round(),
                                                    errorBuilder: (_, _, _) =>
                                                        const Icon(
                                                          Icons
                                                              .broken_image_outlined,
                                                          size: 20,
                                                        ),
                                                  ),
                                          ),
                                        ),
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                              const SizedBox(height: 14),
                              _glass(
                                Padding(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 16,
                                    vertical: 2,
                                  ),
                                  child: Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      IconButton(
                                        icon: const Icon(Icons.save_alt),
                                        tooltip: context.l10n.saveToGallery,
                                        onPressed: _saveToGallery,
                                      ),
                                      const SizedBox(width: 16),
                                      IconButton(
                                        key: const ValueKey(
                                          'photo_viewer_favorite_button',
                                        ),
                                        icon: Icon(
                                          photo.isFavorite
                                              ? Icons.favorite
                                              : Icons.favorite_border,
                                          color: photo.isFavorite
                                              ? Colors.redAccent
                                              : null,
                                        ),
                                        tooltip: photo.isFavorite
                                            ? context.l10n.removeFromFavorites
                                            : context.l10n.favorite,
                                        onPressed: _toggleFavoriteCurrent,
                                      ),
                                      const SizedBox(width: 16),
                                      IconButton(
                                        icon: const Icon(Icons.info_outline),
                                        tooltip: context.l10n.photoInformation,
                                        onPressed: () => _showInfo(context),
                                      ),
                                    ],
                                  ),
                                ),
                              ),
                            ],
                          ),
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

class _AlbumImagePage extends StatefulWidget {
  const _AlbumImagePage({
    super.key,
    required this.path,
    required this.active,
    required this.onTap,
    required this.onZoomChanged,
  });
  final Future<String?> path;
  final bool active;
  final VoidCallback onTap;
  final ValueChanged<bool> onZoomChanged;

  @override
  State<_AlbumImagePage> createState() => _AlbumImagePageState();
}

class _AlbumImagePageState extends State<_AlbumImagePage> {
  final TransformationController _transform = TransformationController();

  @override
  void didUpdateWidget(covariant _AlbumImagePage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!widget.active) _transform.value = Matrix4.identity();
  }

  @override
  void dispose() {
    _transform.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => GestureDetector(
    behavior: HitTestBehavior.opaque,
    onTap: widget.onTap,
    child: InteractiveViewer(
      transformationController: _transform,
      minScale: 1,
      maxScale: 4,
      panEnabled: widget.active,
      onInteractionUpdate: (_) =>
          widget.onZoomChanged(_transform.value.getMaxScaleOnAxis() > 1.01),
      child: SizedBox.expand(
        child: FutureBuilder<String?>(
          future: widget.path,
          builder: (context, snapshot) {
            if (snapshot.connectionState != ConnectionState.done) {
              return const Center(child: CircularProgressIndicator());
            }
            if (snapshot.data == null) {
              return const Center(
                child: Icon(
                  Icons.broken_image_outlined,
                  color: Colors.black38,
                  size: 48,
                ),
              );
            }
            return Center(
              child: Image.file(
                File(snapshot.data!),
                fit: BoxFit.contain,
                errorBuilder: (_, _, _) => const Icon(
                  Icons.broken_image_outlined,
                  color: Colors.black38,
                  size: 48,
                ),
              ),
            );
          },
        ),
      ),
    ),
  );
}
