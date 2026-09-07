import 'package:kevera_next/ui_kit/ui_kit.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/l10n/l10n.dart';

/// Fullscreen viewer for chat image attachments using InteractiveViewer.
class ChatImageViewer extends StatelessWidget {
  const ChatImageViewer({required this.imagePath, super.key});

  final String imagePath;

  static Future<void> show(BuildContext context, String imagePath) {
    return Navigator.of(context).push<void>(
      MaterialPageRoute(
        builder: (_) => ChatImageViewer(imagePath: imagePath),
        fullscreenDialog: true,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final file = File(imagePath);
    final exists = file.existsSync();

    return Theme(
      data: KeveraTheme.dark(),
      child: Scaffold(
        backgroundColor: Colors.black,
        appBar: KeAppBar(
          leading: KeIconButton(
            tooltip: context.l10n.closeViewer,
            onPressed: () => Navigator.of(context).pop(),
            icon: Icons.close,
            color: Colors.white,
          ),
          title: '',
        ),
        body: exists
            ? InteractiveViewer(
                minScale: 0.8,
                maxScale: 5.0,
                child: Center(
                  child: Image.file(
                    file,
                    fit: BoxFit.contain,
                    errorBuilder: (context, error, stackTrace) =>
                        _buildUnavailable(context),
                  ),
                ),
              )
            : _buildUnavailable(context),
      ),
    );
  }

  Widget _buildUnavailable(BuildContext context) {
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(Icons.broken_image_outlined, size: 48, color: Colors.white70),
          SizedBox(height: 12),
          Text(
            context.l10n.imageFileUnavailable,
            style: const TextStyle(color: Colors.white70, fontSize: 14),
          ),
        ],
      ),
    );
  }
}
