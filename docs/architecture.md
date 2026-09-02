# Architecture

## Ownership

Kevera Next has three deliberately narrow owners:

- Flutter owns widgets, navigation, animation, selection, scrolling, and
  frame-scheduled projection of Rust events.
- Rust owns the canonical conversation and message model, SQLite, generation
  lifecycle, provider boundary, errors, and cancellation.
- Kotlin owns future Android 17 and HyperOS 4 platform integration.

There is no local HTTP server, compatibility layer, legacy importer, or second
Flutter business model.

## First vertical slice

```text
user input
  -> thin FRB call
  -> GenerationSession
  -> CanonicalGenerationRequest
  -> selected Provider
  -> OpenAI-compatible HTTP/SSE decoder or deterministic mock
  -> canonical ProviderEvent
  -> GenerationSession reducer
  -> FRB delta events
  -> SQLite transaction before an FRB terminal event
  -> Flutter next-frame projection
```

`KeveraCore` is an opaque Rust object. It owns storage and the active generation
controls. Each generation task has one cancellation token and one event sink;
completed tasks remove their control entry, and dropping the core terminates
remaining tasks.

The bridge exposes only user-facing operations: create/list conversations,
load messages, send a message as an event stream, and cancel the active
generation by generation or conversation identity.

## Domain and persistence

Rust has one authoritative `Conversation`, `Message`, and `MessagePart` model.
Provider wire data is not persisted and is not exposed to Flutter. Bridge view
types are read-only projections, not a second source of truth.

SQLite is opened and managed by Rust. Creating a generation persists the user
message and assistant placeholder together. A terminal generation transaction
persists the assistant parts and terminal status before the terminal event is
shown to Flutter. On restart, nonterminal generations are marked interrupted;
they are never treated as still running.

## Streaming and rendering

Providers consume a canonical message request and produce internal canonical
events, never HTTP chunks, provider DTOs, or session-owned lifecycle events.
The OpenAI-compatible path is:

```text
CanonicalGenerationRequest
  -> minimal chat/completions request DTO
  -> reusable reqwest client
  -> byte-buffered SSE framing
  -> OpenAI stream decoder
  -> canonical ProviderEvent
  -> GenerationSession
```

The SSE framer is independent of OpenAI JSON and accepts arbitrary network and
UTF-8 boundaries. `[DONE]` completes only after a supported protocol finish
reason; malformed JSON, an unsupported tool finish, or EOF without `[DONE]`
fails the existing generation lifecycle. The generation session adds identity,
owns cancellation, and persists terminal state before publishing a terminal
event. Dropping the selected HTTP future or response stream on cancellation
closes the in-flight request; there is no provider-specific cancel flag.
Flutter buffers arriving deltas and schedules one flush with
`SchedulerBinding` for the next display frame. It does not use a periodic timer
and does not ask Rust to emit at a display refresh interval.

HTTPS uses rustls with the bundled Mozilla root set and still validates both
the certificate chain and hostname. This avoids relying on the Android
platform verifier's OCSP behavior for short-lived certificates; certificate
verification is never disabled.

## Current boundary

Phase 4 includes deterministic Mock and OpenAI-compatible chat-completions
providers. Provider selection is one small in-memory Core-owned switch; active
generations retain the provider snapshot they started with. Flutter's platform
adapter restores the selected provider fields from Android secure storage into
Core at startup; Core remains the active configuration owner, and the API key
is never stored in SQLite. A native Gemini-protocol provider, a
settings/account framework, tools/MCP, image input, attachments bytes, and
HyperOS presentation remain later work and do not have placeholder frameworks
here.
