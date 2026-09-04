import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

void main() {
  group('Paper & Wine Color System V2', () {
    test('KeColorTokens.light resolves canonical Paper & Wine tokens', () {
      final tokens = KeColorTokens.light();

      expect(tokens.page, const Color(0xFFF2F0EA));
      expect(tokens.surface, const Color(0xFFFBF8F3));
      expect(tokens.surfaceElevated, const Color(0xFFEAE6E0));
      expect(tokens.surfaceTransient, const Color(0xEBFBF8F3));
      expect(tokens.textPrimary, const Color(0xFF1B1917));
      expect(tokens.textSecondary, const Color(0xFF5F5A54));
      expect(tokens.textTertiary, const Color(0xFF8A847C));
      expect(tokens.accent, const Color(0xFF6D4B57));
      expect(tokens.onAccent, const Color(0xFFFFFFFF));
      expect(tokens.danger, const Color(0xFFA24D4D));
      expect(tokens.onDanger, const Color(0xFFFFFFFF));
      expect(tokens.success, const Color(0xFF5A7A63));
      expect(tokens.secondaryAccent, const Color(0xFF5A7A63));
      expect(tokens.tertiaryAccent, const Color(0xFF5F6E86));
      expect(tokens.userBubble, const Color(0xFFE9E3DE));
      expect(tokens.assistantBubble, const Color(0xFFF7F3EE));
      expect(tokens.isDark, isFalse);
    });

    test('KeColorTokens.dark resolves canonical Paper & Wine tokens', () {
      final tokens = KeColorTokens.dark();

      expect(tokens.page, const Color(0xFF1B1917));
      expect(tokens.surface, const Color(0xFF211E1B));
      expect(tokens.surfaceElevated, const Color(0xFF302C27));
      expect(tokens.surfaceTransient, const Color(0xEB211E1B));
      expect(tokens.textPrimary, const Color(0xFFECE6DE));
      expect(tokens.textSecondary, const Color(0xFFC8C0B7));
      expect(tokens.textTertiary, const Color(0xFFA9A299));
      expect(tokens.accent, const Color(0xFFE0B6C4));
      expect(tokens.onAccent, const Color(0xFF41202C));
      expect(tokens.danger, const Color(0xFFF0B0B0));
      expect(tokens.onDanger, const Color(0xFF561D1D));
      expect(tokens.success, const Color(0xFFA9CBAF));
      expect(tokens.secondaryAccent, const Color(0xFFA9CBAF));
      expect(tokens.tertiaryAccent, const Color(0xFFB7C6E0));
      expect(tokens.userBubble, const Color(0xFF31282B));
      expect(tokens.assistantBubble, const Color(0xFF211E1B));
      expect(tokens.isDark, isTrue);
    });

    test('KeveraTheme.light resolves Paper & Wine tokens and ColorScheme', () {
      final theme = KeveraTheme.light();
      final tokens = theme.extension<KeTokens>()!;

      expect(tokens.colors.accent, const Color(0xFF6D4B57));
      expect(tokens.colors.page, const Color(0xFFF2F0EA));
      expect(tokens.colors.userBubble, const Color(0xFFE9E3DE));
      expect(tokens.colors.assistantBubble, const Color(0xFFF7F3EE));

      expect(theme.colorScheme.primary, const Color(0xFF6D4B57));
      expect(theme.colorScheme.primaryContainer, const Color(0xFFEDE6E9));
      expect(theme.colorScheme.secondary, const Color(0xFF5A7A63));
      expect(theme.colorScheme.secondaryContainer, const Color(0xFFDDE8DF));
      expect(theme.colorScheme.tertiary, const Color(0xFF5F6E86));
      expect(theme.colorScheme.tertiaryContainer, const Color(0xFFDEE4EE));
      expect(theme.colorScheme.error, const Color(0xFFA24D4D));
      expect(theme.colorScheme.surface, const Color(0xFFFBF8F3));
      expect(theme.scaffoldBackgroundColor, const Color(0xFFF2F0EA));

      expect(
        theme.floatingActionButtonTheme.backgroundColor,
        const Color(0xFF6D4B57),
      );
      expect(
        theme.floatingActionButtonTheme.foregroundColor,
        const Color(0xFFFFFFFF),
      );
    });

    test('KeveraTheme.dark resolves Paper & Wine tokens and ColorScheme', () {
      final theme = KeveraTheme.dark();
      final tokens = theme.extension<KeTokens>()!;

      expect(tokens.colors.accent, const Color(0xFFE0B6C4));
      expect(tokens.colors.page, const Color(0xFF1B1917));
      expect(tokens.colors.userBubble, const Color(0xFF31282B));
      expect(tokens.colors.assistantBubble, const Color(0xFF211E1B));

      expect(theme.colorScheme.primary, const Color(0xFFE0B6C4));
      expect(theme.colorScheme.primaryContainer, const Color(0xFF5A3542));
      expect(theme.colorScheme.secondary, const Color(0xFFA9CBAF));
      expect(theme.colorScheme.secondaryContainer, const Color(0xFF334C3A));
      expect(theme.colorScheme.tertiary, const Color(0xFFB7C6E0));
      expect(theme.colorScheme.tertiaryContainer, const Color(0xFF3B4A61));
      expect(theme.colorScheme.error, const Color(0xFFF0B0B0));
      expect(theme.colorScheme.onError, const Color(0xFF561D1D));
      expect(theme.colorScheme.surface, const Color(0xFF211E1B));
      expect(theme.scaffoldBackgroundColor, const Color(0xFF1B1917));

      expect(
        theme.floatingActionButtonTheme.backgroundColor,
        const Color(0xFFE0B6C4),
      );
      expect(
        theme.floatingActionButtonTheme.foregroundColor,
        const Color(0xFF41202C),
      );
    });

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
