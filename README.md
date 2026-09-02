# Kevera Next

Kevera Next is a from-scratch Android LLM chat/RP app for HyperOS 4 and
Android 17. It intentionally does not migrate or translate the legacy Kevera
backend.

The current Phase 5 slice is deliberately narrow:

```text
Flutter chat UI
  -> flutter_rust_bridge
  -> Rust conversation + generation core
  -> MockProvider, OpenAI-compatible, or native Gemini Interactions provider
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

The mock provider remains the startup default and accepts `/reason <text>` to
exercise a reasoning delta and `/fail` to exercise a recoverable provider
failure.

The provider dialog can select an OpenAI-compatible endpoint at runtime. Its
`base_url` is the API root, for example `https://api.openai.com/v1`; Kevera
posts to `{base_url}/chat/completions`. The minimal Phase 4 configuration
(`base_url`, API key, and model) is restored from Android secure storage into
Rust Core. The API key is never persisted to SQLite or logged. Automatic
retries, tools, images, and provider discovery are not part of this phase.

The native Gemini option uses `POST /v1beta/interactions` against Google's
fixed official API root. Every request is streamed with `store=false`; Rust
remains the conversation owner and never uses `previous_interaction_id`.
Gemini thought summaries become canonical reasoning deltas, while the exact
provider output steps needed for stateless continuation are kept in separate,
versioned Rust-owned SQLite state. They are not message parts and never cross
the Flutter bridge. Gemini credentials use the same Android secure-storage
boundary as OpenAI-compatible credentials. The current default native model is
`gemini-3.7-flash`. See Google's [Interactions API reference](https://ai.google.dev/api/interactions-api-v1)
and [thinking guide](https://ai.google.dev/gemini-api/docs/thinking).

## OpenAI-compatible test configuration

The current manual-test endpoint is:

```text
Protocol:  OpenAI-compatible chat completions
API root:  https://gcli.ggchan.dev
API key:   Android secure storage (entered once in the provider dialog)
Model:     gemini-3.5-flash-search
```

The endpoint and model are prefilled in the provider dialog. After successful
configuration, the API key and provider fields are stored with
`flutter_secure_storage` and restored into Rust Core on the next launch. A
usable key must never be copied into this document, source code, logs, test
fixtures, or SQLite.
