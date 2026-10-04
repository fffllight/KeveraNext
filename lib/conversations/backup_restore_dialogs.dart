import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/settings/provider_credentials.dart';
import 'package:kevera_next/src/rust/api/backup.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

DialogRoute<void> _showBackupProgress(BuildContext context, String label) {
  final route = DialogRoute<void>(
    context: context,
    barrierDismissible: false,
    builder: (context) => PopScope(
      canPop: false,
      child: KeDialog(
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(label),
            const SizedBox(height: 20),
            Semantics(label: label, child: const KeActivityIndicator()),
          ],
        ),
      ),
    ),
  );
  unawaited(Navigator.of(context, rootNavigator: true).push(route));
  return route;
}

Future<void> handleBackupDialog({
  required BuildContext context,
  required KeveraCore core,
  required void Function(String message) onMessage,
}) async {
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (context) => KeDialog(
      title: Text(context.l10n.backupKevera),
      content: Text(context.l10n.backupDescription),
      actions: [
        KeButton(
          onPressed: () => Navigator.of(context).pop(false),
          role: KeButtonRole.plain,
          label: context.l10n.cancel,
        ),
        KeButton(
          onPressed: () => Navigator.of(context).pop(true),
          role: KeButtonRole.primary,
          label: context.l10n.backup,
        ),
      ],
    ),
  );

  if (confirmed != true || !context.mounted) return;

  final progress = _showBackupProgress(context, context.l10n.backupInProgress);
  PreparedBackupView? prepared;
  try {
    final apiKeys = await ProviderCredentialStore().exportBackupApiKeys();
    prepared = await core.prepareFullBackup(apiKeysJson: apiKeys);
    final saved = await DocumentPlatformBridge.instance.saveDocument(
      sourcePath: prepared.localPath,
      suggestedName: prepared.suggestedFilename,
      mimeType: prepared.mimeType,
    );
    if (saved && context.mounted) {
      onMessage(context.l10n.backupSaved);
    }
  } on CoreError catch (e) {
    if (!context.mounted) return;
    if (e.kind == CoreErrorKind.conversationBusy) {
      onMessage(context.l10n.generationMustStopBeforeBackup);
    } else {
      onMessage(coreErrorMessage(context.l10n, e));
    }
  } on Object {
    if (!context.mounted) return;
    onMessage(context.l10n.backupFailed);
  } finally {
    if (progress.isActive) progress.navigator?.removeRoute(progress);
    if (prepared != null) {
      unawaited(core.cleanupPreparedFile(localPath: prepared.localPath));
    }
  }
}

Future<void> handleRestoreDialog({
  required BuildContext context,
  required KeveraCore core,
  required Future<void> Function() onRestored,
  required void Function(String message) onMessage,
  DocumentPlatformBridge? documentBridge,
}) async {
  final bridge = documentBridge ?? DocumentPlatformBridge.instance;
  final l10n = context.l10n;
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (context) => KeDialog(
      title: Text(context.l10n.restoreBackup),
      content: Text(context.l10n.restoreDescription),
      actions: [
        KeButton(
          onPressed: () => Navigator.of(context).pop(false),
          role: KeButtonRole.plain,
          label: context.l10n.cancel,
        ),
        KeButton(
          onPressed: () => Navigator.of(context).pop(true),
          role: KeButtonRole.destructive,
          label: context.l10n.restore,
        ),
      ],
    ),
  );

  if (confirmed != true || !context.mounted) return;

  String? backupPath;
  var committed = false;
  DialogRoute<void>? progress;
  try {
    backupPath = await bridge.openDocument(
      mimeTypes: const ['application/octet-stream', 'application/zip', '*/*'],
    );
    if (backupPath == null || !context.mounted) return;

    progress = _showBackupProgress(context, l10n.restoreInProgress);
    final restored = await core.applyRestore(backupPath: backupPath);
    var needsRestart = restored.needsRestart;
    committed = true;
    var apiKeysFailed = false;
    if (restored.apiKeysJson != null) {
      try {
        await ProviderCredentialStore().restoreBackupApiKeys(
          restored.apiKeysJson!,
        );
      } on Object {
        apiKeysFailed = true;
      }
    }
    if (!needsRestart) {
      try {
        await ApplicationLogCapture.instance.refreshNativeSettings();
      } on Object catch (error, stack) {
        ApplicationLogCapture.captureHandled(
          'Restore native settings',
          error,
          stack,
        );
        needsRestart = true;
      }
    }
    await onRestored();
    onMessage(
      apiKeysFailed
          ? [
              l10n.restoreApiKeysFailed,
              if (needsRestart) l10n.restoreCommittedReinitialize,
            ].join('\n')
          : needsRestart
          ? l10n.restoreCommittedReinitialize
          : l10n.backupRestored,
    );
  } on CoreError catch (e) {
    if (!context.mounted) return;
    if (committed) {
      onMessage(l10n.restoreCommittedReinitialize);
    } else if (e.kind == CoreErrorKind.conversationBusy) {
      onMessage(l10n.generationMustStopBeforeRestore);
    } else {
      onMessage(coreErrorMessage(l10n, e));
    }
  } on Object {
    if (!context.mounted) return;
    onMessage(
      committed ? l10n.restoreCommittedReinitialize : l10n.restoreFailed,
    );
  } finally {
    if (progress?.isActive == true) progress!.navigator?.removeRoute(progress);
    if (backupPath != null) {
      // The SAF import copy lives in the Android cache directory, not under
      // the Kevera data directory, so it must be removed through the document
      // bridge instead of the Rust cleanup helper.
      unawaited(bridge.deleteImportedDocument(backupPath));
    }
  }
}
