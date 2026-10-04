import 'package:flutter/foundation.dart';
import 'package:kevera_next/src/rust/api/generation.dart';

/// Page-owned display projection; generation and persistence remain in Rust.
/// Mutations are published once per coalesced event batch.
class LiveMessageProjection extends ChangeNotifier {
  String text = '';
  String reasoning = '';
  String? toolName;
  ToolStateView? toolState;
  String? error;
  BigInt? inputTokens;
  BigInt? outputTokens;
  BigInt? totalTokens;

  void publish() => notifyListeners();
}
