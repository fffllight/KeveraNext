import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/album/album_photo_viewer.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

class FakeAlbumRepository implements AlbumRepository {
  final Set<String> hiddenAssets = {};
  final Map<String, bool> favoriteMap = {};
  final Map<String, AssetView> assets = {};

  @override
  Future<List<AlbumBucketView>> loadBuckets({
    bool includeUploads = false,
  }) async => [];

  @override
  Future<AlbumBucketView?> loadFavoriteBucket({
    bool includeUploads = false,
  }) async => null;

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
  Future<AssetView?> getAsset(String assetId) async => assets[assetId];

  @override
  Future<void> setHidden(String assetId, bool hidden) async {
    if (hidden) {
      hiddenAssets.add(assetId);
    } else {
      hiddenAssets.remove(assetId);
    }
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
  group('AlbumPhotoViewer UI', () {
    final photos = [
      AlbumPhotoView(
        assetId: 'asset-1',
        conversationId: 'conv-1',
        messageId: 'msg-1',
        takenAtMs: 1700000000000,
        origin: 'generated',
        width: 1024,
        height: 1024,
        byteSize: BigInt.from(2048),
        isFavorite: false,
      ),
      AlbumPhotoView(
        assetId: 'asset-2',
        conversationId: 'conv-2',
        messageId: 'msg-2',
        takenAtMs: 1690000000000,
        origin: 'upload',
        width: 800,
        height: 600,
        byteSize: BigInt.from(1024),
        isFavorite: true,
      ),
    ];

    testWidgets('displays photo viewer with metadata and origin badge', (
      tester,
    ) async {
      final repo = FakeAlbumRepository();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: AlbumPhotoViewer(
            repository: repo,
            photos: photos,
            initialIndex: 0,
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('1 / 2'), findsOneWidget);
      expect(find.text('AI生成'), findsOneWidget);
      expect(find.text('1024 × 1024'), findsOneWidget);
    });

    testWidgets('renders directly from the managed asset path', (tester) async {
      final tempDirectory = Directory.systemTemp.createTempSync(
        'kevera-album-test-',
      );
      addTearDown(() => tempDirectory.deleteSync(recursive: true));
      final bytes = base64Decode(
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
      );
      final file = File('${tempDirectory.path}/photo.png')
        ..writeAsBytesSync(bytes);
      final repo = FakeAlbumRepository();
      repo.assets['asset-1'] = AssetView(
        id: 'asset-1',
        mimeType: 'image/png',
        byteSize: BigInt.from(bytes.length),
        width: 1,
        height: 1,
        displayPath: file.path,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: AlbumPhotoViewer(repository: repo, photos: [photos.first]),
        ),
      );
      await tester.pumpAndSettle();

      final image = tester.widget<Image>(find.byType(Image));
      expect((image.image as FileImage).file.path, file.path);
    });

    testWidgets('navigates to original message when chat button is tapped', (
      tester,
    ) async {
      final repo = FakeAlbumRepository();
      String? navigatedConvId;
      String? navigatedMsgId;

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: AlbumPhotoViewer(
            repository: repo,
            photos: photos,
            initialIndex: 0,
            onNavigateToMessage: (convId, msgId) {
              navigatedConvId = convId;
              navigatedMsgId = msgId;
            },
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byIcon(Icons.chat_bubble_outline));
      await tester.pumpAndSettle();

      expect(navigatedConvId, 'conv-1');
      expect(navigatedMsgId, 'msg-1');
    });

    testWidgets('toggling favorite button in AppBar calls setFavorite', (
      tester,
    ) async {
      final repo = FakeAlbumRepository();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: AlbumPhotoViewer(
            repository: repo,
            photos: photos,
            initialIndex: 0,
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Initial photo (asset-1) is not favorite -> shows favorite_border
      expect(find.byIcon(Icons.favorite_border), findsOneWidget);
      expect(find.byIcon(Icons.favorite), findsNothing);

      // Tap favorite button
      await tester.tap(
        find.byKey(const ValueKey('photo_viewer_favorite_button')),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(repo.favoriteMap['asset-1'], true);
      expect(find.text('已添加到收藏'), findsOneWidget);
      // Now shows favorite icon
      expect(find.byIcon(Icons.favorite), findsOneWidget);
    });

    testWidgets('hiding photo invokes repository and removes photo from view', (
      tester,
    ) async {
      final repo = FakeAlbumRepository();

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: AlbumPhotoViewer(
            repository: repo,
            photos: photos,
            initialIndex: 0,
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Open overflow menu
      await tester.tap(find.byIcon(Icons.more_vert));
      await tester.pumpAndSettle();

      // Tap Hide Photo
      await tester.tap(find.text('隐藏照片'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(repo.hiddenAssets.contains('asset-1'), isTrue);
      expect(find.text('照片已隐藏'), findsOneWidget);
      // After hiding asset-1, remaining is 1 photo
      expect(find.text('1 / 1'), findsOneWidget);
      expect(find.text('发送图片'), findsOneWidget);
    });
  });
}
