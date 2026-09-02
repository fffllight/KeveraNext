# Kevera Next

Kevera Next is a from-scratch Android LLM chat/RP app for HyperOS 4 and
Android 17. It intentionally does not migrate or translate the legacy Kevera
backend.

The current Phase 0-3 slice is deliberately narrow:

```text
Flutter chat UI
  -> flutter_rust_bridge
  -> Rust conversation + generation core
  -> deterministic MockProvider
  -> Rust-owned SQLite
```

Flutter owns rendering and frame scheduling. Rust owns domain state,
generation lifecycle, cancellation, and persistence. Kotlin remains the entry
point for future Android and HyperOS platform work.

## Development

Requirements currently pinned by the project:

- Flutter 3.47.1 / Dart 3.13.1 or compatible stable versions
- Android SDK 37 and NDK r28c
- Rust toolchain and Android targets declared in `rust/rust-toolchain.toml`
- `flutter_rust_bridge` 2.13.0, including matching codegen

The Rust toolchain also includes the Linux host target used by `flutter test`;
this does not make Linux an application target.

Generate bridge bindings after changing the public Rust API:

```bash
cargo install flutter_rust_bridge_codegen --version 2.13.0 --locked
flutter_rust_bridge_codegen generate
```

Run the main checks:

```bash
(cd rust && cargo fmt --all -- --check)
(cd rust && cargo test)
(cd rust && cargo clippy --all-targets --all-features -- -D warnings)
flutter analyze
flutter test
flutter build apk --debug
```

No API key or network provider is needed for Phase 0-3. The mock
provider accepts `/reason <text>` to exercise a reasoning delta and `/fail` to
exercise a recoverable provider failure.
