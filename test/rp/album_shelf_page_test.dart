import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/album/album_detail_page.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/rp/album/album_shelf_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class FakeAlbumRepository implements AlbumRepository {
  List<AlbumBucketView> buckets = [];
  AlbumBucketView? favoriteBucket;
  List<AlbumPhotoView> favoritePhotos = [];
  ScanReportView scanResult = ScanReportView(
    scannedMessages: BigInt.zero,
    materializedImages: BigInt.zero,
    failedImages: BigInt.zero,
  );

  @override
  Future<List<AlbumBucketView>> loadBuckets({
    bool includeUploads = false,
  }) async => buckets;

  @override
  Future<AlbumBucketView?> loadFavoriteBucket({
    bool includeUploads = false,
  }) async => favoriteBucket;

  @override
  Future<List<AlbumPhotoView>> loadPhotos(
    String? characterId, {
    bool includeUploads = false,
  }) async => [];

  @override
  Future<List<AlbumPhotoView>> loadFavoritePhotos({
    bool includeUploads = false,
  }) async => favoritePhotos;

  @override
  Future<AssetView?> getAsset(String assetId) async => null;

  @override
  Future<void> setHidden(String assetId, bool hidden) async {}

  @override
  Future<void> setFavorite(String assetId, bool favorite) async {}

  @override
  Future<ScanReportView> scanUnmaterializedImages() async => scanResult;
}

/// Repository whose bucket loads can be parked on [Completer]s so tests can
/// control completion order and reproduce out-of-order async results.
class ControllableAlbumRepository implements AlbumRepository {
  List<AlbumBucketView> immediateBuckets = [];
  AlbumBucketView? immediateFavoriteBucket;
  Completer<List<AlbumBucketView>>? pendingBuckets;
  Completer<AlbumBucketView?>? pendingFavoriteBucket;

  @override
  Future<List<AlbumBucketView>> loadBuckets({bool includeUploads = false}) {
    final pending = pendingBuckets;
    if (pending != null) {
      pendingBuckets = null;
      return pending.future;
    }
    return Future.value(immediateBuckets);
  }

  @override
  Future<AlbumBucketView?> loadFavoriteBucket({bool includeUploads = false}) {
    final pending = pendingFavoriteBucket;
    if (pending != null) {
      pendingFavoriteBucket = null;
      return pending.future;
    }
    return Future.value(immediateFavoriteBucket);
  }

  @override
  Future<List<AlbumPhotoView>> loadPhotos(
    String? characterId, {
    bool includeUploads = false,
  }) async => [];

  @override
  Future<List<AlbumPhotoView>> loadFavoritePhotos({
    bool includeUploads = false,
  }) async => [];

  @override
  Future<AssetView?> getAsset(String assetId) async => null;

  @override
  Future<void> setHidden(String assetId, bool hidden) async {}

  @override
  Future<void> setFavorite(String assetId, bool favorite) async {}

  @override
  Future<ScanReportView> scanUnmaterializedImages() async => ScanReportView(
    scannedMessages: BigInt.zero,
    materializedImages: BigInt.zero,
    failedImages: BigInt.zero,
  );
}

