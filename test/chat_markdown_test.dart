import 'package:flutter/material.dart';
import 'package:flutter/cupertino.dart'
    show CupertinoTextMagnifier, cupertinoTextSelectionHandleControls;
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/widgets/ke_markdown.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('KeMarkdown Widget', () {
    testWidgets('links follow the accent when the app theme changes', (
      tester,
    ) async {
      for (final theme in [KeveraTheme.light(), KeveraTheme.dark()]) {
        await tester.pumpWidget(
          MaterialApp(
            theme: theme,
            home: const Scaffold(
              body: KeMarkdown(data: '[Link](https://example.com)'),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final linkColors = <Color?>[];
        for (final richText in tester.widgetList<RichText>(
          find.byType(RichText),
        )) {
          richText.text.visitChildren((span) {
            if (span is TextSpan && span.text == 'Link') {
              linkColors.add(span.style?.color);
            }
            return true;
          });
        }
        expect(linkColors, isNotEmpty);
        expect(
          linkColors,
          everyElement(theme.extension<KeTokens>()!.colors.accent),
        );
      }
    });

    testWidgets(
      'markdown owns selection and task markers without losing taps',
      (tester) async {
        var taps = 0;
        String? link;
        String? copied;
        tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          (call) async {
            if (call.method == 'Clipboard.setData') {
              copied =
                  (call.arguments as Map<dynamic, dynamic>)['text'] as String;
            }
            return null;
          },
        );
        await tester.pumpWidget(
          MaterialApp(
            theme: KeveraTheme.light().copyWith(
              platform: TargetPlatform.android,
            ),
            home: Scaffold(
              body: KeMarkdown(
                data: 'Paragraph\n\n[Link](https://example.com)\n\n- [x] Done\n- [ ] Todo',
                onTapText: () => taps++,
                onTapLink: (_, href, _) => link = href,
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(
          tester
              .widget<SelectableRegion>(find.byType(SelectableRegion))
              .selectionControls,
          same(cupertinoTextSelectionHandleControls),
        );
        expect(find.byIcon(Icons.check_box), findsNothing);
        expect(find.byIcon(Icons.check), findsOneWidget);
        expect(find.byIcon(Icons.check_box_outline_blank), findsNothing);
        final region = tester.widget<SelectableRegion>(
          find.byType(SelectableRegion),
        );
        final magnifierInfo = ValueNotifier<MagnifierInfo>(MagnifierInfo.empty);
        addTearDown(magnifierInfo.dispose);
        expect(
          region.magnifierConfiguration.magnifierBuilder(
            tester.element(find.byType(SelectableRegion)),
            MagnifierController(),
            magnifierInfo,
          ),
          isA<CupertinoTextMagnifier>(),
        );
        await tester.tap(find.text('Paragraph'));
        expect(taps, 1);
        await tester.tap(find.text('Link'));
        expect(link, 'https://example.com');
        expect(taps, 1);
        await tester.longPress(find.text('Paragraph'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Copy'));
        await tester.pumpAndSettle();
        expect(copied, 'Paragraph');
      },
    );

    testWidgets('renders markdown paragraphs, lists and code blocks', (
      tester,
    ) async {
      const markdown = '''
# Heading 1

This is **bold** text and *italic* text.

- Item 1
- Item 2

```dart
void main() {
  print("Hello");
}
```
''';

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: const Scaffold(
            body: SingleChildScrollView(child: KeMarkdown(data: markdown)),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Heading 1'), findsOneWidget);
      expect(find.text('This is bold text and italic text.'), findsOneWidget);
      expect(find.text('Item 1'), findsOneWidget);
      expect(find.text('Item 2'), findsOneWidget);
      expect(find.text('dart'), findsOneWidget);
      expect(find.text('Copy'), findsOneWidget);
    });

    testWidgets('KeCodeBlock copy button copies code to clipboard', (
      tester,
    ) async {
      const code = 'final x = 42;';
      String? copiedText;

      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (MethodCall methodCall) async {
          if (methodCall.method == 'Clipboard.setData') {
            final args = methodCall.arguments as Map<dynamic, dynamic>;
            copiedText = args['text'] as String?;
            return null;
          }
          return null;
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: const Scaffold(
            body: KeCodeBlock(code: code, language: 'dart'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('dart'), findsOneWidget);
      expect(find.text('Copy'), findsOneWidget);

      await tester.tap(find.text('Copy'));
      await tester.pump();

      expect(copiedText, equals(code));
      expect(find.text('Copied'), findsOneWidget);

      await tester.pump(const Duration(seconds: 2));
    });
  });
}
