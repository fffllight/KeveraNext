import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

void main() {
  group('Paper & Wine Color System V2', () {
    for (final brightness in Brightness.values) {
      test('$brightness keeps Material colors aligned with Ke tokens', () {
        final isDark = brightness == Brightness.dark;
        final theme = isDark ? KeveraTheme.dark() : KeveraTheme.light();
        final colors = theme.extension<KeTokens>()!.colors;
        final scheme = theme.colorScheme;

        expect(theme.brightness, brightness);
        expect(colors.isDark, isDark);
        expect(colors.accent, Color(isDark ? 0xFFE0B6C4 : 0xFF6D4B57));
        expect(colors.page, Color(isDark ? 0xFF1B1917 : 0xFFF2F0EA));
        expect(scheme.primary, colors.accent);
        expect(scheme.onPrimary, colors.onAccent);
        expect(scheme.secondary, colors.secondaryAccent);
        expect(scheme.tertiary, colors.tertiaryAccent);
        expect(scheme.error, colors.danger);
        expect(scheme.onError, colors.onDanger);
        expect(scheme.surface, colors.surface);
        expect(scheme.onSurface, colors.textPrimary);
        expect(theme.scaffoldBackgroundColor, colors.page);
        expect(theme.floatingActionButtonTheme.backgroundColor, colors.accent);
        expect(
          theme.floatingActionButtonTheme.foregroundColor,
          colors.onAccent,
        );
      });
    }

    test('KeveraTheme seedColor override triggers fallback path', () {
      final customTheme = KeveraTheme.light(seedColor: const Color(0xFF123456));
      final tokens = customTheme.extension<KeTokens>()!;

      // Should not be default Paper & Wine wine accent
      expect(tokens.colors.accent, isNot(const Color(0xFF6D4B57)));
    });

    testWidgets('KeButton primary uses Wine accent and onAccent', (
      tester,
    ) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: KeveraTheme.light(),
          home: Scaffold(
            body: Center(
              child: KeButton(
                label: 'Action',
                role: KeButtonRole.primary,
                onPressed: () {},
              ),
            ),
          ),
        ),
      );

      final container = tester.widget<AnimatedContainer>(
        find.descendant(
          of: find.byType(KeButton),
          matching: find.byType(AnimatedContainer),
        ),
      );
      final decoration = container.decoration as BoxDecoration;
      expect(decoration.color, const Color(0xFF6D4B57));

      final text = tester.widget<Text>(find.text('Action'));
      expect(text.style?.color, const Color(0xFFFFFFFF));
    });
  });
}
