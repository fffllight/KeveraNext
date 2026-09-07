import 'package:kevera_next/logging/application_log_capture.dart';

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';

Future<void> handleBackupDialog({
  required BuildContext context,
  required KeveraCore core,
  required void Function(String message) onMessage,
}) async {
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(context.l10n.backupKevera),
      content: Text(context.l10n.backupDescription),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(context.l10n.cancel),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(true),
          child: Text(context.l10n.backup),
        ),
      ],
    ),
  );

  if (confirmed != true || !context.mounted) return;

  PreparedBackupView? prepared;
  try {
    prepared = await core.prepareFullBackup();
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
    builder: (context) => AlertDialog(
      title: Text(context.l10n.restoreBackup),
      content: Text(context.l10n.restoreDescription),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(context.l10n.cancel),
        ),
        FilledButton(
          style: FilledButton.styleFrom(
            backgroundColor: Theme.of(context).colorScheme.error,
            foregroundColor: Theme.of(context).colorScheme.onError,
          ),
          onPressed: () => Navigator.of(context).pop(true),
          child: Text(context.l10n.restore),
        ),
      ],
    ),
  );

  if (confirmed != true || !context.mounted) return;

  String? backupPath;
  var committed = false;
  try {
    backupPath = await bridge.openDocument(
      mimeTypes: const ['application/octet-stream', 'application/zip', '*/*'],
    );
    if (backupPath == null || !context.mounted) return;

    var needsRestart = false;
    try {
      await core.applyRestore(backupPath: backupPath);
    } on CoreError catch (error) {
      if (error.code != 'restore_committed_reinitialize') rethrow;
      needsRestart = true;
    }
    committed = true;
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
      needsRestart ? l10n.restoreCommittedReinitialize : l10n.backupRestored,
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
    if (backupPath != null) {
      // The SAF import copy lives in the Android cache directory, not under
      // the Kevera data directory, so it must be removed through the document
      // bridge instead of the Rust cleanup helper.
      unawaited(bridge.deleteImportedDocument(backupPath));
    }
  }
}
