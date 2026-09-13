import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/platform/document_platform_bridge.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/src/rust/api/interop.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

String interopWarningText(BuildContext context, InteropWarningView warning) {
  final l10n = context.l10n;
  final message = switch (warning.code) {
    'preset_order_unresolved' ||
    'preset_missing_definition' => l10n.interopOrderUnresolved,
    'preset_missing_enabled' => l10n.interopMissingEnabled,
    'preset_invalid_trigger' ||
    'preset_unsupported_trigger' => l10n.interopUnsupportedTrigger,
    'preset_inert_marker' => l10n.interopInertData,
    'interop_extensions_inert' => l10n.interopExtensionsPartial,
    'card_worldbook_inert' => l10n.interopCardWorldbookPreserved,
    'interop_unsupported_macro' => l10n.interopUnsupportedMacro,
    'preset_keyword_trigger_unrepresentable' => l10n.interopKeywordWarning,
    'preset_native_character_layout' => l10n.interopNativeCharacterWarning,
    'preset_marker_relative' => l10n.interopMarkerRelative,
    'preset_continue_prefill' => l10n.interopContinueWarning,
    'preset_example_roles' => l10n.interopExampleRoles,
    'preset_implicit_slot_omitted' => l10n.interopImplicitSlot,
    'interop_more_warnings' => l10n.interopMoreWarnings,
    'preset_sampling_invalid' => l10n.interopSamplingInvalid,
    _ => l10n.interopPreservedOnly,
  };
  return '$message (${warning.context})';
}

/// Returns null when cancelled, otherwise whether imported sampling is enabled.
Future<bool?> showInteropImportPreview(
  BuildContext context,
  ImportPreviewView preview, {
  bool preset = false,
}) {
  return showDialog<bool>(
    context: context,
    builder: (context) {
      var applySampling = false;
      return StatefulBuilder(
        builder: (context, setState) {
          final l10n = context.l10n;
          final tokens = context.keTokens;
          return KeDialog(
            title: Text(l10n.interopImportPreview),
            content: SizedBox(
              width: 480,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(preview.name, style: tokens.typography.headline),
                  SizedBox(height: tokens.spacing.xs),
                  Text(l10n.interopContentCount(preview.contentCount)),
                  if (preset)
                    Text(
                      l10n.interopOrderCount(
                        preview.orderedCount,
                        preview.enabledCount,
                      ),
                    ),
                  SizedBox(height: tokens.spacing.md),
                  Text(l10n.interopImportAsCopy),
                  if (preview.samplingParameters.isNotEmpty) ...[
                    SizedBox(height: tokens.spacing.lg),
                    Text(
                      l10n.interopSamplingParameters,
                      style: tokens.typography.bodyMedium,
                    ),
                    SizedBox(height: tokens.spacing.xs),
                    for (final parameter in preview.samplingParameters)
                      Text(parameter),
                    SizedBox(height: tokens.spacing.sm),
                    KeSwitchRow(
                      title: Text(l10n.interopApplySampling),
                      subtitle: Text(l10n.interopSamplingScope),
                      value: applySampling,
                      onChanged: (value) =>
                          setState(() => applySampling = value),
                    ),
                  ],
                  if (preview.warnings.isNotEmpty) ...[
                    SizedBox(height: tokens.spacing.lg),
                    Text(
                      l10n.interopCompatibilityWarnings,
                      style: tokens.typography.bodyMedium,
                    ),
                    for (final warning in preview.warnings)
                      Padding(
                        padding: EdgeInsets.only(top: tokens.spacing.sm),
                        child: Text(interopWarningText(context, warning)),
                      ),
                  ],
                ],
              ),
            ),
            actions: [
              KeButton(
                onPressed: () => Navigator.pop(context),
                role: KeButtonRole.plain,
                label: l10n.cancel,
              ),
              KeButton(
                onPressed: preview.canImport
                    ? () => Navigator.pop(context, applySampling)
                    : null,
                role: KeButtonRole.primary,
                label: l10n.interopConfirmImport,
              ),
            ],
          );
        },
      );
    },
  );
}

Future<void> showInteropWarnings(
  BuildContext context,
  List<InteropWarningView> warnings,
) async {
  await showDialog<void>(
    context: context,
    builder: (context) => KeDialog(
      title: Text(context.l10n.interopCompatibilityWarnings),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (warnings.isEmpty) Text(context.l10n.interopNoWarnings),
          for (final warning in warnings)
            Padding(
              padding: EdgeInsets.only(bottom: context.keTokens.spacing.sm),
              child: Text(interopWarningText(context, warning)),
            ),
        ],
      ),
      actions: [
        KeButton(
          onPressed: () => Navigator.pop(context),
          role: KeButtonRole.primary,
          label: context.l10n.close,
        ),
      ],
    ),
  );
}

Future<bool> importPromptPresetDocument(
  BuildContext context,
  KeveraCore core,
  DocumentPlatformBridge bridge,
) async {
  const maxBytes = 10 * 1024 * 1024;
  final path = await bridge.openDocument(
    maxBytes: maxBytes,
    mimeTypes: ['application/json'],
  );
  if (path == null) return false;
  try {
    final input = await File(path).open();
    final List<int> bytes;
    try {
      if (await input.length() > maxBytes) {
        throw const FormatException('Preset exceeds size limit');
      }
      bytes = await input.read(maxBytes + 1);
      if (bytes.length > maxBytes) {
        throw const FormatException('Preset exceeds size limit');
      }
    } finally {
      await input.close();
    }
    final fileName = DocumentPlatformBridge.importedDocumentName(path);
    final preview = await core.previewPromptPresetImport(
      bytes: bytes,
      fileName: fileName,
    );
    if (!context.mounted) return false;
    final applySampling = await showInteropImportPreview(
      context,
      preview,
      preset: true,
    );
    if (applySampling == null) return false;
    await core.importPromptPreset(
      bytes: bytes,
      fileName: fileName,
      applySampling: applySampling,
    );
    return true;
  } finally {
    await bridge.deleteImportedDocument(path);
  }
}

Future<void> exportPromptPresetDocument(
  BuildContext context,
  KeveraCore core,
  DocumentPlatformBridge bridge,
  String id,
  String name,
) async {
  final warnings = await core.previewPromptPresetExport(id: id);
  if (!context.mounted) return;
  if (warnings.isNotEmpty) {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => KeDialog(
        title: Text(context.l10n.interopExportPreset),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            for (final warning in warnings)
              Padding(
                padding: EdgeInsets.only(bottom: context.keTokens.spacing.sm),
                child: Text(interopWarningText(context, warning)),
              ),
          ],
        ),
        actions: [
          KeButton(
            onPressed: () => Navigator.pop(context, false),
            role: KeButtonRole.plain,
            label: context.l10n.cancel,
          ),
          KeButton(
            onPressed: () => Navigator.pop(context, true),
            role: KeButtonRole.primary,
            label: context.l10n.interopExportPreset,
          ),
        ],
      ),
    );
    if (confirmed != true) return;
  }
  final directory = await Directory.systemTemp.createTemp('kevera_preset_');
  try {
    final path = '${directory.path}/preset.json';
    await core.exportPromptPreset(id: id, destPath: path);
    await bridge.saveDocument(
      sourcePath: path,
      suggestedName: '${name.replaceAll(RegExp(r'[/\\]'), '_')}.json',
      mimeType: 'application/json',
    );
  } finally {
    await directory.delete(recursive: true);
  }
}
