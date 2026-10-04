import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/l10n/app_localizations.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/rp/album/album_photo_viewer.dart';
import 'package:kevera_next/rp/album/album_repository.dart';
import 'package:kevera_next/src/rust/api/album.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

import '../toast_test_support.dart';

class FakeAlbumRepository implements AlbumRepository {
  final Set<String> hiddenAssets = {};
  final Map<String, bool> favoriteMap = {};
  final Map<String, AssetView> assets = {};

  @override
  Future<List<AlbumBucketView>> loadBuckets() async => [];

  @override
  Future<AlbumBucketView?> loadFavoriteBucket() async => null;

  @override
  Future<List<AlbumPhotoView>> loadPhotos(String? characterId) async => [];

  @override
  Future<List<AlbumPhotoView>> loadFavoritePhotos() async => [];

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

class FakeDocumentBridge extends DocumentPlatformBridge {
  FakeDocumentBridge({this.galleryResult = false, this.documentResult = false});

  final bool galleryResult;
  final bool documentResult;
  bool throwOnGallery = false;
  int galleryCalls = 0;
  int documentCalls = 0;

  @override
  Future<bool> saveImageToGallery({
    required String sourcePath,
    required String filename,
    required String mimeType,
  }) async {
    galleryCalls++;
    if (throwOnGallery) throw StateError('gallery rejected');
    return galleryResult;
  }

