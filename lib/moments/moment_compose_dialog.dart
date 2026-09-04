import 'dart:io';

import 'package:flutter/material.dart';
import 'package:image_picker/image_picker.dart';
import 'package:kevera_next/moments/moment_repository.dart';
import 'package:kevera_next/src/rust/api/core.dart';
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
      ScaffoldMessenger.of(context)
          .showSnackBar(const SnackBar(content: Text('请输入动态内容或选择图片')));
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
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('发表失败: $e')));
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

    return AlertDialog(
      title: Text(_selectedCharacterId == null ? '发表我的动态' : '触发角色发动态'),
      content: SingleChildScrollView(
        child: SizedBox(
          width: double.maxFinite,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (widget.characters.isNotEmpty) ...[
                InputDecorator(
                  decoration: const InputDecoration(
                    labelText: '发布者',
                    border: OutlineInputBorder(),
                  ),
                  child: DropdownButtonHideUnderline(
                    child: DropdownButton<String?>(
                      value: _selectedCharacterId,
                      isDense: true,
                      items: [
                        const DropdownMenuItem<String?>(
                          value: null,
                          child: Text('我自己 (用户)'),
                        ),
                        ...widget.characters.map(
                          (c) => DropdownMenuItem<String?>(
                            value: c.id,
                            child: Text('角色: ${c.name}'),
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
                  ),
                ),
                const SizedBox(height: 12),
              ],
              if (_selectedCharacterId == null) ...[
                TextField(
                  controller: _bodyController,
                  maxLines: 5,
                  autofocus: true,
                  decoration: const InputDecoration(
                    hintText: '这一刻的想法...',
                    border: OutlineInputBorder(),
                  ),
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
                              child: IconButton.filledTonal(
                                visualDensity: VisualDensity.compact,
                                iconSize: 16,
                                tooltip: '移除图片',
                                onPressed: () =>
                                    setState(() => _images.removeAt(index)),
                                icon: const Icon(Icons.close),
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
                  child: TextButton.icon(
                    onPressed: _images.length >= 9 ? null : _pickImages,
                    icon: const Icon(Icons.add_photo_alternate_outlined),
                    label: Text('选择图片 (${_images.length}/9)'),
                  ),
                ),
              ] else ...[
                Text(
                  '选择围观/互动的角色观众 (选填):',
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
                        return FilterChip(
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
                  '提示：角色将根据自身设定与近期生活自主构思动态与配图提示词，选中的观众将适时点赞或发表评论。',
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
        TextButton(
          onPressed: _submitting
              ? null
              : () => Navigator.of(context).pop(false),
          child: const Text('取消'),
        ),
        KeButton(
          label: _submitting ? '发送中...' : '发表',
          role: KeButtonRole.primary,
          onPressed: _submitting ? null : _submit,
        ),
      ],
    );
  }
}
