# Project

## Current milestone

Phase 0-3 establishes the smallest persistent chat loop:

1. Android-only Flutter app targeting SDK 37.
2. Rust canonical conversation/message domain and SQLite storage.
3. Owned, cancellable generation sessions using a deterministic mock provider.
4. Thin `flutter_rust_bridge` API and a minimal chat page.
5. Frame-coalesced stream rendering and restart restoration.

## Acceptance

The milestone is accepted when:

- the Android 17 app builds;
- Flutter initializes the Rust library and opens the core;
- conversations and completed messages survive reopening the core;
- mock text/reasoning deltas render through canonical generation events;
- cancellation and provider failure reach stable terminal states;
- Rust storage/session tests, Flutter analysis/tests, and an Android debug build
  pass;
- no legacy Kevera backend code, provider protocol DTO, fixed-period streaming
  timer, or local backend server exists.

Emulator/build success is not HyperOS 4 device acceptance. HyperOS-specific
features remain outside this milestone until they are implemented and verified
on the target device.
