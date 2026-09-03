import 'dart:async';

import 'package:flutter/material.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/error.dart';

Future<ExportFormatView?> showExportFormatDialog(BuildContext context) {
  return showDialog<ExportFormatView>(
    context: context,
    builder: (context) => SimpleDialog(
      title: const Text('Export conversation'),
      children: [
        SimpleDialogOption(
          onPressed: () => Navigator.of(context).pop(ExportFormatView.markdown),
          child: const Padding(
            padding: EdgeInsets.symmetric(vertical: 8),
            child: Row(
              children: [
                Icon(Icons.description_outlined),
                SizedBox(width: 12),
                Text('Markdown (.md)'),
              ],
            ),
          ),
        ),
        SimpleDialogOption(
          onPressed: () => Navigator.of(context).pop(ExportFormatView.json),
          child: const Padding(
            padding: EdgeInsets.symmetric(vertical: 8),
            child: Row(
              children: [
                Icon(Icons.data_object_outlined),
                SizedBox(width: 12),
                Text('JSON (.json)'),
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
      onMessage('Conversation exported');
    }
  } on CoreError catch (e) {
    if (!context.mounted) return;
    if (e.kind == CoreErrorKind.conversationBusy) {
      onMessage('A generation is running. Stop it before exporting.');
    } else {
      onMessage('Could not export conversation: ${e.userMessage}');
    }
  } on Object catch (e) {
    if (!context.mounted) return;
    onMessage('Could not export conversation: $e');
  } finally {
    if (prepared != null) {
      unawaited(core.cleanupPreparedFile(localPath: prepared.localPath));
    }
  }
}
