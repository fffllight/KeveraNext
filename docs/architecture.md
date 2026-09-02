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
  -> provider-specific HTTP/SSE decoder or deterministic mock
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
Provider wire DTOs never become canonical message data and are not exposed to
Flutter. The narrowly scoped continuation state described below is protocol
metadata, not a second message model. Bridge view types are read-only
projections, not a second source of truth.

SQLite is opened and managed by Rust. Creating a generation persists the user
message and assistant placeholder together. A terminal generation transaction
persists the assistant parts, any required provider continuation, and terminal
status before the terminal event is shown to Flutter. On restart, nonterminal
generations are marked interrupted; they are never treated as still running.

## Provider protocol continuity

Domain history determines the semantic conversation context. Some stateless
wire protocols additionally require model-generated metadata to be replayed.
That metadata is stored separately from canonical messages, keyed by owner
message, provider, model, and schema version. Storage and GenerationSession
treat its payload as opaque; only the owning provider adapter interprets it.

For Gemini Interactions, the adapter stores the controlled output-step sequence
needed to resend thought blocks exactly, including signatures when supplied by
Gemini. It combines those steps with the Core-selected canonical history when
building the next stateless request. Flutter, MessagePart, prompt projection,
and OpenAI-compatible requests never see Gemini steps or signatures. The
continuation is committed in the same transaction as the completed assistant
message, so a completion is never published with missing protocol state.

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

The native Gemini path is:

```text
CanonicalGenerationRequest + matching provider continuation
  -> Interactions input steps (`store=false`)
  -> shared reqwest client and SSE framing
  -> Gemini interaction/step decoder
  -> canonical ProviderEvent
  -> GenerationSession
```

`model_output` text maps to canonical text deltas, thought-summary text maps to
canonical reasoning deltas, and common usage fields map to canonical usage.
`interaction.completed` is the only successful final-response terminal signal;
an optional trailing `done` frame is not a substitute. Function-call
`requires_action` is a nonterminal provider turn; search, vision,
structured-output, background, and provider-native tool steps remain unsupported
and fail explicitly.

## Canonical tool runtime

Function tools use one Rust-owned path:

```text
Provider tool protocol
  -> canonical ToolCall
  -> GenerationSession
  -> ToolRuntime
  -> canonical ToolResult
  -> provider continuation protocol
```

`ToolRuntime` is a small name-to-tool registry. It knows neither Provider wire
formats nor SQLite or Flutter. `GenerationSession` owns the bounded tool loop,
executes multiple calls sequentially, accumulates usage across provider turns,
and uses its existing cancellation token for both HTTP and tool execution. The
debug/test build registers the deterministic `echo` tool; release builds have
an empty registry until real tools are configured.

OpenAI-compatible adapters accumulate indexed `delta.tool_calls` arguments until
the tool turn is complete, then map canonical results back to assistant
`tool_calls` and `tool` messages. Gemini Interactions accumulates
`function_call` argument deltas and maps canonical results to `function_result`
steps. Gemini thought signatures and exact model steps remain opaque
`ProviderContinuation` data; they never enter `ToolCall`, `ToolRun`, messages,
or Flutter.

Each ToolRun transition is committed as requested, running, then a terminal
completed/failed/cancelled state. Startup converts requested or running rows to
interrupted and never resumes a tool automatically. Final assistant content,
generation status, and final provider continuation still commit together before
Flutter sees terminal completion.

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

### MCP tool backend

```text
MCP server
  -> official rmcp Streamable HTTP client
  -> McpRemoteTool
  -> ToolRuntime dynamic snapshot
  -> GenerationSession
```

MCP transport is not a Provider concern. The client prefers the stateless
`2026-07-28` discover lifecycle and uses `ClientLifecycleMode::Auto` to fall
back to legacy `2025-11-25` initialize. A successful connection requires the
lifecycle plus a fully paginated `tools/list`; the converted snapshot is
validated for duplicate names and installed atomically. The SDK owns HTTP,
JSON-RPC, SSE framing, request metadata, and legacy transport state.

`structuredContent` remains JSON. Text-only content is projected into an
ordered canonical JSON list. Unsupported image, audio, resource, MRTR, task,
and future result variants fail explicitly rather than being dropped. MCP
`isError=true` is a canonical ToolResult failure that is persisted and returned
to the model; rmcp transport/protocol failures are fatal Tool execution errors.
Cancellation stops local waiting and uses rmcp's cancellable request handle,
but remote side effects may continue when a server ignores cancellation.

Only `enabled` and `server_url` persist. Peer objects, HTTP connections,
request/session IDs, and SSE state are ephemeral. Startup reconnect is
best-effort and never blocks access to local conversations.

## Current boundary

Phase 6B includes deterministic Mock, OpenAI-compatible chat completions, native
Gemini Interactions, their shared canonical function-tool runtime, and one
optional Streamable HTTP MCP tool backend. Provider selection is one small in-memory
Core-owned switch; active generations retain the provider snapshot they started
with. Flutter's platform adapter restores separate OpenAI-compatible and Gemini
credentials from Android secure storage into Core at startup; Core remains the
active configuration owner, and API keys are never stored in SQLite. A
settings/account framework, MCP OAuth/resources/prompts, image input,
attachment bytes, and HyperOS presentation remain later work and do not have
placeholder frameworks here.
