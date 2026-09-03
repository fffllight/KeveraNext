import 'dart:typed_data';

import 'package:kevera_next/src/rust/api/core.dart';

abstract class AlbumRepository {
  Future<List<AlbumBucketView>> loadBuckets();
  Future<List<AlbumPhotoView>> loadPhotos(String? characterId);
  Future<Uint8List> loadPhotoBytes(String assetId);
  Future<AssetView?> getAsset(String assetId);
  Future<void> setHidden(String assetId, bool hidden);
  Future<int> scanUnmaterializedImages();
}

class CoreAlbumRepository implements AlbumRepository {
  CoreAlbumRepository(this._core);

  final KeveraCore _core;

  @override
  Future<List<AlbumBucketView>> loadBuckets() => _core.albumBuckets();

  @override
  Future<List<AlbumPhotoView>> loadPhotos(String? characterId) =>
      _core.albumPhotos(characterId: characterId);

  @override
  Future<Uint8List> loadPhotoBytes(String assetId) =>
      _core.openAlbumAsset(assetId: assetId);

  @override
  Future<AssetView?> getAsset(String assetId) => _core.getAsset(id: assetId);

  @override
  Future<void> setHidden(String assetId, bool hidden) =>
      _core.setAlbumAssetHidden(assetId: assetId, hidden: hidden);

  @override
  Future<int> scanUnmaterializedImages() =>
      _core.scanUnmaterializedToolImages();
}
