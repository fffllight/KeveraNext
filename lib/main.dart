import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:kevera_next/app/kevera_app.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/frb_generated.dart';
import 'package:path_provider/path_provider.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  try {
    await RustLib.init();
    final dataDirectory = await getApplicationSupportDirectory();
    final core = await KeveraCore.open(
      dataDirectory: dataDirectory.path,
      enableDebugTools: kDebugMode,
    );
    final credentialStore = ProviderCredentialStore();
    try {
      final selected = await credentialStore.readSelectedKind();
      final saved = await credentialStore.read(selected);
      if (saved != null) {
        switch (selected) {
          case StoredProviderKind.openAiCompatible:
            await core.configureOpenAiCompatible(
              baseUrl: saved.baseUrl,
              apiKey: saved.apiKey,
              model: saved.model,
              allowInsecureHttp: saved.allowInsecureHttp,
            );
          case StoredProviderKind.gemini:
            await core.configureGemini(
              apiKey: saved.apiKey,
              model: saved.model,
            );
          case StoredProviderKind.mock:
            break;
        }
        if (saved.contextWindowTokens != null &&
            saved.responseReserveTokens != null) {
          await core.configurePromptBudget(
            contextWindowTokens: BigInt.from(saved.contextWindowTokens!),
            responseReserveTokens: BigInt.from(saved.responseReserveTokens!),
          );
        }
      }
      try {
        final momentsApiKey = await credentialStore.getMomentsApiKey();
        if (momentsApiKey != null && momentsApiKey.isNotEmpty) {
          await core.setMomentsPresetApiKey(apiKey: momentsApiKey);
        }
      } on Object {
        // Non-fatal
      }
    } on Object {
      // Secure-storage failure must not prevent access to local conversations.
    }
    runApp(KeveraApp(core: core, credentialStore: credentialStore));
  } on Object {
    runApp(const KeveraBootstrapFailure());
  }
}
