import 'dart:async';

import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';

import 'package:kevera_next/chat/chat_generation_monitor.dart';

import 'package:flutter/material.dart';
import 'package:kevera_next/moments/moment_job_monitor.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/display_settings_scope.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/shell/kevera_shell_page.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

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
  late final MomentJobMonitor _momentJobMonitor;
  late final ChatGenerationMonitor _chatGenerationMonitor;

  @override
  void initState() {
    super.initState();
    _chatGenerationMonitor = ChatGenerationMonitor(
      core: widget.core,
      credentials: widget.credentialStore,
    );
    unawaited(_chatGenerationMonitor.start());
    _momentJobMonitor = MomentJobMonitor(core: widget.core);
    unawaited(_momentJobMonitor.start());
  }

  @override
  void dispose() {
    _chatGenerationMonitor.dispose();
    _momentJobMonitor.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.displaySettings,
      builder: (context, _) {
        return MaterialApp(
          title: 'Kevera Next',
          debugShowCheckedModeBanner: false,
          theme: KeveraTheme.light(),
          darkTheme: KeveraTheme.dark(),
          themeMode: widget.displaySettings.themeMode,
          builder: (context, child) => DisplaySettingsScope(
            notifier: widget.displaySettings,
            child: ChatGenerationScope(
              monitor: _chatGenerationMonitor,
              child: child ?? const SizedBox.shrink(),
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
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text(
              'Could not export diagnostics. Check available storage.',
            ),
          ),
        );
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
      home: Scaffold(
        body: SafeArea(
          child: Center(
            child: Padding(
              padding: const EdgeInsets.all(24),
              child: Builder(
                builder: (context) => Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Text(
                      'Kevera could not open local storage. Restart the app to try again.',
                      textAlign: TextAlign.center,
                    ),
                    const SizedBox(height: 16),
                    TextButton.icon(
                      onPressed: () => _export(context),
                      icon: const Icon(Icons.ios_share),
                      label: const Text('Export diagnostics'),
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
