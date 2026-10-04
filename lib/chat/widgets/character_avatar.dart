import 'dart:io';

import 'package:flutter/material.dart';
import 'package:kevera_next/logging/application_log_capture.dart';
import 'package:kevera_next/src/rust/api/core.dart';
import 'package:kevera_next/theme/kevera_theme.dart';

/// Avatar widget that loads a character's card image asset via KeveraCore,
/// falling back to a monogram or icon if missing/unresolvable.
class CharacterAvatar extends StatefulWidget {
  const CharacterAvatar({
    super.key,
    this.core,
    this.assetId,
    required this.name,
    this.size = 36.0,
    this.isAssistant = false,
  });

  final KeveraCore? core;
  final String? assetId;
  final String name;
  final double size;
  final bool isAssistant;

  static final Map<String, String> _pathCache = {};

  @override
  State<CharacterAvatar> createState() => _CharacterAvatarState();
}

class _CharacterAvatarState extends State<CharacterAvatar> {
  String? _resolvedPath;
  int _resolutionEpoch = 0;

  @override
  void initState() {
    super.initState();
    _resolvePath();
  }

  @override
  void didUpdateWidget(covariant CharacterAvatar oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.assetId != widget.assetId) {
      _resolvePath();
    }
  }

  void _resolvePath() {
    final epoch = ++_resolutionEpoch;
    final assetId = widget.assetId;
    _resolvedPath = null;
    if (assetId == null || assetId.isEmpty) {
      return;
    }

    if (CharacterAvatar._pathCache.containsKey(assetId)) {
      _resolvedPath = CharacterAvatar._pathCache[assetId];
      return;
    }

    final core = widget.core;
    if (core == null) {
      return;
    }

    core
        .getAsset(id: assetId)
        .then((asset) {
          if (asset != null &&
              asset.displayPath.isNotEmpty &&
              mounted &&
              epoch == _resolutionEpoch &&
              widget.assetId == assetId) {
            final file = File(asset.displayPath);
            if (file.existsSync()) {
              CharacterAvatar._pathCache[assetId] = asset.displayPath;
              setState(() {
                _resolvedPath = asset.displayPath;
              });
            }
          }
        })
        .catchError((Object error, StackTrace stack) {
          ApplicationLogCapture.captureHandled(
            'Character avatar',
            error,
            stack,
          );
        });
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final size = widget.size;

    if (_resolvedPath != null && _resolvedPath!.isNotEmpty) {
      return ClipRRect(
        borderRadius: BorderRadius.circular(size / 2),
        child: Image.file(
          File(_resolvedPath!),
          width: size,
          height: size,
          // Card art is decoded for the avatar, not at its full resolution.
          // The 2x width keeps the cover crop sharp for landscape art.
          cacheWidth: (size * 2 * MediaQuery.devicePixelRatioOf(context))
              .round(),
          fit: BoxFit.cover,
          errorBuilder: (_, _, _) => _buildFallback(tokens, size),
        ),
      );
    }

    return _buildFallback(tokens, size);
  }

  Widget _buildFallback(KeTokens tokens, double size) {
    final letter = widget.name.trim().isNotEmpty
        ? widget.name.trim().characters.first.toUpperCase()
        : '';

    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: tokens.colors.accent.withValues(alpha: 0.15),
        shape: BoxShape.circle,
        border: Border.all(
          color: tokens.colors.separator.withValues(alpha: 0.2),
          width: 0.5,
        ),
      ),
      alignment: Alignment.center,
      child: letter.isNotEmpty
          ? Text(
              letter,
              style: TextStyle(
                fontSize: size * 0.44,
                fontWeight: FontWeight.bold,
                color: tokens.colors.accent,
              ),
            )
          : Icon(
              widget.isAssistant
                  ? Icons.smart_toy_outlined
                  : Icons.face_outlined,
              size: size * 0.55,
              color: tokens.colors.accent,
            ),
    );
  }
}
