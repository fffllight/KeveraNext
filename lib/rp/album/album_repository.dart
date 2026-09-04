import 'dart:typed_data';

import 'package:kevera_next/src/rust/api/core.dart';

abstract class AlbumRepository {
  Future<List<AlbumBucketView>> loadBuckets({bool includeUploads = false});
  Future<AlbumBucketView?> loadFavoriteBucket({bool includeUploads = false});
  Future<List<AlbumPhotoView>> loadPhotos(
    String? characterId, {
    bool includeUploads = false,
  });
  Future<List<AlbumPhotoView>> loadFavoritePhotos({
    bool includeUploads = false,
  });
  Future<Uint8List> loadPhotoBytes(String assetId);
  Future<AssetView?> getAsset(String assetId);
  Future<void> setHidden(String assetId, bool hidden);
  Future<void> setFavorite(String assetId, bool favorite);
  Future<ScanReportView> scanUnmaterializedImages();
}

class CoreAlbumRepository implements AlbumRepository {
  CoreAlbumRepository(this._core);

  final KeveraCore _core;

  @override
  Future<List<AlbumBucketView>> loadBuckets({bool includeUploads = false}) =>
      _core.albumBuckets(includeUploads: includeUploads);

  @override
  Future<AlbumBucketView?> loadFavoriteBucket({bool includeUploads = false}) =>
      _core.albumFavoriteBucket(includeUploads: includeUploads);

  @override
  Future<List<AlbumPhotoView>> loadPhotos(
    String? characterId, {
    bool includeUploads = false,
  }) => _core.albumPhotos(
    characterId: characterId,
    includeUploads: includeUploads,
  );

  @override
  Future<List<AlbumPhotoView>> loadFavoritePhotos({
    bool includeUploads = false,
  }) => _core.albumFavoritePhotos(includeUploads: includeUploads);

  @override
  Future<Uint8List> loadPhotoBytes(String assetId) =>
      _core.openAlbumAsset(assetId: assetId);

  @override
  Future<AssetView?> getAsset(String assetId) => _core.getAsset(id: assetId);

  @override
  Future<void> setHidden(String assetId, bool hidden) =>
      _core.setAlbumAssetHidden(assetId: assetId, hidden: hidden);

  @override
  Future<void> setFavorite(String assetId, bool favorite) =>
      _core.setAlbumAssetFavorite(assetId: assetId, favorite: favorite);

  @override
  Future<ScanReportView> scanUnmaterializedImages() =>
      _core.scanUnmaterializedToolImages();
}
