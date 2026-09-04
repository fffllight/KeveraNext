import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../theme/tokens/ke_tokens.dart';

/// Smooth toggle switch following Kevera token design.
class KeSwitch extends StatelessWidget {
  const KeSwitch({
    super.key,
    required this.value,
    required this.onChanged,
    this.enabled = true,
    this.semanticLabel,
  });

  final bool value;
  final ValueChanged<bool>? onChanged;
  final bool enabled;
  final String? semanticLabel;

  @override
  Widget build(BuildContext context) {
    final tokens = context.keTokens;
    final colors = tokens.colors;

    final isInteractive = enabled && onChanged != null;
    final trackColor = value
        ? colors.accent
        : (colors.isDark ? const Color(0xFF3A3630) : const Color(0xFFEAE6E0));

    void toggle() {
      HapticFeedback.selectionClick();
      onChanged!(!value);
    }

    return Semantics(
      label: semanticLabel,
      enabled: isInteractive,
      toggled: value,
      onTap: isInteractive ? toggle : null,
      child: ExcludeSemantics(
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: isInteractive ? toggle : null,
          child: SizedBox(
            width: 48,
            height: tokens.sizes.tapTarget,
            child: Center(
              child: AnimatedContainer(
                duration: tokens.motion.durationFast,
                curve: Curves.easeOutCubic,
                width: 48,
                height: 28,
                padding: const EdgeInsets.all(2),
                decoration: BoxDecoration(
                  color: trackColor,
                  borderRadius: BorderRadius.circular(14),
                ),
                child: AnimatedAlign(
                  duration: tokens.motion.durationFast,
                  curve: Curves.easeOutCubic,
                  alignment: value
                      ? Alignment.centerRight
                      : Alignment.centerLeft,
                  child: Container(
                    width: 24,
                    height: 24,
                    decoration: const BoxDecoration(
                      color: Colors.white,
                      shape: BoxShape.circle,
                      boxShadow: [
                        BoxShadow(
                          color: Color(0x33000000),
                          blurRadius: 4,
                          offset: Offset(0, 2),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
