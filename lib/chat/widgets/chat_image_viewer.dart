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

    return Scaffold(
      backgroundColor: Colors.black,
      appBar: AppBar(
        backgroundColor: Colors.black.withValues(alpha: 0.6),
        elevation: 0,
        leading: IconButton(
          icon: const Icon(Icons.close, color: Colors.white),
          tooltip: context.l10n.closeViewer,
          onPressed: () => Navigator.of(context).pop(),
        ),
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
