import 'package:flutter/foundation.dart';

/// Phase 17: swipe navigation metadata for one reply slot, keyed by the
/// currently visible message id.
@immutable
class SwipeVariantInfo {
  const SwipeVariantInfo({
    required this.index,
    required this.variantIds,
    this.selectableIds,
  });

  /// Zero-based index of the visible variant (oldest first).
  final int index;

  /// All variant ids of the group, oldest first.
  final List<String> variantIds;

  /// Failed variants remain visible but cannot be navigation targets.
  final Set<String>? selectableIds;

  int get count => variantIds.length;

  String? get previous {
    for (var i = index - 1; i >= 0; i--) {
      if (selectableIds?.contains(variantIds[i]) ?? true) return variantIds[i];
    }
    return null;
  }

  String? get next {
    for (var i = index + 1; i < variantIds.length; i++) {
      if (selectableIds?.contains(variantIds[i]) ?? true) return variantIds[i];
    }
    return null;
  }
}
