# Kevera Next

Kevera Next is a from-scratch Android LLM chat/RP app for HyperOS 4 and
Android 17. It intentionally does not migrate or translate the legacy Kevera
backend.

The app keeps one deliberately narrow runtime path:

```text
Flutter chat UI + Photo Picker
  -> flutter_rust_bridge
  -> Rust conversation + AssetStore + generation core
  -> ContextProjection + PromptAssembler
  -> canonical ToolRuntime + optional remote MCP tools
  -> OpenAI-compatible or native Gemini Interactions provider (Vision-enabled)
  -> Rust-owned SQLite (metadata-only) + disk assets
```

Flutter owns rendering and frame scheduling. Rust owns domain state,
generation lifecycle, cancellation, and persistence.

The Android Kotlin platform layer owns window and display integration:
`DisplayFrameRateController` hooks into `FlutterSurfaceView`, inspects Android 17 /
HyperOS 4 Adaptive Refresh Rate (ARR) capabilities, and applies frame-rate hints to
the underlying `Surface` (`Surface.setFrameRate`) without view-tree hacks or hard-coded
frequencies. The system retains full ARR power and thermal control. Rust Core is completely
isolated from display and platform lifecycles.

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

A fresh install starts without an active provider. Configure a provider profile
and its secure credential before generating. Mock providers are test-only.

For a local arm64 delivery:

```bash
flutter build apk --release --target-platform android-arm64 --split-per-abi
```

The APK is written to `build/app/outputs/flutter-apk/app-arm64-v8a-release.apk`.
The current release build uses the local debug signing key; it is suitable for
local installation, not a production signing identity. Android 17 (API 37) or
newer is required. HyperOS integration still requires target-device validation.

## Prompt / RP configuration and Library

Phase 11 introduces library entities and conversation bindings:

- `Character`: Defines who the model roleplays (name, definition).
- `Persona`: Defines who the user is (name, content).
- `PromptPreset`: Defines system prompt, scenario, example dialogue turns, and preset-owned custom prompt modules. Every install includes a non-deletable `Default` preset.

Each conversation binds:
- an optional `Character` (nullable, falls back to None on deletion);
- an optional `Persona` (nullable, falls back to None on deletion);
- a required `PromptPreset` (falls back to Default on deletion).

Every generation dynamically resolves the profile into a single canonical snapshot:

```text
Conversation binding (Character? + Persona? + PromptPreset)
  -> resolve_prompt_configuration
  -> PromptConfiguration snapshot
  -> ContextProjection + PromptAssembler
  -> CanonicalGenerationRequest
  -> selected Provider
```

The canonical preview inspects the exact same assembled prompt. Switching profile bindings during active generation is rejected with a busy guard. Non-target items (World Book, long-term memory, RAG, token trimming, vector search) remain excluded.

## Conversation Management

Conversations can be managed directly from the conversation list:

- **Rename**: update conversation title without affecting activity ordering.
- **Pin / Unpin**: pin priority chats to the top of the conversation list.
- **Archive / Unarchive**: archive completed chats out of the main list into the Archived view.
- **Delete**: permanently delete conversation history and associated local attachments.

## Local Full-Text Search

Phase 12B adds high-performance, private, local full-text search across conversations:

- **Indexed content**: Conversation titles, bound Character names, user messages, and completed assistant messages.
- **Strict privacy boundaries**: Native Reasoning, Tagged Drafts, Tool Calls, Tool Results, ProviderContinuation, errors, secrets, uncompleted assistant generations, and prompts/personas/presets are completely excluded.
- **Transactional consistency**: Synchronous index updates inside SQLite transactions across conversation creation, rename, user message edit, assistant regenerate/retry, truncation, and deletion.
- **Pure read-only operation**: Search queries never modify conversation activity timestamps or feed into model contexts.
- **Search UI**: Dedicated Flutter search screen with 300ms debounce, loading indicators, stale request protection, source badges, and direct navigation to chat.

The provider dialog can select an OpenAI-compatible endpoint at runtime. Its
`base_url` is the API root, for example `https://api.openai.com/v1`; Kevera
posts to `{base_url}/chat/completions`. Multimodal requests serialize typed
parts (`text` and `image_url` data URLs with Base64 encoding at HTTP dispatch);
text-only requests preserve plain string content. Supported vision formats are
JPEG, PNG, and WebP. The minimal configuration (`base_url`, API key, and model)
is restored from Android secure storage into Rust Core. The API key is never
persisted to SQLite or logged.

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

## MCP

The MCP settings pages configure multiple independently managed `http://` or
`https://` Streamable HTTP endpoints, such as `http://10.0.2.2:8000/mcp` from
the Android emulator. Each connection completes only after the official `rmcp`
client establishes its lifecycle and retrieves every `tools/list` page. A
server failure is isolated from healthy servers; disconnecting removes only
that server's tool snapshot while conversation and ToolRun history remain.

Kevera prefers MCP `2026-07-28` discovery and uses the SDK's automatic fallback
to the `2025-11-25` initialize lifecycle. MCP is a ToolRuntime backend, not a
Provider feature: OpenAI-compatible and Gemini receive the same canonical tool
definitions and neither adapter knows the tools came from MCP.

The current implementation has no OAuth, stdio, resources, prompts, sampling,
elicitation/MRTR fulfillment, tasks, subscriptions, automatic reconnection, or
raw audio/resource result projection. Cancellation
stops Kevera waiting, sends the SDK request-cancellation signal, and suppresses
late Provider continuation; a remote server may still complete side effects if
it does not honor cancellation.

## OpenAI-compatible configuration

Configure provider profiles in Settings > Provider Profiles:

```text
Protocol:  OpenAI-compatible chat completions or Responses API
API root:  Custom endpoint (e.g. https://api.openai.com/v1)
API key:   Android secure storage (entered per provider profile)
Model:     User-specified model identifier
```

Profiles and secure credentials are saved and restored into Rust Core on app launch. A
usable key must never be copied into this document, source code, logs, test
fixtures, or SQLite.
