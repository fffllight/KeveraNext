import 'dart:io';

import 'package:flutter/material.dart';
import 'package:image_picker/image_picker.dart';
import 'package:kevera_next/l10n/l10n.dart';
import 'package:kevera_next/moments/moment_repository.dart';
import 'package:kevera_next/src/rust/api/characters.dart';
import 'package:kevera_next/theme/kevera_theme.dart';
import 'package:kevera_next/ui_kit/ui_kit.dart';

class MomentComposeDialog extends StatefulWidget {
  const MomentComposeDialog({
    super.key,
    required this.repository,
    this.characters = const [],
  });

  final MomentRepository repository;
  final List<CharacterView> characters;

  static Future<bool?> show(
    BuildContext context, {
    required MomentRepository repository,
    required List<CharacterView> characters,
  }) {
    return showDialog<bool>(
      context: context,
      builder: (_) =>
          MomentComposeDialog(repository: repository, characters: characters),
    );
  }

  @override
  State<MomentComposeDialog> createState() => _MomentComposeDialogState();
}

class _MomentComposeDialogState extends State<MomentComposeDialog> {
  late TextEditingController _bodyController;
  bool _submitting = false;

  // Mode: null = User post, String = Character ID for character post
  String? _selectedCharacterId;
  final Set<String> _selectedAudienceIds = {};
  final List<XFile> _images = [];

  @override
  void initState() {
    super.initState();
    _bodyController = TextEditingController();
  }

  @override
  void dispose() {
    _bodyController.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final body = _bodyController.text.trim();
    if (_selectedCharacterId == null && body.isEmpty && _images.isEmpty) {
      showKeNotice(context, context.l10n.momentContentRequired);
      return;
    }

    setState(() => _submitting = true);
    try {
      if (_selectedCharacterId == null) {
        // User Moment
        await widget.repository.core.composeUserMoment(
          body: body,
          imagePaths: _images.map((image) => image.path).toList(),
        );
      } else {
        // Character Moment Job
        await widget.repository.core.createMomentPostJob(
          characterId: _selectedCharacterId!,
          audienceIds: _selectedAudienceIds.toList(),
        );
      }
      if (mounted) {
        Navigator.of(context).pop(true);
      }
    } catch (e) {
      if (mounted) {
        showKeNotice(context, context.l10n.publishMomentFailed);
      }
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  Future<void> _pickImages() async {
    final picked = await ImagePicker().pickMultiImage();
    if (!mounted || picked.isEmpty) return;
    setState(() {
      final knownPaths = _images.map((image) => image.path).toSet();
      for (final image in picked) {
        if (_images.length >= 9) break;
        if (knownPaths.add(image.path)) _images.add(image);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;

    return KeDialog(
      title: Text(
        _selectedCharacterId == null
            ? context.l10n.publishMyMoment
            : context.l10n.triggerCharacterMoment,
      ),
      content: SingleChildScrollView(
        child: SizedBox(
          width: double.maxFinite,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (widget.characters.isNotEmpty) ...[
                KeSelect<String?>(
                  label: context.l10n.publisher,

                  value: _selectedCharacterId,
                  items: [
                    KeSelectItem<String?>(
                      value: null,
                      label: context.l10n.myselfUser,
                    ),
                    ...widget.characters.map(
                      (c) => KeSelectItem<String?>(
                        value: c.id,
                        label: context.l10n.namedCharacter(c.name),
                      ),
                    ),
                  ],
                  onChanged: (val) {
                    setState(() {
                      _selectedCharacterId = val;
                      _selectedAudienceIds.clear();
                      if (val != null) _images.clear();
                      if (val != null) {
                        _selectedAudienceIds.addAll(
                          widget.characters
                              .where((c) => c.id != val)
                              .map((c) => c.id),
                        );
                      }
                    });
                  },
                ),
                const SizedBox(height: 12),
              ],
              if (_selectedCharacterId == null) ...[
                KeTextField(
                  controller: _bodyController,
                  maxLines: 5,
                  autofocus: true,
                  hintText: context.l10n.momentThoughtHint,
                ),
                if (_images.isNotEmpty) ...[
                  const SizedBox(height: 12),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      for (var index = 0; index < _images.length; index++)
                        Stack(
                          clipBehavior: Clip.none,
                          children: [
                            ClipRRect(
                              borderRadius: BorderRadius.circular(8),
                              child: Image.file(
                                File(_images[index].path),
                                width: 72,
                                height: 72,
                                fit: BoxFit.cover,
                              ),
                            ),
                            Positioned(
                              right: -8,
                              top: -8,
                              child: KeIconButton(
                                tooltip: context.l10n.removeImage,
                                onPressed: () =>
                                    setState(() => _images.removeAt(index)),
                                size: 16,
                                icon: Icons.close,
                                backgroundColor:
                                    context.keTokens.colors.surfaceElevated,
                              ),
                            ),
                          ],
                        ),
                    ],
                  ),
                ],
                const SizedBox(height: 8),
                Align(
                  alignment: Alignment.centerLeft,
                  child: KeButton(
                    onPressed: _images.length >= 9 ? null : _pickImages,
                    role: KeButtonRole.plain,
                    icon: Icons.add_photo_alternate_outlined,
                    label: context.l10n.selectImagesCount(_images.length),
                  ),
                ),
              ] else ...[
                Text(
                  context.l10n.selectAudienceOptional,
                  style: tokens.typography.caption.copyWith(
                    color: tokens.colors.textSecondary,
                  ),
                ),
                const SizedBox(height: 8),
                Wrap(
                  spacing: 8,
                  runSpacing: 4,
                  children: widget.characters
                      .where((c) => c.id != _selectedCharacterId)
                      .map((c) {
                        final selected = _selectedAudienceIds.contains(c.id);
                        return KeChip(
                          label: Text(c.name),
                          selected: selected,
                          onSelected: (val) {
                            setState(() {
                              if (val) {
                                _selectedAudienceIds.add(c.id);
                              } else {
                                _selectedAudienceIds.remove(c.id);
                              }
                            });
                          },
                        );
                      })
                      .toList(),
                ),
                const SizedBox(height: 12),
                Text(
                  context.l10n.characterMomentHint,
                  style: tokens.typography.caption.copyWith(
                    color: tokens.colors.textTertiary,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
      actions: [
        KeButton(
          onPressed: _submitting
              ? null
              : () => Navigator.of(context).pop(false),
          role: KeButtonRole.plain,
          label: context.l10n.cancel,
        ),
        KeButton(
          label: _submitting ? context.l10n.sending : context.l10n.publish,
          role: KeButtonRole.primary,
          onPressed: _submitting ? null : _submit,
        ),
      ],
    );
  }
}