void main() {
  testWidgets('shelf load failure offers a working retry', (tester) async {
    final pending = Completer<List<AlbumBucketView>>();
    final repo = ControllableAlbumRepository()..pendingBuckets = pending;
    await tester.pumpWidget(
      MaterialApp(
        theme: KeveraTheme.light(),
        home: AlbumShelfPage(repository: repo),
      ),
    );
    pending.completeError(StateError('load failed'));
    await tester.pumpAndSettle();
    expect(find.text('相册加载失败'), findsOneWidget);
    await tester.tap(find.text('重试'));
    await tester.pumpAndSettle();
    expect(find.text('相册加载失败'), findsNothing);
    expect(find.text('我的收藏'), findsOneWidget);
  });

  group('AlbumShelfPage UI', () {
    testWidgets('displays empty state when no buckets exist', (tester) async {
      final repo = FakeAlbumRepository();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(body: AlbumShelfPage(repository: repo)),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('相册中暂无照片'), findsOneWidget);
      expect(find.byIcon(Icons.photo_library_outlined), findsOneWidget);
      expect(find.byType(KeEmptyState), findsOneWidget);
      expect(find.byType(KeSwitch), findsOneWidget);
    });

    testWidgets('renders character bucket cards and responds to tap', (
      tester,
    ) async {
      final repo = FakeAlbumRepository()
        ..buckets = [
          AlbumBucketView(
            characterId: 'char-1',
            characterName: 'Alice',
            coverAssetId: 'asset-1',
            photoCount: 5,
            latestPhotoAtMs: 1700000000000,
          ),
          AlbumBucketView(
            characterId: null,
            characterName: 'Unbound',
            coverAssetId: 'asset-2',
            photoCount: 1,
            latestPhotoAtMs: 1600000000000,
          ),
        ];

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(body: AlbumShelfPage(repository: repo)),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Alice'), findsOneWidget);
      expect(find.text('5 张照片'), findsOneWidget);
      expect(find.text('Unbound'), findsOneWidget);
      expect(find.text('1 张照片'), findsOneWidget);

      // Tap on Alice's bucket
      await tester.ensureVisible(find.text('Alice'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Alice'));
      await tester.pumpAndSettle();

      expect(find.byType(AlbumDetailPage), findsOneWidget);
    });

    testWidgets(
      'tapping scan calls scanUnmaterializedImages and shows snackbar',
      (tester) async {
        final repo = FakeAlbumRepository()
          ..scanResult = ScanReportView(
            scannedMessages: BigInt.from(5),
            materializedImages: BigInt.from(3),
            failedImages: BigInt.zero,
          );

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: Scaffold(body: AlbumShelfPage(repository: repo)),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.byIcon(Icons.sync_outlined));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 100));

        expect(find.text('成功恢复 3 张生成图片'), findsOneWidget);
      },
    );

    testWidgets(
      'renders favorite card and navigates to favorites detail on tap',
      (tester) async {
        final repo = FakeAlbumRepository()
          ..favoriteBucket = const AlbumBucketView(
            characterId: '__favorites__',
            characterName: '收藏夹',
            coverAssetId: 'fav-asset-1',
            photoCount: 3,
            latestPhotoAtMs: 1700000000000,
          );

        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light(),
            home: Scaffold(body: AlbumShelfPage(repository: repo)),
          ),
        );
        await tester.pumpAndSettle();

        expect(
          find.byKey(const ValueKey('album_favorites_card')),
          findsOneWidget,
        );
        expect(find.text('我的收藏'), findsOneWidget);
        expect(find.text('3 张照片'), findsOneWidget);

        await tester.tap(find.byKey(const ValueKey('album_favorites_card')));
        await tester.pumpAndSettle();

        expect(find.byType(AlbumDetailPage), findsOneWidget);
        expect(find.text('收藏夹'), findsOneWidget);
      },
    );

    testWidgets('rapid includeUploads toggles drop stale load results', (
      tester,
    ) async {
      final repo = ControllableAlbumRepository();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(body: AlbumShelfPage(repository: repo)),
        ),
      );
      await tester.pumpAndSettle();

      // First toggle: park the load on completers (slow request).
      final firstBuckets = Completer<List<AlbumBucketView>>();
      final firstFavorite = Completer<AlbumBucketView?>();
      repo.pendingBuckets = firstBuckets;
      repo.pendingFavoriteBucket = firstFavorite;
      await tester.tap(find.text('包含我发送的图片'));
      await tester.pump();

      // Second toggle before the first finishes (fast overtakes slow).
      final secondBuckets = Completer<List<AlbumBucketView>>();
      final secondFavorite = Completer<AlbumBucketView?>();
      repo.pendingBuckets = secondBuckets;
      repo.pendingFavoriteBucket = secondFavorite;
      await tester.tap(find.text('包含我发送的图片'));
      await tester.pump();

      // Newest request completes first: shows bucket B.
      secondBuckets.complete([
        const AlbumBucketView(
          characterId: 'char-b',
          characterName: 'Bob',
          coverAssetId: 'asset-b',
          photoCount: 1,
          latestPhotoAtMs: 1700000000000,
        ),
      ]);
      secondFavorite.complete(null);
      await tester.pumpAndSettle();

      expect(find.text('Bob'), findsOneWidget);

      // Stale first request completes afterwards: must be dropped.
      firstBuckets.complete([
        const AlbumBucketView(
          characterId: 'char-a',
          characterName: 'Alice',
          coverAssetId: 'asset-a',
          photoCount: 1,
          latestPhotoAtMs: 1700000000000,
        ),
      ]);
      firstFavorite.complete(null);
      await tester.pumpAndSettle();

      expect(find.text('Bob'), findsOneWidget);
      expect(find.text('Alice'), findsNothing);
    });
  });
}
