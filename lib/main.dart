import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:kevera_next/app/kevera_app.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/logging/logging_rust_handler.dart';
import 'package:kevera_next/settings/display_settings_controller.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/frb_generated.dart';
import 'package:path_provider/path_provider.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  ApplicationLogCapture.install();
  try {
    await RustLib.init(handler: LoggingRustHandler());
    final dataDirectory = await getApplicationSupportDirectory();
    final core = await KeveraCore.open(
      dataDirectory: dataDirectory.path,
      enableDebugTools: kDebugMode,
    );
    await ApplicationLogCapture.attach(core);
    final displaySettings = DisplaySettingsController(core);
    await displaySettings.load();
    final credentialStore = ProviderProfileCredentialStore();
    try {
      await credentialStore.migrateLegacyCredentialsIfPresent(core);
      final profiles = await core.listProviderProfiles();
      final active = profiles.where((p) => p.isActive).firstOrNull;
      if (active != null) {
        final key = await credentialStore.readApiKey(
          active.providerId ?? active.id,
          target: ProviderProfileCredentialStore.profileCredentialTarget(
            active.kind,
            active.baseUrl,
          ),
        );
        if (key != null && key.isNotEmpty) {
          try {
            await credentialStore.activate(core, active);
          } on Object catch (error, stack) {
            await ApplicationLogCapture.capture('Startup', error, stack);
            await core.clearActiveProvider();
          }
        } else {
          await core.clearActiveProvider();
        }
      }
      try {
        var preset = (await core.getMomentSettings()).modelPreset;
        if (preset?.profileId != null) {
          final profile = profiles
              .where((p) => p.id == preset!.profileId)
              .firstOrNull;
          preset = profile == null
              ? null
              : ProviderPresetView(
                  profileId: profile.id,
                  kind: profile.kind == ProviderKindView.openAiCompatible
                      ? 'openai_compatible'
                      : profile.kind == ProviderKindView.claude
                      ? 'claude'
                      : 'gemini',
                  baseUrl: profile.baseUrl.trim().isEmpty
                      ? null
                      : profile.baseUrl.trim(),
                  model: profile.model,
                  apiKey: '',
                  allowInsecureHttp: profile.allowInsecureHttp,
                );
        }
        final momentsApiKey = preset == null
            ? null
            : await credentialStore.getMomentsApiKey(
                target: ProviderProfileCredentialStore.momentsCredentialTarget(
                  preset,
                ),
              );
        if (momentsApiKey != null && momentsApiKey.isNotEmpty) {
          await core.setMomentsPresetApiKey(apiKey: momentsApiKey);
        }
        await credentialStore.refreshMomentsCredentials(core);
      } on Object catch (error, stack) {
        await ApplicationLogCapture.capture('Startup', error, stack);
        // Non-fatal
      }
    } on Object catch (error, stack) {
      await ApplicationLogCapture.capture('Startup', error, stack);
      // Keep the persisted selection consistent with the default runtime.
      try {
        await core.clearActiveProvider();
      } on Object catch (error, stack) {
        await ApplicationLogCapture.capture('Startup', error, stack);
        // Storage failure must not prevent access to local conversations.
      }
    }
    runApp(
      KeveraApp(
        core: core,
        credentialStore: credentialStore,
        displaySettings: displaySettings,
      ),
    );
  } on Object catch (error, stack) {
    await ApplicationLogCapture.capture('Startup', error, stack);
    runApp(const KeveraBootstrapFailure());
  }
}