  @override
  Future<bool> saveDocument({
    required String sourcePath,
    required String suggestedName,
    required String mimeType,
  }) async {
    documentCalls++;
    return documentResult;
  }
}

void main() {
  setUpToastMock();
  group('AlbumPhotoViewer UI', () {
    final photos = [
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
        isFavorite: false,
      ),
      AlbumPhotoView(
        assetId: 'asset-2',
        conversationId: 'conv-2',
        messageId: 'msg-2',
        takenAtMs: 1690000000000,
        displayTitle: '山间日落',
        prompt: null,
        width: 800,
        height: 600,
        byteSize: BigInt.from(1024),
        isFavorite: true,
      ),
    ];

    testWidgets(
      'displays white canvas, persisted title and complete information',
      (tester) async {
        final repo = FakeAlbumRepository();

        await tester.pumpWidget(
          MaterialApp(
            locale: const Locale('zh'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: const [Locale('en'), Locale('zh')],
            theme: KeveraTheme.light(),
            home: AlbumPhotoViewer(
              repository: repo,
              photos: photos,
              initialIndex: 0,
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(
          tester.widget<Scaffold>(find.byType(Scaffold)).backgroundColor,
          Colors.white,
        );
        expect(find.text('海边少女'), findsOneWidget);
        expect(find.text('AI生成'), findsNothing);
        await tester.tap(find.byTooltip('照片信息'));
        await tester.pumpAndSettle();
        expect(find.text('海边少女。柔和光线'), findsOneWidget);
        expect(find.text('1024 × 1024 · 2048 字节'), findsOneWidget);
      },
    );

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
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          theme: KeveraTheme.light(),
          home: AlbumPhotoViewer(repository: repo, photos: [photos.first]),
        ),
      );
      await tester.pumpAndSettle();

      final image = tester.widget<Image>(find.byType(Image).first);
      expect((image.image as FileImage).file.path, file.path);
    });

    testWidgets('cancelled or rejected gallery save never reports success', (
      tester,
    ) async {
      final tempDirectory = Directory.systemTemp.createTempSync(
        'kevera-album-save-test-',
      );
      addTearDown(() => tempDirectory.deleteSync(recursive: true));
      final file = File('${tempDirectory.path}/photo.png')
        ..writeAsBytesSync(
          base64Decode(
            'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
          ),
        );
      final repo = FakeAlbumRepository();
      repo.assets['asset-1'] = AssetView(
        id: 'asset-1',
        mimeType: 'image/png',
        byteSize: BigInt.from(file.lengthSync()),
        width: 1,
        height: 1,
        displayPath: file.path,
      );
      final bridge = FakeDocumentBridge();

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('en'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          home: AlbumPhotoViewer(
            repository: repo,
            photos: [photos.first],
            documentBridge: bridge,
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Save to gallery'));
      await tester.pumpAndSettle();
      expect(bridge.galleryCalls, 1);
      expect(bridge.documentCalls, 1);
      expect(toastCalls, isEmpty);

      bridge.throwOnGallery = true;
      await tester.tap(find.byTooltip('Save to gallery'));
      await tester.pumpAndSettle();
      expectToast('Could not save image.');
      expect(toastCalls, hasLength(1));
    });

    testWidgets('navigates to original message when chat button is tapped', (
      tester,
    ) async {
      final repo = FakeAlbumRepository();
      String? navigatedConvId;
      String? navigatedMsgId;

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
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

      await tester.tap(find.byTooltip('更多'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('跳转至消息'));
      await tester.pumpAndSettle();

      expect(navigatedConvId, 'conv-1');
      expect(navigatedMsgId, 'msg-1');
    });

    testWidgets('toggling floating favorite button calls setFavorite', (
      tester,
    ) async {
      final repo = FakeAlbumRepository();

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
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
      expectToast('已添加到收藏');
      // Now shows favorite icon
      expect(find.byIcon(Icons.favorite), findsOneWidget);
    });

    testWidgets('hiding photo invokes repository and removes photo from view', (
      tester,
    ) async {
      final repo = FakeAlbumRepository();

      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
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
      await tester.tap(find.byIcon(Icons.more_horiz));
      await tester.pumpAndSettle();

      // Tap Hide Photo
      await tester.tap(find.text('隐藏照片'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(repo.hiddenAssets.contains('asset-1'), isTrue);
      expectToast('照片已隐藏');
      // After hiding asset-1, remaining is 1 photo
      expect(find.text('山间日落'), findsOneWidget);
      expect(
        find.byKey(const ValueKey('photo_thumbnail_asset-1')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('photo_thumbnail_asset-2')),
        findsOneWidget,
      );
    });

    testWidgets('filmstrip and swipe stay synchronized; tap toggles controls', (
      tester,
    ) async {
      final repo = FakeAlbumRepository();
      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          home: AlbumPhotoViewer(repository: repo, photos: photos),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('photo_thumbnail_asset-2')));
      await tester.pumpAndSettle();
      expect(find.text('山间日落'), findsOneWidget);
      await tester.tap(find.byTooltip('照片信息'));
      await tester.pumpAndSettle();
      expect(find.text('未记录 Prompt'), findsOneWidget);
      Navigator.of(tester.element(find.text('未记录 Prompt'))).pop();
      await tester.pumpAndSettle();
      await tester.drag(find.byType(PageView), const Offset(600, 0));
      await tester.pumpAndSettle();
      expect(find.text('海边少女'), findsOneWidget);
      final first = tester.widget<Semantics>(
        find
            .ancestor(
              of: find.byKey(const ValueKey('photo_thumbnail_asset-1')),
              matching: find.byType(Semantics),
            )
            .first,
      );
      expect(first.properties.selected, true);
      await tester.tapAt(tester.getCenter(find.byType(PageView)));
      await tester.pumpAndSettle();
      expect(
        tester
            .widgetList<AnimatedOpacity>(find.byType(AnimatedOpacity))
            .every((w) => w.opacity == 0),
        true,
      );
      await tester.tapAt(tester.getCenter(find.byType(PageView)));
      await tester.pumpAndSettle();
      expect(
        tester
            .widgetList<AnimatedOpacity>(find.byType(AnimatedOpacity))
            .every((w) => w.opacity == 1),
        true,
      );
    });

    testWidgets(
      'white viewer supports narrow screens and enlarged text in dark app',
      (tester) async {
        tester.view.physicalSize = const Size(393, 852);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);
        await tester.pumpWidget(
          MaterialApp(
            locale: const Locale('zh'),
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: const [Locale('en'), Locale('zh')],
            theme: KeveraTheme.dark(),
            builder: (context, child) => MediaQuery(
              data: MediaQuery.of(context).copyWith(
                textScaler: TextScaler.linear(1.3),
                padding: const EdgeInsets.only(top: 32, bottom: 24),
              ),
              child: child!,
            ),
            home: AlbumPhotoViewer(
              repository: FakeAlbumRepository(),
              photos: [
                AlbumPhotoView(
                  assetId: 'long',
                  conversationId: 'conv',
                  messageId: 'msg',
                  takenAtMs: 0,
                  displayTitle: '一个需要在窄屏中正确省略而不会挤压按钮的很长很长的标题',
                  prompt: '完整提示词。' * 120,
                  width: 1024,
                  height: 768,
                  byteSize: BigInt.one,
                  isFavorite: false,
                ),
              ],
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(
          tester.widget<Scaffold>(find.byType(Scaffold)).backgroundColor,
          Colors.white,
        );
        expect(tester.takeException(), isNull);
        await tester.tap(find.byTooltip('照片信息'));
        await tester.pumpAndSettle();
        expect(find.text('完整提示词。' * 120), findsOneWidget);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets('hiding the final photo returns to the album', (tester) async {
      final repo = FakeAlbumRepository();
      await tester.pumpWidget(
        MaterialApp(
          locale: const Locale('zh'),
          localizationsDelegates: AppLocalizations.localizationsDelegates,
          supportedLocales: const [Locale('en'), Locale('zh')],
          home: Builder(
            builder: (context) => Scaffold(
              body: TextButton(
                onPressed: () => Navigator.of(context).push(
                  MaterialPageRoute<void>(
                    builder: (_) => AlbumPhotoViewer(
                      repository: repo,
                      photos: [photos.first],
                    ),
                  ),
                ),
                child: const Text('相册'),
              ),
            ),
          ),
        ),
      );
      await tester.tap(find.text('相册'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('更多'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('隐藏照片'));
      await tester.pumpAndSettle();
      expect(repo.hiddenAssets, contains('asset-1'));
      expect(find.byType(AlbumPhotoViewer), findsNothing);
      expect(find.text('相册'), findsOneWidget);
    });
  });
}
