import 'package:kevera_next/src/rust/api/album.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/src/rust/api/core.dart';

abstract class AlbumRepository {
  Future<List<AlbumBucketView>> loadBuckets();
  Future<AlbumBucketView?> loadFavoriteBucket();
  Future<List<AlbumPhotoView>> loadPhotos(String? characterId);
  Future<List<AlbumPhotoView>> loadFavoritePhotos();
  Future<AssetView?> getAsset(String assetId);
  Future<void> setHidden(String assetId, bool hidden);
  Future<void> setFavorite(String assetId, bool favorite);
  Future<ScanReportView> scanUnmaterializedImages();
}

class CoreAlbumRepository implements AlbumRepository {
  CoreAlbumRepository(this._core);

  final KeveraCore _core;

  @override
  Future<List<AlbumBucketView>> loadBuckets() => _core.albumBuckets();

  @override
  Future<AlbumBucketView?> loadFavoriteBucket() => _core.albumFavoriteBucket();

  @override
  Future<List<AlbumPhotoView>> loadPhotos(String? characterId) =>
      _core.albumPhotos(characterId: characterId);

  @override
  Future<List<AlbumPhotoView>> loadFavoritePhotos() =>
      _core.albumFavoritePhotos();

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
