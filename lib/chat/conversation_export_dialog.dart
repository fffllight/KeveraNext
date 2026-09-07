import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/core_error_localizations.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';

Future<ExportFormatView?> showExportFormatDialog(BuildContext context) {
  return showDialog<ExportFormatView>(
    context: context,
    builder: (context) => SimpleDialog(
      title: Text(context.l10n.exportConversation),
      children: [
        SimpleDialogOption(
          onPressed: () => Navigator.of(context).pop(ExportFormatView.markdown),
          child: Padding(
            padding: EdgeInsets.symmetric(vertical: 8),
            child: Row(
              children: [
                const Icon(Icons.description_outlined),
                const SizedBox(width: 12),
                Text(context.l10n.exportMarkdown),
              ],
            ),
          ),
        ),
        SimpleDialogOption(
          onPressed: () => Navigator.of(context).pop(ExportFormatView.json),
          child: Padding(
            padding: EdgeInsets.symmetric(vertical: 8),
            child: Row(
              children: [
                const Icon(Icons.data_object_outlined),
                const SizedBox(width: 12),
                Text(context.l10n.exportJson),
              ],
            ),
          ),
        ),
      ],
    ),
  );
}

Future<void> handleConversationExport({
  required BuildContext context,
  required KeveraCore core,
  required String conversationId,
  required void Function(String message) onMessage,
}) async {
  final format = await showExportFormatDialog(context);
  if (format == null || !context.mounted) return;

  PreparedExportView? prepared;
  try {
    prepared = await core.prepareConversationExport(
      conversationId: conversationId,
      format: format,
    );

    final saved = await DocumentPlatformBridge.instance.saveDocument(
      sourcePath: prepared.localPath,
      suggestedName: prepared.suggestedFilename,
      mimeType: prepared.mimeType,
    );

    if (saved && context.mounted) {
      onMessage(context.l10n.conversationExported);
    }
  } on CoreError catch (e) {
    if (!context.mounted) return;
    if (e.kind == CoreErrorKind.conversationBusy) {
      onMessage(context.l10n.generationMustStopBeforeExport);
    } else {
      onMessage(coreErrorMessage(context.l10n, e));
    }
  } on Object {
    if (!context.mounted) return;
    onMessage(context.l10n.exportConversationFailed);
  } finally {
    if (prepared != null) {
      unawaited(core.cleanupPreparedFile(localPath: prepared.localPath));
    }
  }
}
