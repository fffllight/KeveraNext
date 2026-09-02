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
  -> MockProvider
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

Providers produce an internal canonical event subset, never HTTP chunks,
provider DTOs, or session-owned lifecycle events. The generation session adds
identity and owns public start/cancel/terminal events.
Flutter buffers arriving deltas and schedules one flush with
`SchedulerBinding` for the next display frame. It does not use a periodic timer
and does not ask Rust to emit at a display refresh interval.

## Current boundary

Only a deterministic `MockProvider` exists in Phase 0-3. OpenAI-compatible,
Gemini, prompt assembly, tools/MCP, attachments bytes, and HyperOS presentation
are later phases and do not have placeholder frameworks here.
