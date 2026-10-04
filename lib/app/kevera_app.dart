import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:kevera_next/chat/chat_generation_monitor.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/moments/moment_job_monitor.dart';
import 'package:kevera_next/platform/app_locale_platform_bridge.dart';
import 'package:kevera_next/platform/display_activity.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/display_settings_scope.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/shell/kevera_shell_page.dart';
import 'package:kevera_next/src/rust/api/backup.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class KeveraApp extends StatefulWidget {
  const KeveraApp({
    required this.core,
    required this.credentialStore,
    required this.displaySettings,
    super.key,
  });

  final KeveraCore core;
  final ProviderCredentialStore credentialStore;
  final DisplaySettingsController displaySettings;

  @override
  State<KeveraApp> createState() => _KeveraAppState();
}

class _KeveraAppState extends State<KeveraApp> {
  final _displayRoutes = DisplayRouteObserver();
  late final MomentJobMonitor _momentJobMonitor;
  late final ChatGenerationMonitor _chatGenerationMonitor;

  @override
  void initState() {
    super.initState();
    DisplayActivity.instance.start();
    widget.displaySettings.addListener(_syncPlatformSettings);
    _syncPlatformSettings();
    _chatGenerationMonitor = ChatGenerationMonitor(
      core: widget.core,
      credentials: widget.credentialStore,
      localizations: () => appLocalizationsFor(
        widget.displaySettings.locale ??
            WidgetsBinding.instance.platformDispatcher.locale,
      ),
    );
    unawaited(_chatGenerationMonitor.start());
    _momentJobMonitor = MomentJobMonitor(
      core: widget.core,
      localizations: () => appLocalizationsFor(
        widget.displaySettings.locale ??
            WidgetsBinding.instance.platformDispatcher.locale,
      ),
    );
    unawaited(_momentJobMonitor.start());
  }

  @override
  void dispose() {
    widget.displaySettings.removeListener(_syncPlatformSettings);
    _chatGenerationMonitor.dispose();
    _momentJobMonitor.dispose();
    _displayRoutes.dispose();
    DisplayActivity.instance.dispose();
    super.dispose();
  }

  void _syncPlatformSettings() {
    DisplayActivity.instance.setMode(
      widget.displaySettings.settings.refreshRateMode,
    );
    DisplayActivity.instance.setThemeMode(
      widget.displaySettings.settings.themeMode,
    );
    unawaited(
      AppLocalePlatformBridge.instance.setLocale(
        widget.displaySettings.settings.locale,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.displaySettings,
      builder: (context, _) {
        return MaterialApp(
          navigatorObservers: [_displayRoutes],
          scrollBehavior: const MaterialScrollBehavior().copyWith(
            overscroll: false,
          ),
          onGenerateTitle: (context) => context.l10n.appTitle,
          debugShowCheckedModeBanner: false,
          locale: widget.displaySettings.locale,
          localizationsDelegates: const [
            AppLocalizations.delegate,
            GlobalMaterialLocalizations.delegate,
            GlobalCupertinoLocalizations.delegate,
            GlobalWidgetsLocalizations.delegate,
          ],
          supportedLocales: AppLocalizations.supportedLocales,
          theme: KeveraTheme.light(),
          darkTheme: KeveraTheme.dark(),
          themeMode: widget.displaySettings.themeMode,
          builder: (context, child) => DisplaySettingsScope(
            notifier: widget.displaySettings,
            child: ChatGenerationScope(
              monitor: _chatGenerationMonitor,
              child: DisplayActivityScope(
                child: child ?? const SizedBox.shrink(),
              ),
            ),
          ),
          home: KeveraShellPage(
            core: widget.core,
            credentialStore: widget.credentialStore,
            displaySettings: widget.displaySettings,
          ),
        );
      },
    );
  }
}

class KeveraBootstrapFailure extends StatelessWidget {
  const KeveraBootstrapFailure({super.key});

  Future<void> _export(BuildContext context) async {
    PreparedExportView? prepared;
    try {
      prepared = await ApplicationLogCapture.prepareStartupExport();
      await DocumentPlatformBridge.instance.saveDocument(
        sourcePath: prepared.localPath,
        suggestedName: prepared.suggestedFilename,
        mimeType: prepared.mimeType,
      );
    } on Object {
      if (context.mounted) {
        showKeNotice(context, context.l10n.exportDiagnosticsFailure);
      }
    } finally {
      if (prepared != null) {
        try {
          await ApplicationLogCapture.cleanupStartupExport(prepared.localPath);
        } on Object catch (error, stack) {
          await ApplicationLogCapture.capture(
            'Startup export cleanup',
            error,
            stack,
          );
        }
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      scrollBehavior: const MaterialScrollBehavior().copyWith(
        overscroll: false,
      ),
      theme: KeveraTheme.light(),
      darkTheme: KeveraTheme.dark(),
      onGenerateTitle: (context) => context.l10n.appTitle,
      localizationsDelegates: const [
        AppLocalizations.delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ],
      supportedLocales: AppLocalizations.supportedLocales,
      home: Scaffold(
        body: SafeArea(
          child: Center(
            child: Padding(
              padding: const EdgeInsets.all(24),
              child: Builder(
                builder: (context) => Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      context.l10n.bootstrapStorageFailure,
                      textAlign: TextAlign.center,
                    ),
                    const SizedBox(height: 16),
                    KeButton(
                      onPressed: () => _export(context),
                      role: KeButtonRole.plain,
                      icon: Icons.ios_share,
                      label: context.l10n.exportDiagnostics,
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
