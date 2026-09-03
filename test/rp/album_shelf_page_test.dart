import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/rp/album/album_detail_page.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/rp/album/album_shelf_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

class FakeAlbumRepository implements AlbumRepository {
  List<AlbumBucketView> buckets = [];
  int scanResult = 0;

  @override
  Future<List<AlbumBucketView>> loadBuckets() async => buckets;

  @override
  Future<List<AlbumPhotoView>> loadPhotos(String? characterId) async => [];

  @override
  Future<Uint8List> loadPhotoBytes(String assetId) async => Uint8List(0);

  @override
  Future<AssetView?> getAsset(String assetId) async => null;

  @override
  Future<void> setHidden(String assetId, bool hidden) async {}

  @override
  Future<int> scanUnmaterializedImages() async => scanResult;
}

void main() {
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

      expect(find.text('No photos in album yet.'), findsOneWidget);
      expect(find.byIcon(Icons.photo_library_outlined), findsOneWidget);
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
      expect(find.text('5 photos'), findsOneWidget);
      expect(find.text('Unbound'), findsOneWidget);
      expect(find.text('1 photo'), findsOneWidget);

      // Tap on Alice's bucket
      await tester.tap(find.text('Alice'));
      await tester.pumpAndSettle();

      expect(find.byType(AlbumDetailPage), findsOneWidget);
    });

    testWidgets(
      'tapping scan calls scanUnmaterializedImages and shows snackbar',
      (tester) async {
        final repo = FakeAlbumRepository()..scanResult = 3;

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

        expect(find.text('Recovered 3 generated photos.'), findsOneWidget);
      },
    );
  });
}
