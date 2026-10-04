import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/rp/album/album_detail_page.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/rp/album/album_shelf_page.dart';
import 'package:kevera_next/src/rust/api/album.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

import '../toast_test_support.dart';

class FakeAlbumRepository implements AlbumRepository {
  List<AlbumBucketView> buckets = [];
  bool failLoad = false;
  AlbumBucketView? favoriteBucket;
  List<AlbumPhotoView> favoritePhotos = [];
  ScanReportView scanResult = ScanReportView(
    scannedMessages: BigInt.zero,
    materializedImages: BigInt.zero,
    failedImages: BigInt.zero,
  );

  @override
  Future<List<AlbumBucketView>> loadBuckets() async {
    if (failLoad) throw StateError("load failed");
    return buckets;
  }

  @override
  Future<AlbumBucketView?> loadFavoriteBucket() async => favoriteBucket;

  @override
  Future<List<AlbumPhotoView>> loadPhotos(String? characterId) async => [];

  @override
  Future<List<AlbumPhotoView>> loadFavoritePhotos() async => favoritePhotos;

  @override
  Future<AssetView?> getAsset(String assetId) async => null;

  @override
  Future<void> setHidden(String assetId, bool hidden) async {}

  @override
  Future<void> setFavorite(String assetId, bool favorite) async {}

  @override
  Future<ScanReportView> scanUnmaterializedImages() async => scanResult;
}

void main() {
  setUpToastMock();
  testWidgets('shelf load failure offers a working retry', (tester) async {
    final repo = FakeAlbumRepository()..failLoad = true;
    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('zh'),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: const [Locale('en'), Locale('zh')],
        theme: KeveraTheme.light(),
        home: AlbumShelfPage(repository: repo),
      ),
    );

    await tester.pumpAndSettle();
    expect(find.text('相册加载失败'), findsOneWidget);
    repo.failLoad = false;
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
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: Scaffold(body: AlbumShelfPage(repository: repo)),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('相册中暂无照片'), findsOneWidget);
      expect(find.byIcon(Icons.photo_library_outlined), findsOneWidget);
      expect(find.byType(KeEmptyState), findsOneWidget);
      expect(find.byType(KeSwitch), findsNothing);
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
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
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
      'tapping scan calls scanUnmaterializedImages and shows system toast',
      (tester) async {
        final repo = FakeAlbumRepository()
          ..scanResult = ScanReportView(
            scannedMessages: BigInt.from(5),
            materializedImages: BigInt.from(3),
            failedImages: BigInt.zero,
          );

        await tester.pumpWidget(
          MaterialApp(
            locale: const Locale('zh'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: const [Locale('en'), Locale('zh')],
            theme: KeveraTheme.light(),
            home: Scaffold(body: AlbumShelfPage(repository: repo)),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.byIcon(Icons.sync_outlined));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 100));

        expectToast('成功恢复 3 张生成图片');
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
            locale: const Locale('zh'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: const [Locale('en'), Locale('zh')],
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
        expect(find.text('我的收藏'), findsOneWidget);
      },
    );
  });
}
