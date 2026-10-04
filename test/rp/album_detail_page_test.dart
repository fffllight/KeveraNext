import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/rp/album/album_detail_page.dart';
import 'package:kevera_next/rp/album/album_photo_viewer.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/src/rust/api/album.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

import '../toast_test_support.dart';

class FakeAlbumRepository implements AlbumRepository {
  List<AlbumPhotoView> photos = [];
  bool failLoad = false;
  bool failHide = false;
  List<AlbumPhotoView> favoritePhotos = [];
  final Map<String, bool> favoriteMap = {};

  @override
  Future<List<AlbumBucketView>> loadBuckets() async => [];

  @override
  Future<AlbumBucketView?> loadFavoriteBucket() async => null;

  @override
  Future<List<AlbumPhotoView>> loadPhotos(String? characterId) async {
    if (failLoad) throw StateError("load failed");
    return photos;
  }

  @override
  Future<List<AlbumPhotoView>> loadFavoritePhotos() async => favoritePhotos;

  @override
  Future<AssetView?> getAsset(String assetId) async => null;

  @override
  Future<void> setHidden(String assetId, bool hidden) async {
    if (failHide) throw StateError("hide failed");
  }

  @override
  Future<void> setFavorite(String assetId, bool favorite) async {
    favoriteMap[assetId] = favorite;
  }

  @override
  Future<ScanReportView> scanUnmaterializedImages() async => ScanReportView(
    scannedMessages: BigInt.zero,
    materializedImages: BigInt.zero,
    failedImages: BigInt.zero,
  );
}

void main() {
  setUpToastMock();
  testWidgets('load failure can retry and hide failure keeps the photo', (
    tester,
  ) async {
    final repo = FakeAlbumRepository()
      ..failLoad = true
      ..failHide = true;
    repo.photos = [
      AlbumPhotoView(
        assetId: 'asset-1',
        conversationId: 'conv-1',
        messageId: 'msg-1',
        takenAtMs: 0,
        displayTitle: '海边少女',
        prompt: '海边少女。柔和光线',
        width: 1,
        height: 1,
        byteSize: BigInt.one,
        isFavorite: false,
      ),
    ];
    const bucket = AlbumBucketView(
      characterId: 'char-1',
      characterName: 'Alice',
      coverAssetId: 'asset-1',
      photoCount: 1,
      latestPhotoAtMs: 0,
    );
    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('zh'),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: const [Locale('en'), Locale('zh')],
        theme: KeveraTheme.light(),
        home: AlbumDetailPage(repository: repo, bucket: bucket),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('相册加载失败'), findsOneWidget);
    expect(find.text('该相册暂无照片'), findsNothing);
    repo.failLoad = false;
    await tester.tap(find.text('重试'));
    await tester.pumpAndSettle();
    final tile = find.byKey(const ValueKey('photo_tile_asset-1'));
    expect(tile, findsOneWidget);
    await tester.longPress(tile);
    await tester.pumpAndSettle();
    await tester.tap(find.text('隐藏照片'));
    await tester.pumpAndSettle();
    expectToast('隐藏照片失败，请重试。');
    expect(tile, findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  group('AlbumDetailPage UI', () {
    testWidgets('renders photo grid without origin controls', (tester) async {
      final repo = FakeAlbumRepository()
        ..photos = [
          AlbumPhotoView(
            assetId: 'asset-1',
            conversationId: 'conv-1',
            messageId: 'msg-1',
            takenAtMs: 1700000000000,
            displayTitle: '海边少女',
            prompt: '海边少女。柔和光线',
            width: 1024,
            height: 1024,
            byteSize: BigInt.from(2048),
            isFavorite: true,
          ),
          AlbumPhotoView(
            assetId: 'asset-2',
            conversationId: 'conv-1',
            messageId: 'msg-2',
            takenAtMs: 1690000000000,
            displayTitle: '海边少女',
            prompt: '海边少女。柔和光线',
            width: 800,
            height: 600,
            byteSize: BigInt.from(1024),
            isFavorite: false,
          ),
        ];

      final bucket = AlbumBucketView(
        characterId: 'char-1',
        characterName: 'Alice',
        coverAssetId: 'asset-1',
        photoCount: 2,
        latestPhotoAtMs: 1700000000000,
      );

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: AlbumDetailPage(repository: repo, bucket: bucket),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Alice'), findsOneWidget);
      expect(find.byKey(const ValueKey('photo_tile_asset-1')), findsOneWidget);
      expect(find.byKey(const ValueKey('photo_tile_asset-2')), findsOneWidget);
      expect(find.text('AI'), findsNothing);
      expect(find.text('包含我发送的图片'), findsNothing);
      // asset-1 has isFavorite = true, so favorite heart icon exists
      expect(find.byIcon(Icons.favorite), findsOneWidget);

      // Tap on photo tile
      await tester.tap(find.byKey(const ValueKey('photo_tile_asset-1')));
      await tester.pumpAndSettle();

      expect(find.byType(AlbumPhotoViewer), findsOneWidget);
    });

    testWidgets('shows empty state when character has no photos', (
      tester,
    ) async {
      final repo = FakeAlbumRepository()..photos = [];

      final bucket = AlbumBucketView(
        characterId: 'char-empty',
        characterName: 'Empty',
        coverAssetId: '',
        photoCount: 0,
        latestPhotoAtMs: 0,
      );

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: AlbumDetailPage(repository: repo, bucket: bucket),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('该相册暂无照片'), findsOneWidget);
    });

    testWidgets(
      'loads favorite photos in favorites bucket mode and toggles favorite via long press',
      (tester) async {
        final repo = FakeAlbumRepository()
          ..favoritePhotos = [
            AlbumPhotoView(
              assetId: 'fav-1',
              conversationId: 'conv-fav',
              messageId: 'msg-fav',
              takenAtMs: 1700000000000,
              displayTitle: '海边少女',
              prompt: '海边少女。柔和光线',
              width: 1024,
              height: 1024,
              byteSize: BigInt.from(2048),
              isFavorite: true,
            ),
          ];

        const bucket = AlbumBucketView(
          characterId: '__favorites__',
          characterName: '收藏夹',
          coverAssetId: 'fav-1',
          photoCount: 1,
          latestPhotoAtMs: 1700000000000,
        );

        await tester.pumpWidget(
          MaterialApp(
            locale: const Locale('zh'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: const [Locale('en'), Locale('zh')],
            theme: KeveraTheme.light(),
            home: AlbumDetailPage(repository: repo, bucket: bucket),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.text('我的收藏'), findsOneWidget);
        expect(find.byKey(const ValueKey('photo_tile_fav-1')), findsOneWidget);

        // Long press on photo tile
        await tester.longPress(find.byKey(const ValueKey('photo_tile_fav-1')));
        await tester.pumpAndSettle();

        expect(find.text('取消收藏'), findsOneWidget);
        await tester.tap(find.text('取消收藏'));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 100));

        expect(repo.favoriteMap['fav-1'], false);
      },
    );
  });
}
