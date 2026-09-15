import 'package:flutter/widgets.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/src/rust/api/core.dart';

/// Exposes DisplaySettings to the widget subtree and rebuilds dependents
/// whenever the controller changes.
class DisplaySettingsScope
    extends InheritedNotifier<DisplaySettingsController> {
  const DisplaySettingsScope({
    required DisplaySettingsController notifier,
    required super.child,
    super.key,
  }) : super(notifier: notifier);

  static const _defaultSettings = DisplaySettings(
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

  /// Non-null settings snapshot; falls back to controller defaults before
  /// initial load completes or when outside of a scope.
  static DisplaySettings of(BuildContext context) {
    final scope = context
        .dependOnInheritedWidgetOfExactType<DisplaySettingsScope>();
    return scope?.notifier?.settings ?? _defaultSettings;
  }
}
