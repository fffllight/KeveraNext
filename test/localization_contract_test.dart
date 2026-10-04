import 'dart:convert';
import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/conversations/conversation_preview.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/src/rust/api/conversations.dart';

void main() {
  test(
    'background localization uses the same supported-locale fallback as the UI',
    () {
      expect(appLocalizationsFor(const Locale('fr', 'FR')).newChat, 'New chat');
      expect(appLocalizationsFor(const Locale('en', 'GB')).newChat, 'New chat');
      expect(appLocalizationsFor(const Locale('zh', 'CN')).newChat, '新建聊天');
    },
  );

  test('English and Simplified Chinese ARB files expose the same messages', () {
    Set<String> messageKeys(String path) {
      final source = File(path).readAsStringSync();
      final topLevelKeys = RegExp(
        r'^  "([^"]+)"\s*:',
        multiLine: true,
      ).allMatches(source).map((match) => match.group(1)!).toList();
      expect(
        topLevelKeys.toSet().length,
        topLevelKeys.length,
        reason: '$path contains duplicate ARB keys.',
      );
      final json = jsonDecode(source) as Map<String, Object?>;
      return json.keys.where((key) => !key.startsWith('@')).toSet();
    }

    expect(
      messageKeys('lib/l10n/app_zh.arb'),
      messageKeys('lib/l10n/app_en.arb'),
    );
  });

  test('Flutter UI does not introduce direct static display strings', () {
    final patterns = <RegExp>[
      RegExp(
        r'''\b(?:Text|SelectableText)\(\s*(?:const\s+)?(['"])(.*?)\1''',
        multiLine: true,
        dotAll: true,
      ),
      RegExp(
        r'''\b(?:title|subtitle|header|footer|label|tooltip|hintText|helperText|errorText|semanticLabel|message)\s*:\s*(?:const\s+)?(['"])(.*?)\1''',
        multiLine: true,
        dotAll: true,
      ),
    ];
    final offenders = <String>[];

    for (final file in Directory(
      'lib',
    ).listSync(recursive: true).whereType<File>()) {
      if (!file.path.endsWith('.dart') ||
          file.path.contains('/l10n/') ||
          file.path.contains('/src/rust/')) {
        continue;
      }
      final source = file.readAsStringSync();
      for (final pattern in patterns) {
        for (final match in pattern.allMatches(source)) {
          final literal = match.group(2)!;
          if (literal.contains(r'$') && !literal.contains('}')) continue;
          final staticText = literal
              .replaceAll(RegExp(r'\\[nrt]'), '')
              .replaceAll(RegExp(r'\$\{[^}]*\}'), '')
              .replaceAll(RegExp(r'\$\{[^}]*$'), '')
              .replaceAll(RegExp(r'\$[A-Za-z_]\w*'), '');
          if (!RegExp(r'[A-Za-z\u3400-\u9fff]').hasMatch(staticText)) {
            continue;
          }
          final line =
              '\n'.allMatches(source.substring(0, match.start)).length + 1;
          offenders.add('${file.path}:$line: $literal');
        }
      }
    }

    expect(
      offenders,
      isEmpty,
      reason: 'Move user-visible static strings to AppLocalizations/ARB.',
    );
  });

  test('Android notification UI uses localized string resources', () {
    final manifest = File('android/app/src/main/AndroidManifest.xml')
        .readAsStringSync();
    expect(manifest, contains('android:label="@string/app_name"'));

    final renderer = File(
      'android/app/src/main/kotlin/com/ss/kevera_next/GenerationNotificationRenderer.kt',
    ).readAsStringSync();
    final directDisplayString = RegExp(
      r'''(?:NotificationChannel|NotificationCompat\.Action\.Builder)\(\s*[^,]+,\s*"|\.setContent(?:Title|Text)\(\s*"''',
      multiLine: true,
      dotAll: true,
    );
    expect(
      directDisplayString.hasMatch(renderer),
      isFalse,
      reason: 'Move Android notification strings to res/values*/strings.xml.',
    );
  });

  test('Rust Core exposes structured errors instead of display text', () {
    final source = File('rust/src/error.rs').readAsStringSync();
    expect(source, contains('pub code: String'));
    expect(source, isNot(contains('pub user_message: String')));
    final generationStorage = File('rust/src/storage/generation.rs')
        .readAsStringSync();
    expect(
      generationStorage,
      isNot(contains('Generation was interrupted when the app stopped.')),
    );
  });

  test(
    'structured conversation preview codes localize without changing text',
    () {
      ConversationSummaryView summary({
        String? text,
        String? code,
        int? imageCount,
      }) => ConversationSummaryView(
        id: 'conversation-1',
        title: 'Title',
        isPinned: false,
        isArchived: false,
        createdAtMs: 0,
        lastActivityAtMs: 0,
        promptPresetId: 'preset-1',
        promptPresetName: 'Preset',
        lastMessagePreview: text,
        lastMessagePreviewCode: code,
        lastMessagePreviewImageCount: imageCount,
      );

      final english = appLocalizationsFor(const Locale('en'));
      final chinese = appLocalizationsFor(const Locale('zh'));
      expect(
        localizedConversationPreview(
          english,
          summary(code: 'generation_interrupted'),
        ),
        'Generation interrupted',
      );
      expect(
        localizedConversationPreview(
          chinese,
          summary(code: 'image_count', imageCount: 2),
        ),
        '[2 张图片]',
      );
      expect(
        localizedConversationPreview(
          chinese,
          summary(text: 'Original model output'),
        ),
        'Original model output',
      );
    },
  );
}
