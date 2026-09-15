import 'package:flutter/material.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:kevera_next/src/rust/api/core.dart';

extension DisplaySettingsCopyWith on DisplaySettings {
  DisplaySettings copyWith({
    String? refreshRateMode,
    String? themeMode,
    String? locale,
    bool? markdownUser,
    bool? markdownReasoning,
    bool? markdownAssistant,
    bool? autoCollapseCodeBlock,
    PlatformInt64? autoCollapseCodeBlockLines,
    bool? codeBlockWrap,
  }) {
    return DisplaySettings(
      refreshRateMode: refreshRateMode ?? this.refreshRateMode,
      themeMode: themeMode ?? this.themeMode,
      locale: locale ?? this.locale,
      markdownUser: markdownUser ?? this.markdownUser,
      markdownReasoning: markdownReasoning ?? this.markdownReasoning,
      markdownAssistant: markdownAssistant ?? this.markdownAssistant,
      autoCollapseCodeBlock:
          autoCollapseCodeBlock ?? this.autoCollapseCodeBlock,
      autoCollapseCodeBlockLines:
          autoCollapseCodeBlockLines ?? this.autoCollapseCodeBlockLines,
      codeBlockWrap: codeBlockWrap ?? this.codeBlockWrap,
    );
  }
}

/// Display/appearance settings loaded from Rust canonical storage.
/// Optimistic update: state changes immediately, write-through to Rust,
/// rollback + re-notify on failure.
class DisplaySettingsController extends ChangeNotifier {
  DisplaySettingsController(this._core);

  final KeveraCore _core;

  DisplaySettings _settings = _initial();
  bool _loaded = false;

  /// Tail of the serialized write queue (see [_update]).
  Future<void> _pending = Future<void>.value();

  static DisplaySettings _initial() => const DisplaySettings(
    refreshRateMode: 'adaptive',
    themeMode: 'system',
    locale: 'system',
    markdownUser: true,
    markdownReasoning: false,
    markdownAssistant: true,
    autoCollapseCodeBlock: false,
    autoCollapseCodeBlockLines: 2,
    codeBlockWrap: false,
  );

  DisplaySettings get settings => _settings;
  bool get loaded => _loaded;

  ThemeMode get themeMode {
    switch (_settings.themeMode) {
      case 'light':
        return ThemeMode.light;
      case 'dark':
        return ThemeMode.dark;
      default:
        return ThemeMode.system;
    }
  }

  Locale? get locale => switch (_settings.locale) {
    'zh_Hans' => const Locale.fromSubtags(
      languageCode: 'zh',
      scriptCode: 'Hans',
    ),
    'en' => const Locale('en'),
    _ => null,
  };

  Future<void> load() async {
    try {
      _settings = await _core.getDisplaySettings();
    } on Object {
      _settings = _initial(); // 读失败保持默认，不阻塞启动
    } finally {
      _loaded = true;
      notifyListeners();
    }
  }

  Future<void> setThemeMode(ThemeMode mode) => _update(
    (s) => s.copyWith(
      themeMode: switch (mode) {
        ThemeMode.light => 'light',
        ThemeMode.dark => 'dark',
        _ => 'system',
      },
    ),
  );

  Future<void> setRefreshRateMode(String mode) =>
      _update((s) => s.copyWith(refreshRateMode: mode));

  Future<void> setLocale(String locale) =>
      _update((settings) => settings.copyWith(locale: locale));

  Future<void> setMarkdownUser(bool v) =>
      _update((s) => s.copyWith(markdownUser: v));

  Future<void> setMarkdownAssistant(bool v) =>
      _update((s) => s.copyWith(markdownAssistant: v));

  Future<void> setMarkdownReasoning(bool v) =>
      _update((s) => s.copyWith(markdownReasoning: v));

  Future<void> setAutoCollapseCodeBlock(bool v) =>
      _update((s) => s.copyWith(autoCollapseCodeBlock: v));

  Future<void> setAutoCollapseCodeBlockLines(int v) =>
      _update((s) => s.copyWith(autoCollapseCodeBlockLines: v));

  Future<void> setCodeBlockWrap(bool v) =>
      _update((s) => s.copyWith(codeBlockWrap: v));

  Future<void> _update(DisplaySettings Function(DisplaySettings) mutate) {
    // Serialize updates: without this, a failed write's rollback could
    // restore a snapshot taken before a concurrent update's optimistic
    // change, clobbering it in memory while it was already persisted.
    final task = _pending.then((_) => _applyUpdate(mutate));
    // Keep the chain alive even when a task fails.
    _pending = task.catchError((Object _) {});
    return task;
  }

  Future<void> _applyUpdate(
    DisplaySettings Function(DisplaySettings) mutate,
  ) async {
    final old = _settings;
    final next = mutate(old);
    if (next == old) return;
    _settings = next;
    notifyListeners(); // 乐观更新
    try {
      await _core.setDisplaySettings(settings: next);
    } on Object {
      _settings = old; // 写失败回滚
      notifyListeners();
    }
  }
}
