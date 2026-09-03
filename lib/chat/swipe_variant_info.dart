import 'package:flutter/foundation.dart';

/// Phase 17: swipe navigation metadata for one reply slot, keyed by the
/// currently visible message id.
@immutable
class SwipeVariantInfo {
  const SwipeVariantInfo({required this.index, required this.variantIds});

  /// Zero-based index of the visible variant (oldest first).
  final int index;

  /// All variant ids of the group, oldest first.
  final List<String> variantIds;

  int get count => variantIds.length;

  String? get previous => index > 0 ? variantIds[index - 1] : null;

  String? get next =>
      index + 1 < variantIds.length ? variantIds[index + 1] : null;
}
