import 'package:kevera_next/logging/application_log_capture.dart';

import 'dart:async';

import 'package:flutter/material.dart';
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
      title: const Text('Backup Kevera'),
      content: const Text(
        'Creates a full local backup including conversations, RP library (characters, personas, presets), and attachments.\n\nAPI keys and secure credentials are not included.',
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(true),
          child: const Text('Backup'),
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
      onMessage('Backup saved');
    }
  } on CoreError catch (e) {
    if (!context.mounted) return;
    if (e.kind == CoreErrorKind.conversationBusy) {
      onMessage('A generation is running. Stop it before backing up.');
    } else {
      onMessage('Could not create backup: ${e.userMessage}');
    }
  } on Object catch (e) {
    if (!context.mounted) return;
    onMessage('Could not create backup: $e');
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
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: const Text('Restore Backup'),
      content: const Text(
        'Restoring will replace all current local conversations, RP library items, and attachments with the contents of the backup.\n\nAPI keys and secure credentials are not overwritten.\n\nThis action cannot be undone.',
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          style: FilledButton.styleFrom(
            backgroundColor: Theme.of(context).colorScheme.error,
            foregroundColor: Theme.of(context).colorScheme.onError,
          ),
          onPressed: () => Navigator.of(context).pop(true),
          child: const Text('Restore'),
        ),
      ],
    ),
  );

  if (confirmed != true || !context.mounted) return;

  String? backupPath;
  try {
    backupPath = await bridge.openDocument(
      mimeTypes: const ['application/octet-stream', 'application/zip', '*/*'],
    );
    if (backupPath == null || !context.mounted) return;

    await core.applyRestore(backupPath: backupPath);
    await ApplicationLogCapture.instance.refreshNativeSettings();
    await onRestored();
    onMessage('Backup restored. Reconfigure provider credentials if needed.');
  } on CoreError catch (e) {
    if (!context.mounted) return;
    if (e.kind == CoreErrorKind.conversationBusy) {
      onMessage('A generation is running. Stop it before restoring.');
    } else {
      onMessage('Could not restore backup: ${e.userMessage}');
    }
  } on Object catch (e) {
    if (!context.mounted) return;
    onMessage('Could not restore backup: $e');
  } finally {
    if (backupPath != null) {
      // The SAF import copy lives in the Android cache directory, not under
      // the Kevera data directory, so it must be removed through the document
      // bridge instead of the Rust cleanup helper.
      unawaited(bridge.deleteImportedDocument(backupPath));
    }
  }
}
