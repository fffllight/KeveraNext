import 'package:flutter/material.dart';

/// Bundled type families: Latin renders in the Anthropic families,
/// CJK falls back to Noto Sans CJK SC (the Anthropic fonts carry no
/// CJK glyphs, so every CJK code point resolves to the fallback).
const String kKeFontSans = 'AnthropicSans';
const String kKeFontSerif = 'AnthropicSerif';
const String kKeFontMono = 'AnthropicMono';
const String kKeFontCjk = 'NotoSansCJKsc';

const List<String> kKeFontFallback = <String>[kKeFontCjk];

/// Clean typographic scale for Kevera Next with CJK & Western balance.
@immutable
class KeTypographyTokens {
  const KeTypographyTokens({
    this.largeTitle = const TextStyle(
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      fontSize: 34,
      height: 41 / 34,
      fontWeight: FontWeight.w700,
      letterSpacing: -0.5,
    ),
    this.title = const TextStyle(
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      fontSize: 20,
      height: 25 / 20,
      fontWeight: FontWeight.w600,
      letterSpacing: -0.3,
    ),
    this.headline = const TextStyle(
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      fontSize: 17,
      height: 22 / 17,
      fontWeight: FontWeight.w600,
      letterSpacing: -0.2,
    ),
    this.body = const TextStyle(
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      fontSize: 15,
      height: 22 / 15,
      fontWeight: FontWeight.w400,
      letterSpacing: -0.1,
    ),
    this.bodyMedium = const TextStyle(
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      fontSize: 15,
      height: 22 / 15,
      fontWeight: FontWeight.w500,
      letterSpacing: -0.1,
    ),
    this.subheadline = const TextStyle(
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      fontSize: 13,
      height: 18 / 13,
      fontWeight: FontWeight.w400,
    ),
    this.caption = const TextStyle(
      fontFamily: kKeFontSans,
      fontFamilyFallback: kKeFontFallback,
      fontSize: 12,
      height: 16 / 12,
      fontWeight: FontWeight.w400,
    ),
    this.code = const TextStyle(
      fontFamily: kKeFontMono,
      fontFamilyFallback: kKeFontFallback,
      fontSize: 13,
      height: 18 / 13,
      fontWeight: FontWeight.w400,
    ),
  });

  final TextStyle largeTitle;
  final TextStyle title;
  final TextStyle headline;
  final TextStyle body;
  final TextStyle bodyMedium;
  final TextStyle subheadline;
  final TextStyle caption;
  final TextStyle code;

  KeTypographyTokens copyWith({
    TextStyle? largeTitle,
    TextStyle? title,
    TextStyle? headline,
    TextStyle? body,
    TextStyle? bodyMedium,
    TextStyle? subheadline,
    TextStyle? caption,
    TextStyle? code,
  }) {
    return KeTypographyTokens(
      largeTitle: largeTitle ?? this.largeTitle,
      title: title ?? this.title,
      headline: headline ?? this.headline,
      body: body ?? this.body,
      bodyMedium: bodyMedium ?? this.bodyMedium,
      subheadline: subheadline ?? this.subheadline,
      caption: caption ?? this.caption,
      code: code ?? this.code,
    );
  }

  KeTypographyTokens lerp(KeTypographyTokens other, double t) {
    return KeTypographyTokens(
      largeTitle: TextStyle.lerp(largeTitle, other.largeTitle, t)!,
      title: TextStyle.lerp(title, other.title, t)!,
      headline: TextStyle.lerp(headline, other.headline, t)!,
      body: TextStyle.lerp(body, other.body, t)!,
      bodyMedium: TextStyle.lerp(bodyMedium, other.bodyMedium, t)!,
      subheadline: TextStyle.lerp(subheadline, other.subheadline, t)!,
      caption: TextStyle.lerp(caption, other.caption, t)!,
      code: TextStyle.lerp(code, other.code, t)!,
    );
  }
}
