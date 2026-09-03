import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/chat/widgets/ke_markdown.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('KeMarkdown Widget', () {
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
