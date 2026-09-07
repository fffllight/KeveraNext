import '../menus/ke_selection_toolbar.dart';

import 'package:flutter/material.dart';

import '../../theme/tokens/ke_tokens.dart';

/// A fixed label and a softly filled editor. Flutter still owns editing, IME,
/// selection, focus and the controller's lifetime.
class KeTextField extends StatelessWidget {
  const KeTextField({
    super.key,
    this.controller,
    this.focusNode,
    this.label,
    this.hintText,
    this.helperText,
    this.errorText,
    this.prefixIcon,
    this.suffixIcon,
    this.enabled,
    this.obscureText = false,
    this.autocorrect = true,
    this.enableSuggestions = true,
    this.autofocus = false,
    this.expands = false,
    this.minLines,
    this.maxLines = 1,
    this.maxLength,
    this.keyboardType,
    this.textInputAction,
    this.textAlign = TextAlign.start,
    this.textAlignVertical,
    this.style,
    this.onChanged,
    this.onSubmitted,
    this.onEditingComplete,
  });

  final TextEditingController? controller;
  final FocusNode? focusNode;
  final String? label, hintText, helperText, errorText;
  final Widget? prefixIcon, suffixIcon;
  final bool? enabled;
  final bool obscureText, autocorrect, enableSuggestions, autofocus, expands;
  final int? minLines, maxLines, maxLength;
  final TextInputType? keyboardType;
  final TextInputAction? textInputAction;
  final TextAlign textAlign;
  final TextAlignVertical? textAlignVertical;
  final TextStyle? style;
  final ValueChanged<String>? onChanged, onSubmitted;
  final VoidCallback? onEditingComplete;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final field = Semantics(
      label: label,
      child: TextField(
        selectionControls: cupertinoTextSelectionHandleControls,
        contextMenuBuilder: KeSelectionToolbar.editable,
        magnifierConfiguration: KeSelectionToolbar.magnifierConfiguration,

        controller: controller,
        focusNode: focusNode,
        enabled: enabled,
        obscureText: obscureText,
        autocorrect: autocorrect,
        enableSuggestions: enableSuggestions,
        autofocus: autofocus,
        expands: expands,
        minLines: minLines,
        maxLines: maxLines,
        maxLength: maxLength,
        keyboardType: keyboardType,
        textInputAction: textInputAction,
        textAlign: textAlign,
        textAlignVertical: textAlignVertical,
        style: tokens.typography.body
            .copyWith(
              color: enabled == false
                  ? tokens.colors.textTertiary
                  : tokens.colors.textPrimary,
            )
            .merge(style),
        onChanged: onChanged,
        onSubmitted: onSubmitted,
        onEditingComplete: onEditingComplete,
        decoration: InputDecoration(
          hintText: hintText,
          helperText: helperText,
          helperMaxLines: 4,
          errorText: errorText,
          errorMaxLines: 4,
          prefixIcon: prefixIcon,
          suffixIcon: suffixIcon,
        ),
      ),
    );
    if (label == null) return field;
    return Column(
      mainAxisSize: expands ? MainAxisSize.max : MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: EdgeInsets.only(
            left: tokens.spacing.xs,
            bottom: tokens.spacing.sm,
          ),
          child: ExcludeSemantics(
            child: Text(
              label!,
              style: tokens.typography.subheadline.copyWith(
                color: errorText != null
                    ? tokens.colors.danger
                    : tokens.colors.textSecondary,
              ),
            ),
          ),
        ),
        if (expands) Expanded(child: field) else field,
      ],
    );
  }
}
