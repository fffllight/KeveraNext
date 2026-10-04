# Architecture

Implementation baseline: `main` at `b658f85` (2026-09-05). Delivery status and
historical validation records live in [project.md](project.md).

Core raw assistant input uses bounded QuickJS-NG text evaluation with the same
macro/regex source as the Gecko host. This runtime has no host IO or user script
execution. Input macros update the existing synchronous Web projection, then Core
re-evaluates the input and commits global/chat effects in one version-checked
transaction before generation. Later failure or cancellation does not undo that
input commit. Preset macro effects remain incomplete. Gecko owns HTML.

Explicit raw `chat_history` slots use the existing active canonical projection.
Core applies prompt regexes at their original history depths, then classic
macros, and inserts the imported card's depth note. Temporary user input
is placed according to the raw order without creating a message. Raw budgeting
keeps upstream's individual affordability checks and final collection check;
token counts use the existing Core estimator. Names-as-content is supported;
completion names and multimodal history fail explicitly. Raw history macro
effects use the same synchronous projection and versioned write queue as input
effects. Core provides source context, then re-evaluates the preview and commits
global/chat effects before the prompt hook. Its receipt updates versions only,
preserving newer optimistic writes. Budget failure or cancellation retains that
commit. Base-data note/regex effects also run when raw order omits history.

Assistant text generation exposes an awaited prompt hook only after Core assembly.
The existing session owns a one-shot reply bound to a unique request identity;
Gecko runs the actual ordered listeners and macro-like callbacks. Core validates
the returned text messages and final budget before starting the Provider. Closing
a host cancels its waiting preparations. Native-send and multimodal hooks remain
incomplete; no ST provider request object or second transcript is introduced.

## Ownership

Kevera has three deliberately narrow owners:

- Flutter owns widgets, navigation, animation, selection, scrolling, and
  frame-scheduled projection of Rust events.
- Rust owns the canonical conversation and message model, SQLite, generation
  lifecycle, provider boundary, errors, and cancellation.
- Kotlin owns Android document transfers, secure credentials, gallery export,
  foreground generation presentation, Surface/display integration, and the
  Tavern Helper GeckoView host with its fixed built-in bridge. HyperOS
  private integrations remain future work.

There is no local HTTP server, old-Kevera compatibility layer, legacy importer, or second
Flutter business model.

## Built-in Tavern Helper (in progress)

A fixed APK-bundled GeckoView realm renders the assistant and actual frontend iframes.
A build-generated SHA-256 manifest identifies the host assets and Gecko configuration,
even when APK versionCode is unchanged. A single background worker prepares immutable
versioned bundles and atomically publishes them; cache hits check the small manifest and
file sizes without rereading large assets. Disposal cancels preparation, and startup
callbacks check the pending request before touching Gecko on the main thread. GeckoView
and GeckoSession are constructed inside the startup error boundary; failed script calls
report an engine/disconnection error. The existing LinkageError fuse and R8 keepnames remain.
Flutter uses Android hybrid composition for Gecko's SurfaceView; browser updates
must remain visible without a Flutter repaint. Frontend sizing retains the helper's
minimum-vh conversion to the host viewport and measures body height on animation
frames, with observers and viewport listeners removed when the iframe unloads.
One host-level animation frame flushes every pending measurement together with the
follow scroll and the message window update, instead of one frame and one scroll per
iframe. Only messages inside the visible band plus one buffer keep a live frontend
iframe; the rest keep a placeholder height, so scroll position, message indices,
regex depth and every helper API still see the complete transcript. A reclaim
registers its unload listener before the frame leaves the document, then waits off
the scroll loop: every write barrier observes the in-flight teardown, so a frame's
final pagehide write is in before a checkpoint, flush or close answers. Reclaiming
and remounting are window decisions, not message changes: display markup is cached
per message and reused while the message text, status, projection and variable write
sequence are unchanged, so a scroll re-entry neither re-evaluates non-deterministic
macros nor re-fires the side-effecting render event. A frontend whose JavaScript
state an iframe reclaim would destroy pins its message with `keepMessageAlive()`.
Converting a
message body to frontend Markdown/HTML runs in one reused worker isolate rather than
on the isolate that drives frames and awaits Core.
It stays mounted within the current Android chat page; hiding the panel checkpoints
writes, while leaving the chat unloads iframes and flushes their final writes.
The ST host boundary is centralized in the Tavern adapter; Flutter remains presentation,
and Rust owns variables, revisions, SQLite and independent helper generations. These
generations return text without creating chat messages. A fixed built-in WebExtension
provides transport only; there is no general extension installation or update path.
Regex rules and scope permissions are versioned in Rust and exported through the
existing card/preset boundary. Gecko applies display rules to the canonical text
projection; source text remains unchanged. Core runs helper input and history prompt
regexes. Native preset helper requests share worldbook scanning and atomic macro
effects with raw requests, apply field overrides to an ephemeral Core
PromptConfiguration and use the existing assembler and budget pipeline. Helper
history uses canonical messages without native-chat summaries; request-local
history replacements also exclude scene snapshots derived from the saved chat.
Streaming helper output shares ST's default Chat Completion cleanup and AI_OUTPUT
source regexes between the synchronous Web preview and Core validation. Variable
effects use the existing ordered write queue; Core waits for its final receipt
before persisting completion. Already-observed effects survive cancellation, and
output-dependent generations are cancelled when their browser realm disappears.
Helper message creation appends to the same canonical transcript, atomically with
explicit floor variables, without starting generation. Epoch/transcript checks and
the existing conversation reservation protect the transaction. Its Web receipt
merges only new UUIDs, preserving later optimistic writes to existing scopes;
default creation events follow persistence and precede rendering.
Raw default slots reuse that preparation boundary. ST eager character-field
evaluation runs before overrides, including variable effects in fields omitted
from the final order; Core validates and commits them before assembling the request.
Named example-dialogue messages remain explicitly unsupported until their speaker
metadata can cross the canonical/provider boundary without text substitution.
Helper generation and native `/trigger` now share one Core-level prompt hook owner: the
assembled request reaches the Web `GENERATE_AFTER_DATA` listeners before `Started`, and a
failed or still-macro-like prompt is refused instead of reaching the Provider. The same
callback publishes the real request data through `CHAT_COMPLETION_SETTINGS_READY`
(model, stream, the sampling values Core resolved and the tools its runtime resolved)
and accepts listener changes to messages, sampling and the tool set after revalidation.
The Web callback tracks original message objects and temporary source tokens so
reordered or cloned messages retain their canonical source identities. It strips
those tokens before returning the prompt to Core; newly constructed messages have
no source identity.
Values Kevera cannot honour fail explicitly rather than being faked or ignored. A
listener may drop a tool from the advertised set, but it cannot invent or redefine one:
tool execution belongs to the Core runtime, so an unknown definition fails before the
Provider instead of being advertised and then failing at call time. Worldbook scanning
projects the real bound lore
groups to `WORLDINFO_ENTRIES_LOADED` before activation, and entries a listener removes
are validated against the current binding and applied to Core's own scan. After the
scan, the real activated entries are published to `WORLD_INFO_ACTIVATED` through a host
callback injected into the shared preparation, because that module is also evaluated by
Core where no host event source exists; `WORLDINFO_SCAN_DONE` stays unsupported rather
than being faked, since ST emits it from a scan loop whose mutable payload steers the
scan.
Each helper generation carries a run ID distinct from its script-visible generation ID;
Core checks it before accepting a stop or output failure, so a late command from a
previous run cannot cancel a new run that reuses the visible ID.
Imported preset preparation, preset history variable macros and ordinary-chat source-ingestion regexes remain incomplete
and their dependencies fail explicitly before helper generation.
The current partial implementation, Gecko 155 file-access configuration, API gaps and
actual validation evidence are recorded in [tavern_helper.md](tavern_helper.md).

## Non-destructive context summaries

Settings → Model settings → Context summary enables this feature (off by default).
The summary task has its own editable prompt and optional saved model selection;
no selection follows the active chat model. Explicitly selected models require
both a context window and response reserve. Flutter supplies target-bound secure
credentials before a generation; Core reuses `build_saved_model` and the existing
model-task text collector. Credentials and provider instances are never persisted.

`generation/context_summary.rs` runs inside the existing generation task and uses
its cancellation token. Before a budgeted request that would truncate history is
sent, Core plans a prefix ending at a user-turn boundary. It retains the latest
three complete user/assistant turns and the current turn. An image, unsupported
attachment or incomplete message stops the prefix; continuation targets are also
protected. This is deliberately conservative: history after an old image cannot
be absorbed into a prefix summary. Current tool-loop messages and opaque provider
continuations remain owned by the existing session; no compaction runs inside the
tool loop.

Summary input is only the newly covered interval from `ContextProjection` plus a
validated previous summary. It excludes the current input, retained turns, RP
configuration, Scene State, examples, native reasoning and historical tool parts.
Text parts are preserved without regex cleaning or tool-position heuristics.
Oversized input is split at UTF-8 boundaries into sequential relay calls, each
checked with `PromptBudgetSpec` and the summary model's response reserve. Every
character is consumed; an oversized single message is split, never truncated.
The existing heuristic estimator is not a provider-tokenization guarantee.
Empty, incomplete or over-reserve output fails the operation. The entire batch
sequence has a 120-second timeout and shares chat cancellation; no database lock
is held while awaiting providers, and intermediate summaries stay in memory.
The await holds no strong Core reference, so dropping Core cancels summary work
through the existing generation lifecycle.

`context_summaries` stores one derived record per conversation, separate from
messages. The record binds a prefix count, last message ID and SHA-256 fingerprint
of length-framed ordered message IDs, conversation/generation identity, role,
status and all message parts. The visible transcript loader is shared by normal
reads and transactions. Commit re-reads the prefix and compares the previous
valid summary inside one transaction. Every use checks the prefix again, including
whether the retained-turn boundary still permits it. Edits, continuation,
regeneration, variant changes, ordering changes and truncation within the prefix
invalidate the record. Appends outside coverage do not invalidate it; shortening
the suffix can prevent reuse to preserve recent turns.

Only `PromptAssembler` inserts the summary and only the covered prefix disappears
from the model view. Summary insertion does not count as a chat turn for in-chat
prompt depths or replace the original trigger text. A summary is accepted only
when the exact assembled request, all uncovered history, tools and response
reserve fit; there is no second truncation of retained turns on the successful
summary path. Prompt Inspector exposes the actual text, coverage count, boundary
ID and fingerprint under `context_summary`. Before a needed summary exists,
`context_summary_pending` explicitly identifies the preview as the fallback budget
view; Inspector never invokes a model. Original messages, variants and
attachments remain unchanged and available for display/search/export.

Cancellation discards unfinished summary work and cancels the existing generation.
Other failures emit nonterminal `ContextSummaryFailed` with stable code
`context_summary_failed`, record a diagnostic and use the original budgeted request.
The UI localizes the warning for both chat and impersonation. Warnings remain
nonterminal events and diagnostics, separate from the generation error snapshot.
The usual truncation marker still explains fallback in Inspector. Disabling the
feature restores the original projection/budget path.

Mechanism reference: Liyuan at `fcb653ffc6d9b45a49db4c590e617df9991d4659`,
[`src/stage/assemble.ts`](https://github.com/weidu12123/Liyuan/blob/fcb653ffc6d9b45a49db4c590e617df9991d4659/src/stage/assemble.ts)
and [`src/stage/compact.ts`](https://github.com/weidu12123/Liyuan/blob/fcb653ffc6d9b45a49db4c590e617df9991d4659/src/stage/compact.ts).
Only prefix replacement, retained turns, relay summaries and post-call identity
validation inform this implementation. No runtime, branch tree, body-cleaning
rules, archival memory, world book, vector store or scribe system is imported.

## Model tasks and editable prompts

`generation/model_tasks.rs` owns global chat instructions and title, suggestion, scene
and context-summary model selections in `business_settings`. The global chat selection reuses the
active model ID and secure activation path. Defaults are defined once in Rust;
Flutter edits and restores them from Settings → 模型设置. Existing RP prompt
assembly still owns ordering and context projection.

After a successful reply, the application monitor requests bounded, cancellable auxiliary
calls through the saved provider/model runtime. Core supplies recent text and
character/persona context, validates structured output and requires an explicit
successful provider terminal event. Each result is checked against its source
transcript and settings before persistence. Title generation runs on the first user
turn only when the persisted `conversations.auto_title` flag is set. Default chat
creation explicitly enables it regardless of display language; manual renames and
successful automatic naming clear it. The conditional title update checks both the
original title and eligibility, preserving even a manual rename to the same text.
Existing databases infer eligibility from their previous English/Chinese default
titles or matching character names once during migration.

Suggestions are three user-voice drafts plus a short character status, persisted
against the assistant variant with a transcript hash. They disappear when the
visible transcript changes; tapping appends to the composer without sending.
Scene State without a dedicated model uses the existing chat tool and editable
tool instructions. With a dedicated model, the chat tool is omitted and a
post-reply JSON patch uses the existing reducer, field locks, character whitelist
and snapshot revision check. Failed auxiliary calls never change chat completion.

## Chat generation data flow

```text
user input
  -> thin FRB call
  -> GenerationSession
  -> persist user message and assistant placeholder
  -> PromptConfiguration snapshot + ContextProjection + PromptAssembler
  -> CanonicalGenerationRequest
  -> selected Provider
  -> provider-specific HTTP/SSE decoder (deterministic mock only in Rust unit tests)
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

The bridge exposes user-facing operations and typed projections for chat, RP
libraries, provider/MCP settings, assets, Moments, Scene State, and diagnostics.
Chat commands include send, retry, continue, swipe, impersonate, and cancellation
by generation or conversation identity; internal storage/runtime objects remain
inside Rust.

The bridge lives in `rust/src/api/`, one module per domain (conversations,
generation, characters, prompt presets, providers, MCP, Moments, Scene State,
album, backup, ...). Each module owns its view DTOs and its own `impl KeveraCore`
block, so FRB emits one Dart file per domain; `api/core.rs` only holds the
`KeveraCore` object, its open/drop lifecycle, and display settings.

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

`Storage::load_messages` uses one `LEFT JOIN` over messages and their parts,
ordered by message position and part index. It preserves part-less placeholders
and selects only the active swipe variant. This removes per-message part queries
without adding a transcript cache or a second state owner
(`rust/src/storage/message.rs`).

### Conversation Domain & Management Metadata

Conversation is a long-term managed product entity owned by Rust Core and SQLite:

```text
Conversation
├── semantic content (messages, message_parts, assets, generations, tool_runs)
├── RP bindings (character_id, persona_id, prompt_preset_id)
└── management metadata
    ├── title
    ├── is_pinned
    ├── is_archived
    └── last_activity_at_ms
```

- **Activity Semantics**:
  - `last_activity_at_ms` reflects genuine conversation content activity: sending a user message, editing message history, regenerating assistant responses, or retrying.
  - Metadata mutations (rename, pin/unpin, archive/unarchive, RP profile switching) update metadata only and never alter `last_activity_at_ms`. Old conversations do not jump to the top of the list when renamed.
- **Pin & Archive Relationship**:
  - Archiving a conversation sets `is_archived = true` and atomically clears `is_pinned = false`.
  - Unarchiving sets `is_archived = false` while maintaining `is_pinned = false`.
- **Busy Guards**:
  - Active generation blocks `archive` and `delete` operations with `CoreErrorKind::ConversationBusy`.
  - `rename` and `pin` operations do not mutate semantic history and are safely permitted during active generation.
- **Read Model Projection**:
  - Flutter consumes `ConversationSummary` read models projected directly from SQLite (`SQLite → ConversationSummary → Flutter`).
  - Previews only include user text or final assistant text (excluding hidden reasoning, tool runs, or wire JSON). For image-only messages, `[Image]` / `[N images]` is safely synthesized.
  - Rust applies deterministic canonical sorting (`is_pinned DESC, last_activity_at_ms DESC, created_at_ms DESC, id ASC`) and filters active vs. archived conversations at query time, avoiding any secondary Flutter-side sorting or state caches.

### Active Generation Concurrency & Global Cardinality Alignment

Rust Core strictly guarantees that at most one `GenerationSession` can be active
globally across the entire application at any time:

1. **Global single active generation invariant**: `CoreInner.generation_state` maintains
   `active_conversation_id: Option<String>`. At most one generation session can run
   globally. Execution and platform presentation retain these limits:
   - **Rust Core**: max 1 active `GenerationSession` globally.
   - **Flutter UI**: independent page and application subscriptions project the same Rust-owned generation.
   - **Android Native**: max 1 active `GenerationForegroundService` instance and stable notification.
2. **Pre-mutation reservation**: Before Stage A SQLite mutations (e.g., persisting
   the user message, truncating history, or importing assets), Core acquires an atomic
   reservation in `reserve_conversation`.
3. **Immediate rejection**: If any generation is already running (whether in the same
   or a different conversation), concurrent requests (`start_generation`,
   `edit_user_message_and_regenerate`, `regenerate_assistant`, `retry_assistant_generation`)
   fail synchronously with `CoreErrorKind::ConversationBusy` ("A generation is already running. Please stop it first.")
   before any SQLite writes or file system changes take place.
4. **RAII cleanup**: The reservation is governed by an RAII `ConversationReservation`
   guard. If input validation, prompt configuration resolution, or network dispatch fails,
   or if the generation task aborts or completes normally, the reservation is released
   automatically.
5. **Conversation deletion busy guard**: Deleting a conversation verifies that no active
   generation is associated with the conversation (`ensure_conversation_not_busy`),
   returning `CoreErrorKind::ConversationBusy` if busy.
6. **Truncation surviving message invariant**: When message history is causally truncated,
   any surviving messages (e.g., user message when truncating downstream assistant message)
   whose linked generation is doomed have their `generation_id` atomically set to `NULL`
   prior to deleting the doomed generations. This completely eliminates dangling foreign keys.
7. **FGS stale payload protection & teardown**: `GenerationForegroundService` checks
   incoming payloads against its active generation ID, ignoring stale or out-of-order
   payloads and preventing late terminal payloads from starting new services. When
   FlutterEngine is destroyed, `cleanUpFlutterEngine` dispatches an explicit `ACTION_STOP`
   before channel teardown.
8. **Physical storage modularization**: The `Storage` struct implementation is physically
   partitioned into focused submodules (`rust/src/storage/{mod, schema, conversation,
   message, mutation, generation, prompt_library, asset, tool, tests}.rs`) without introducing
   unnecessary repository or service abstractions.

### Generation ownership and observation

`CoreInner` owns generation execution independently of routes. Send, edit-and-regenerate,
regenerate, retry, continue and impersonate are commands returning a generation ID;
none returns a page-owned execution stream. Preparing sessions already have a cancellation
token, so an explicit stop also works before the provider starts.

`createGenerationSubscription` allocates an observation handle. `watchGenerations`
sends an initial snapshot followed by revisioned domain events. Snapshot capture and
receiver registration share a Rust lock. The broadcast channel holds 128 updates;
a lagging receiver switches to a fresh snapshot and receiver under the same lock.
Snapshots carry accumulated text/reasoning, operation and message identity, phase,
usage, tool state, errors and the generation's `terminal_persisted` result. Ordinary
text/reasoning is cleared only after successful terminal persistence; a persistence
failure retains it in the recovery snapshot for resubscription within this Core lifetime.
`unwatchGenerations` releases the observer without cancelling the session, including when
a page closes before watch attaches.

`ChatPage` subscribes for rendering and coalesces updates by Flutter frame. A covered,
ticker-disabled or non-resumed page unregisters its Core observer and discards pending
page events. A 256-event queue limit also detaches a stalled renderer until its next frame.
Resume creates a fresh snapshot subscription; watch epochs reject callbacks and late
registrations from old subscriptions. Page disposal only unsubscribes and releases widgets.
Reentry restores the snapshot and follows later revisions; asynchronous message reloads
use projection/reload identities to reject stale results. `loadMessages` reads each
message's parts and latest terminal generation ID under the same storage lock. Flutter
hands display ownership to that exact ID even if the DB commit precedes the terminal
event. It retains visible live content when a stripped terminal snapshot arrives before
the read, or the read fails. A continuation's original message remains complete: its
prefix and this generation's suffix are distinguished by commit identity, never text
comparison or message status. Failed/cancelled continuation uses the existing rollback;
unpersisted failures retain the live suffix. Search anchors and reading intent are set
before initial messages/loading are published, independently of watch registration.

Submission preparation, Core activity, and persisted display ownership are separate.
The application monitor retains one submission object per conversation through checkpoint,
credential refresh, and command receipt. Routes attach to the same pending lock and claim
failed drafts once. Preparation leaves existing content visible until a new Core
observation identifies its replacement, including when degraded storage rejects a send.
Stop before dispatch prevents the Core call and releases the local
lock; late preparation callbacks cannot start that stopped submission. Stop after dispatch
uses the observed/returned generation ID and survives route disposal. A receipt only
confirms acceptance; a fresh observation resolves liveness when its ID is not yet visible.
Page exit does not cancel accepted Core work.

`ChatGenerationMonitor`, mounted by `KeveraApp`, observes independently of pages and owns
notification projection and credential orchestration for automatic Scene State, suggestions
and title tasks. It holds the single `ChatModelTasks` object for each conversation;
pages send cancellation/reload requests to that object and subscribe to its results.
Suggestion reloads reject out-of-order responses; only a completed task batch triggers
transcript/title refreshes. After successful terminal persistence, Core releases the generation slot
before publishing completion. Core keeps completion descriptors until the application
claims them once; reconnecting a page cannot rerun follow-ups. ModelTask prompts, stale
anchor validation, cancellation tokens and persistence remain in Rust. Failed/cancelled
generations do not schedule automatic follow-ups; storage finalization failures publish
an error and preserve the existing degraded-storage guard.

Background localization resolves the requested locale against the same supported
locales as Flutter UI. Title metadata refresh failures do not interrupt the remaining
claimed completion descriptors.

Impersonation drafts remain process-local Rust results, with at most one unclaimed draft
per conversation. A subsequent impersonation replaces that draft; an ordinary reply does
not consume it. Reentry restores an active draft or offers the completed result. A nonempty
edited composer is preserved and requires explicit insertion. Draft claiming is a synchronous
bridge operation paired with insertion in the same UI turn, so route disposal cannot occur
between consumption and display. Restore clears these runtime projections; process death
still uses existing interrupted-generation recovery and does not resume execution or drafts.

### Canonical prompt engine

Prompt configuration, conversation history, and provider protocol are separate
responsibility domains:

```text
Conversation binding (Character? + Persona? + PromptPreset)
  -> resolve_prompt_configuration
  -> PromptConfiguration snapshot
  -> ContextProjection + PromptAssembler
  -> CanonicalGenerationRequest
  -> Provider adapter
```

In Phase 11, RP configuration is factored into three independent library entities:

- `Character`: Defines who the model is roleplaying (name, multiline definition).
- `Persona`: Defines who the user is (name, multiline content).
- `PromptPreset`: Defines the model's system prompt instructions, scenario, structured ordered example dialogue turns, and preset-owned custom prompt modules. Every installation guarantees a permanent `Default` preset that cannot be deleted.

`Conversation` holds profile bindings:
- `character_id`: nullable foreign key (`ON DELETE SET NULL`). If deleted, bound conversations fall back to having no character definition.
- `persona_id`: nullable foreign key (`ON DELETE SET NULL`). If deleted, bound conversations fall back to having no persona content.
- `prompt_preset_id`: non-null foreign key. If a custom preset is deleted, all bound conversations are atomically rebound to the `Default` preset.

`PromptConfiguration` is resolved dynamically at generation start:
`resolve_prompt_configuration(conversation_id)` fetches the conversation's bound Character, Persona, and PromptPreset (with its owned custom modules). Rust assembles that configuration using the preset layout; without a layout, the order is System, Character, Persona, Scenario, Scene State, custom modules, examples, and chat. The current authored user turn belongs to the chat sequence, including in draft previews. Relative modules after `chat_history` therefore follow the current user turn in both preview and generation.

Prompt display names and source labels are metadata. The assembler sends nonempty block content verbatim without adding `[System]`, `[Character: name]`, `[Persona: name]`, `[Scenario]`, `[Current Scene State]`, or custom module headings. User-authored headings in the content are preserved. Scene State still uses its existing compact domain projection.

In-chat depth counts only the retained chat messages, including the current authored turn. Depth 0 follows the newest message; depth 1 precedes it. Insertions do not contribute to other modules' depths. Modules resolving to the same insertion slot retain layout order and remain separate messages. Empty modules are skipped.

Keyword triggers read only the draft text or the latest real user message's text parts. The trigger context is captured before budget trimming and remains fixed during assembly. Image metadata and synthetic continue/impersonate instructions never activate keywords.

When a budget is configured, selected tool names, descriptions, and JSON Schemas consume mandatory budget before history selection. Preview and generation use the same tool-definition resolver. Every provider round checks the estimated complete canonical messages plus tool definitions and response reserve, including appended tool calls/results and generated-image estimates. If a tool continuation exceeds the budget, generation fails explicitly before the next provider call; tool results are not silently truncated. Estimates remain heuristic: model tokenization, provider framing, and opaque continuation metadata can differ, so this is not an exact provider-token guarantee. Preview message rows do not separately display tool-schema costs.

Modifying a library Character or Preset while a generation is active only affects subsequent generations on that conversation; the active session retains its resolved snapshot. However, switching conversation bindings while a generation is active is rejected with `CoreErrorKind::ConversationBusy`.

Provider adapters have no Character, Persona, or Scenario knowledge, and tool schemas remain `CanonicalGenerationRequest.tool_definitions` rather than system-prompt text.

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

`ContextProjection` and `ProviderContinuation` therefore solve different
problems: projection selects what the model should semantically see, while a
provider continuation preserves whatever opaque wire metadata is required to
express that selected history faithfully. The prompt engine never parses Gemini
steps or signatures.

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

Shared framing in `rust/src/provider/sse.rs` handles LF, CR, split CRLF, an
initial UTF-8 BOM, and UTF-8 split across HTTP chunks. It scans only newly appended
bytes for line endings, then decodes complete event data. Limits remain 1 MiB per
line, 8 MiB per event, and 16 MiB per push/buffer input. Flushing an unterminated
frame at EOF does not itself establish provider success; the adapter/session
still requires its explicit terminal event.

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

OpenAI-compatible adapters accumulate `delta.tool_calls` arguments until
the tool turn is complete, then map canonical results back to assistant
`tool_calls` and `tool` messages. Servers that omit `index` or `id` (Gemini's
compatible endpoint among them) are grouped by id/name and get a generated call
id. A call's `extra_content` (Gemini thought signatures) is kept as opaque
`ProviderContinuation` data keyed by call id and re-attached to the same
assistant `tool_calls` within the tool loop. Within one tool loop the session carries the
turn's streamed reasoning as a canonical `Reasoning` part; the OpenAI-compatible
adapter echoes it as `reasoning_content` on assistant tool-call messages only for
vendors whose thinking models require it (DeepSeek, Kimi thinking, GLM, MiMo,
Laguna) and drops it everywhere else. History projection never carries reasoning.
A mid-stream `error` object (as relays such as OpenRouter send after HTTP 200)
fails the generation with its rate-limit, authentication or provider class and
the provider's message instead of a generic protocol error.
Preset sampling is applied to the final body: the output limit is sent as
`max_completion_tokens` to OpenAI, Azure OpenAI and MiMo (`max_tokens`
elsewhere), and `temperature`/`top_p` are dropped for GPT-5.2+ models whose
effective reasoning effort is not `none`, since those models reject them.

Gemini Interactions accumulates `function_call` argument deltas and maps canonical results to `function_result`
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
Flutter buffers text/reasoning deltas for at least 33.3 ms between batches and
flushes on the next `SchedulerBinding` frame. The first batch and control events
(snapshot, start, tool state, completion, cancellation, failure) bypass the delay.
A single-shot timer exists only while data awaits its deadline; no periodic timer
or empty frame loop runs. Batch-local string buffers reduce copying, while Rust
continues emitting and persisting independently of display refresh.

HTTPS uses rustls with the bundled Mozilla root set and still validates both
the certificate chain and hostname. This avoids relying on the Android
platform verifier's OCSP behavior for short-lived certificates; certificate
verification is never disabled.

### Providers, models, and credential separation

Rust owns two normalized tables: `providers` stores connection settings and
provider request defaults; `provider_models` stores a stable local model ID,
upstream ID, display name, protocol, capabilities, token budget, request overrides,
favorite flag, and order. Multiple local configurations can share an upstream ID.

Opening an older Next database transactionally splits every `provider_profiles`
row into one provider and one model, retaining its ID for both. The old table is
removed. The existing active-selection key and Moments `profile_id` continue to
identify the model with that same ID; no address-based merging occurs. The
remaining Profile read view is a join, not another persisted configuration.
Legacy single-slot credential bootstrap still uses the normalized storage path.

The provider manager uses `listSuppliers`/`saveSupplier`, `listModels`/`saveModel`,
`discoverModels`, `testModel`/`cancelModelTest`, and `activateModel` through FRB.
Model edits and provider edits reserve the generation mutation boundary. Active
edits validate and construct the replacement before committing; storage and the
active runtime are updated while their locks are held. An invalid edit retains
the prior runtime and budget. Active, auxiliary-task and Moments-referenced models cannot be
deleted, and batch deletion is transactional.

API keys remain in secure storage under the provider's original ID. Provider and
model request headers are separately stored there and bound to provider kind and
API root. Neither keys nor header values are stored in SQLite. Local backups include
endpoint-bound API keys; request headers remain excluded. Startup,
model activation, and Moments settings restoration resolve those bound records.
`CoreInner` owns one `reqwest::Client` (`provider::build_http_client`); every provider it builds — chat, model tasks, summaries, Moments steps, model discovery and tests — clones it and shares the connection pool, so follow-up tasks reuse the chat's TLS connections. HTTP clients do not follow redirects with custom credentials. Restoring a backup
clears the active selection and preserves endpoint binding checks.

Request bodies must be JSON objects. Adapters merge protocol defaults, provider
overrides, then model overrides recursively; arrays are replaced. Model/message
identity, stream mode, tool declarations, and continuation controls cannot be
overridden. Header names are case-insensitive; authentication and transport headers
are reserved. Explicitly disabled vision/tool capabilities reject incompatible
canonical requests before HTTP. Reasoning settings are validated against the
model's reasoning capability.

Model discovery handles provider pagination and deduplicates upstream IDs without
changing saved models. Flutter presents a searchable selection with select-all and
existing-model markers. `addDiscoveredModels` validates and inserts the selection
in one Rust transaction; repeated upstream ID/protocol pairs preserve existing
settings. Provider ordering uses `reorderSuppliers`, which requires every current
provider ID exactly once. Both ordering and model additions survive restart.

The provider manager supports supplier/model search, model counts, favorite
filtering, explicit default-model actions, and a separate batch selection mode.
Connection, capability, context-budget and request-override editors use grouped
sections; API keys can be revealed locally. Tests use the current draft, complete
only after a valid terminal event, have a 30-second limit, and support cancellation without activating or saving the draft. Batch
model tests run sequentially. Favorites appear first in the chat model picker;
search matches supplier name, model alias, and upstream ID.

### Single-system compatibility (Qwen local templates)

Some local inference servers apply a chat template that rejects any `system`
role other than the first message (`System message must be at the beginning.`).
A per-model `single_system_message` flag (default off, never inferred from the
model ID) makes the OpenAI-compatible Chat Completions adapter collapse every
system message into one leading message, in their original relative order,
joined with a blank line. The toggle appears only for `openai_compatible`; the
Responses adapter already lifts system text into `instructions`.

The rewrite happens only on the serialized request copy, after canonical
messages are mapped, so it covers first sends and tool-continuation turns
alike without touching canonical messages, presets, history, or the database.
Non-system messages keep their role, content, relative order, and
`tool_calls`/`tool_call_id`; a single already-leading system message round-trips
unchanged including its `name`, while a genuine merge drops ambiguous names.
Moving mid-conversation injections to the front changes prompt order and is not
a semantics-preserving conversion, which the setting text states explicitly.
Kevera does not implement Jinja or emit Qwen control tokens; the chat template
stays with the inference server.

### Native Claude and Gemini generateContent

Alongside OpenAI Chat Completions, Responses, and Gemini Interactions, the native
adapter supports Claude Messages and Gemini `streamGenerateContent`. It projects
canonical text, images and tool results, emits domain events, and leaves execution
to the existing ToolRuntime. Claude content blocks and Gemini thought signatures
are retained as opaque continuation payloads, scoped to protocol, upstream model,
and assistant identity. Replay inserts missing tool results without dropping
signed blocks. Premature EOF, malformed tool arguments, invalid completion reasons,
and cancellation never become successful completion.

Protocol references: [Claude streaming](https://platform.claude.com/docs/en/build-with-claude/streaming)
and [Gemini generateContent](https://ai.google.dev/api/generate-content).
The adapters do not add provider-hosted search, code execution, or image generation.

### Provider capability controls (Phase 22)

The Phase 22 controls below now belong to individual models. These notes describe
the original Interactions/OpenAI behavior; the native protocols above add their
own wire mappings:

- **Reasoning Effort Domain & Clamping**: Profiles optionally configure `reasoning_effort` (`off | auto | minimal | low | medium | high | xhigh | max`, default `NULL = auto`). The ladder is `minimal < low < medium < high < xhigh < max`. If a model family supports a subset of the ladder, clamping searches upward first for the nearest supported level, then downward.
  - *OpenAI family normalization*: Models like DeepSeek map `off` to `None`; Mimo-v2 maps `off` to `"none"`; Kimi-k3 and Grok map `off` to `"low"`; GPT-5.x/o1/o3/o4 and other families are mapped strictly according to their documented capabilities.
  - *Gemini family normalization*: Configured reasoning effort is clamped and translated into `generation_config.thinking_level` (`minimal | low | medium | high`). No numerical token budget is sent.
- **Gemini Custom Base URL**: Gemini profiles optionally accept custom base URLs for reverse proxies or enterprise gateways (`http`/`https` scheme, no query or fragment, path prefix supported). Non-HTTPS endpoints require explicit `allow_insecure_http: true`. The adapter formats the interaction endpoint as `{base_url}/v1beta/interactions`.
- **OpenAI Responses API Adapter**: OpenAI-compatible profiles can toggle `use_responses_api` to route requests through the `/v1/responses` wire protocol instead of `/v1/chat/completions`.
  - Serializes canonical requests to Responses API format (`instructions` for system, `function_call` for tool calls, `function_call_output` for tool results, and `reasoning: { summary: "auto", effort: ... }`).
  - Decodes SSE event types (`response.output_item.added`, `response.text.delta`, `response.reasoning.delta`, `response.function_call_arguments.delta`, `response.output_item.done`, `response.completed`, `response.incomplete`, `response.failed`).
  - Handles DashScope endpoint rewriting automatically when host contains `dashscope` (`/api/v2/apps/protocols/compatible-mode/v1/responses`).

### Multi-Server MCP tool backend (Phase 21)

```text
mcp_servers table
  -> McpManager (sessions map, position order)
  -> official rmcp Streamable HTTP client per server
  -> incremental ToolRuntime dynamic registration
  -> GenerationSession
```

MCP tools support multiple concurrent servers:
- **Server configuration**: Persisted in SQLite `mcp_servers` table (`id`, `display_name`, `server_url`, `allow_insecure_http`, `enabled`, `position`, timestamps). Legacy single-slot `mcp_config` is automatically migrated into `mcp_servers` and dropped.
- **Multi-server isolation**: `McpManager` maintains connection sessions for each server independently. Connection failures, timeouts, or disconnection on one server do not disrupt other running or healthy servers.
- **Incremental tool registration & collision rejection**: Connected tools are registered into `ToolRuntime` dynamically in `position` order. If a connecting server declares a tool name already registered by an earlier server or built-in tool, **only that colliding server's toolset is rejected** and marked as `Error ("Duplicate tool name: <name>")`, preserving earlier tools.
- **Lifecycle & state**: Connection state (`connected`, `connecting`, `disconnected`, `error`, `disabled`), tool counts, and error messages are strictly ephemeral in-memory state. After `runApp`, cold startup requests one background connection attempt per enabled server through Rust Core, without blocking launch. Failures remain available for manual retry; foreground resume, page rebuilds, and manual disconnect do not trigger reconnection.
- Only `server_url`, `allow_insecure_http`, `enabled`, and metadata persist in SQLite. Peer objects, HTTP connections, request/session IDs, and SSE state are ephemeral.

## Multimodal attachment domain and vision wire mapping

```text
MessagePart::Image (attachment_id, asset reference)
  -> ContextProjection (user images only, preserves order)
  -> CanonicalMessagePart::Image
  -> CanonicalGenerationRequest (asset_resolver)
  -> Provider request serialization:
       - AssetResolver reads file bytes from AssetStore
       - Base64 encoding only immediately before HTTP dispatch
       - OpenAI: data URL parts ("data:image/png;base64,...")
       - Gemini: InteractionContent::Image ("data": "<raw base64>", "mime_type": "...")
```

### Single bytes boundary

`MessagePart::Image` stores only canonical metadata and asset references. SQLite
never stores image BLOBs or Base64 payloads. Base64 encoding occurs strictly
during provider serialization immediately prior to HTTP dispatch. Base64 strings
never enter SQLite, message parts, PromptInspection, logs, Flutter state, or
provider continuation records.

### Canonical context and resolution

`CanonicalGenerationRequest` carries an `Arc<dyn AssetResolver>` trait instance.
When building provider payloads, providers resolve the asset file path via
Rust-owned storage without passing file paths or binary data through Flutter.

Historical images from earlier turns project into ordinary semantic context
on follow-up turns. In multi-turn conversations and across Core restarts,
images are re-projected from the persistent conversation store.

### Provider-specific wire rules

- **OpenAI-compatible**: User messages containing images use typed content parts
  (`type: "text"` and `type: "image_url"` with `url: "data:<mime>;base64,<payload>"`).
  Text-only messages preserve plain string `content` serialization for full regression
  compatibility. JPEG, PNG, and WebP are supported; GIF is explicitly rejected for
  vision requests.
- **Gemini Interactions**: Multimodal inputs map to `InteractionStep::UserInput`
  containing `InteractionContent::Text` and `InteractionContent::Image`
  (`data: "<RAW_BASE64>"`, `mime_type: "<MIME>"`). No data URL scheme is used.
  The provider strictly enforces the 20MB inline request size limit via conservative
  pre-flight estimation and post-serialization size verification. Images never enter
  `ProviderContinuation`.
- **Prompt Preview**: Displays formatted metadata only (`[Image]\nasset_id: ...\nmime: ...\ndimensions: ...`),
  never leaking Base64 or data URLs into the inspection UI.

## Android platform and display integration

```text
Flutter UI
    ↓ rendered by
FlutterSurfaceView
    ↓
Android DisplayFrameRateController
    ↓
Surface.setFrameRate(high hint)
    ↓
Android / HyperOS display policy
```

The Android platform layer owns native window, Surface, and display integration:

- **Strict isolation**: Display, refresh rate, and Surface lifecycle are pure presentation
  concerns owned by Kotlin (`MainActivity`, `DisplayFrameRateController`,
  `DisplayFrameRatePolicy`). Flutter aggregates ephemeral motion signals; Rust
  persists the user's adaptive/balanced setting without implementing display policy.
- **FlutterSurfaceView hook**: The controller hooks into the true rendering surface via
  `FlutterActivity.onFlutterSurfaceViewCreated(FlutterSurfaceView)`, observing
  `SurfaceHolder.Callback` without view-tree traversal or reflection.
- **Adaptive Refresh Rate (ARR)**: The controller queries Android 16+/17
  `Display.hasArrSupport()` and prefers `Display.getSuggestedFrameRate(Display.FRAME_RATE_CATEGORY_HIGH)`.
  If ARR is unavailable or invalid, it falls back to inspecting `Display.supportedModes`
  matching the current physical resolution.
- **Surface frame-rate hint**: Applies
  `Surface.setFrameRate(targetRate, FRAME_RATE_COMPATIBILITY_DEFAULT, CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS)`
  only while the Surface is valid and the Activity is resumed. Adaptive mode requests
  high refresh during scrolling (including auto-follow), dragging and transitions;
  the final motion ending starts a 300 ms grace period before resetting to `0f`.
  Balanced mode, power saver and MODERATE-or-higher thermal status relinquish the
  hint immediately. Pause clears motion; resume starts idle. The system retains
  authority over actual panel refresh. GeckoView's independent surfaces are not controlled.
- **Idempotent and event-driven**: Kotlin listens for activity, mode, lifecycle,
  display and power/thermal changes, and applies only changed targets or new surfaces.
  Flutter deduplicates aggregate activity before crossing the platform channel.
  There are no per-frame native frame-rate calls. Motion sources clean up on
  completion/disposal; removed scrollables are checked while a scroll is active.

## Android generation presentation and foreground service

```text
Rust GenerationSession
    ↓ canonical GenerationEvent stream
ChatGenerationMonitor (application lifetime; independent of page frame scheduling)
    ↓
GenerationPresentationProjector (pure derived projection)
    ↓ GenerationPresentation snapshot (version 1)
GenerationPlatformBridge (thin MethodChannel)
    ↓ kevera/platform/generation_presentation
Android GenerationForegroundService (dataSync FGS lifecycle)
    ↓
Android GenerationNotificationRenderer (standard Android notification)
```

The generation presentation layer provides background task survivability and visibility:

- **Strict ownership boundary**: Rust owns generation truth, prompt assembly, and cancellation tokens. Flutter derives an ephemeral, immutable `GenerationPresentation` snapshot from canonical `GenerationEvent`s. Kotlin owns Android service and notification lifecycles.
- **Pure projection and deduplication**: `GenerationPresentationProjector` maps stream events into UI phases (`preparing`, `reasoning`, `generating`, `toolRunning`, `completed`, `failed`, `cancelled`). Consecutive `textDelta` and `reasoningDelta` events are strictly deduplicated; notifications do not update on a per-token or per-frame cadence.
- **Foreground Service with `dataSync`**: Declared with `android:foregroundServiceType="dataSync"`. FGS is started immediately upon user-initiated send while the Activity is in the foreground. It does not perform lazy background startup and respects Android 15+/17 `onTimeout` cumulative execution limits.
- **No second generation runtime**: The Android Service does not run HTTP clients, does not invoke Rust Providers, and does not maintain a second headless engine or KeveraCore.
- **Single cancellation path**: Tapping the "Cancel" notification action triggers `ACTION_CANCEL` on `GenerationForegroundService`, which routes `cancelGeneration` via MethodChannel to Flutter, invoking `core.cancelGeneration(generationId: id)`. Cancellation reuses the existing Rust `GenerationSession` cancellation token.
- **Ephemeral presentation**: Presentations are never written to SQLite or treated as authoritative state. On process death, subsequent app restart relies on existing Rust storage recovery (`interrupted`), leaving no ghost notifications.
- **Permission decoupling**: Android 13+ `POST_NOTIFICATIONS` is queried gracefully. Revoking notification permission hides the notification drawer entry without crashing or stopping FGS background generation.
- **Local network access**: `MainActivity.onPostResume` requests missing Android 17 `ACCESS_LOCAL_NETWORK` (Nearby devices) permission once per Activity instance. The native permission prompt supports LAN model and MCP endpoints; denial does not block app startup.

## Conversation mutation and causal truncation

Phase 10 implements linear history conversation mutations across Rust Core and Flutter:

```text
User Action (Edit / Regenerate / Retry / Delete)
    ↓
Busy Guard Check (active generation on conversation returns ConversationBusy)
    ↓
Stage A: SQLite Atomic Transaction
    - Linear history truncation (position > or >= target)
    - Dependent generations and tool runs deleted
    - Invalidated provider continuations deleted
    - Atomically import new image assets (failed import touches no DB rows)
    - Retain existing assets without re-importing
    - Prune orphan assets after commit
    - Create new generation + assistant placeholder (if regenerating)
    - Update conversation updated_at_ms
    ↓
Stage B: Fresh GenerationSession Lifecycle (if regenerating)
    - Assemble prompt with latest active PromptConfiguration
    - Active Provider dispatch
    - Stream canonical GenerationEvents to Flutter
```

Key invariants:
- **Strictly linear visible transcript**: The transcript rendered, exported, searched, and sent to providers is a strictly linear history — no branching trees, no conversation DAGs. (Phase 17 swipe variants see below: archived variants exist in storage but exactly one variant per reply slot is visible.)
- **Causal truncation**: Modifying or deleting turn `k` permanently truncates turns `k+1..n` and deletes all downstream generations, tool runs, and continuations.
- **Continuation invalidation**: Truncating an assistant message invalidates its Gemini session signature; editing an earlier turn purges all downstream signatures.
- **No external tool rollback**: Database `ToolRun` records for deleted turns are deleted, but real-world external tool side effects are never rolled back or compensated. A warning modal prompts users before mutating history that executed external tools.
- **Atomic asset retention & pruning**: Retained assets stay in SQLite; unreferenced image files on disk are cleanly removed only after transaction commit.
- **Busy guard**: Mutations requested while a generation is active on the same conversation are rejected with a structured `CoreErrorKind::ConversationBusy` error.
- **User edit & assistant regenerate**: Users can edit text and add/remove image attachments with "Save & Regenerate" or "Save only". Assistant messages offer "Regenerate" when complete and "Retry" when failed/interrupted/cancelled.
- **Assistant reply edit**: A complete assistant message can be rewritten in place (`edit_assistant_message`) without truncation or regeneration. All text parts — one per continuation for a continued reply — collapse into a single text part at the first text position; reasoning, tool and attachment parts are kept. Only results derived from that message's old text are dropped (its provider continuation and chat suggestions); downstream turns, scene state and swipe siblings are untouched.

## Generation interactions (swipe / continue / impersonate)

Phase 17 extends the durable generation session model with three interaction kinds, now merged into `main`:

```text
Swipe group (messages table)                generations.kind
  variant_group_id (shared per slot)          'normal'    — default turn generation & swipes
  variant_active (exactly one per group)      'continue'  — appends text to the tail message
      ↓                                        'impersonate' — headless draft, no message rows
  visible transcript = linear truth
```

Key invariants:
- **Variant rows, not embedded JSON**: every swipe variant is a full assistant message row, so parts, provider continuations, tool runs, generation history, and search documents inherit their existing durable lifecycle with zero new code paths.
- **Exactly one visible variant per slot**: reads (message loading, summaries, export, continuation loading, search backfill) filter `variant_group_id IS NULL OR variant_active = 1`; the visible transcript stays the single context truth.
- **Regenerate = archive + append**: a complete target becomes an inactive variant and the new reply appends after the group tail, causally truncating downstream messages; failed/interrupted targets keep delete-and-replace retry semantics.
- **SillyTavern prompt trigger**: a completed-reply regenerate uses `swipe` for preset and interop `injection_trigger` matching; retry and failed/interrupted/cancelled replacement use `normal`. The Kevera operation remains `regenerate` for observation and UI.
- **Browsing never truncates**: `select_variant` flips visibility flags (and search docs) atomically; message row count and downstream history are untouched.
- **Headless group healing**: any truncation that deletes the active member of a partially surviving group re-activates the highest-position remaining variant and restores its search document, inside the same transaction.
- **Continue appends, failure rolls back**: completion appends parts after the original ones; cancellation appends non-empty streamed text only, without a continuation payload or scene-state commit. Appended cancellation text invalidates the target's stored provider continuation; an empty cancellation preserves it. Both re-index search over the merged parts and leave the target `complete`. Failed/interrupted continuations leave the original text untouched — error state lives on the generation row.
- **Impersonate owns no message rows**: `kind='impersonate'` generations have nullable user/assistant references; the draft is observed through Core snapshots/events carrying no message id; unclaimed results stay in Core memory across navigation and are never persisted (dropped on restart by design).
- **Synthetic control instructions**: continue/impersonate instructions are appended after the assembled prompt and included in mandatory token accounting. They are separate from the authored chat sequence and never supply keyword-trigger text.
- **Recovery is kind-aware**: startup and backup-restore recovery mark nonterminal generations interrupted without clobbering continue target text or expecting message rows for impersonate drafts.

## Scene State snapshots (Phase 25)

Rust owns the canonical Scene State model, validation, reducer, compact prompt
projection, and built-in tool in `rust/src/scene_state/`. Flutter submits typed
edits and displays snapshots/diffs; it does not compute the active branch state.

```text
Visible completed assistant variant (or conversation root)
        -> Storage selects base Scene State snapshot
        -> existing Prompt Engine projects Current Scene State
        -> GenerationSession owns pending in-memory state
        -> ToolRuntime / update_scene_state validates and applies a patch
        -> successful terminal SQLite transaction:
             assistant parts + continuation + Scene State snapshot + status
        -> FRB completion -> Flutter reloads canonical projections
```

- **Snapshot identity**: `scene_state_snapshots` stores full state with conversation,
  optional assistant anchor, causal parent, and revision. Active state is selected
  from visible completed messages, with a root fallback; no mutable conversation
  pointer becomes a second authority. Storage errors propagate instead of silently
  replacing persisted state with an empty scene.
- **Generation semantics**: Retry/Regenerate starts from the parent turn; Continue
  starts from the current assistant snapshot and updates that anchor on success.
  Swipe selects the matching variant state. Delete/truncate and restart derive
  state from the surviving visible history. Failed or cancelled generation never
  commits its pending state; terminal persistence failure enters the existing
  storage-degraded path.
- **Bounded model writes**: `update_scene_state` supports `set`, `remove`, and
  `affect_delta`. The schema names actual allowed character IDs. Reducer validation
  rejects invalid paths, types, limits, and model-locked fields atomically. A session
  guard binds the tool to pending state and unbinds it when the session exits.
- **Manual edits**: the FRB mutation takes the conversation reservation, then checks
  `expected_snapshot_id` and `expected_revision` inside the storage transaction.
  Stale edits and lock changes fail instead of overwriting a newer snapshot.
- **Prompt and settings**: deterministic compact text enters the existing layout,
  budget, and Inspector path via `PromptSource::SceneState`. Settings are stored
  under `business_settings["scene_state.settings"]`; the snapshot table is included
  in the existing SQLite backup. There is no separate state store or prompt engine.

## Local full-text search

Phase 12B implements safe, local, Rust-owned full-text search over conversation titles, bound character names, user messages, and completed assistant messages:

```text
Query Input (Flutter LocalSearchPage)
    ↓ 300ms debounce + monotonic request generation ID
KeveraCore.search(query, limit)
    ↓ Rust Core
SQLite Query Execution
    ├─ search_documents (FTS5 virtual table, unicode61 tokenizer)
    │     - conversation titles
    │     - user message text parts
    │     - completed assistant text parts
    │     - ranked by bm25(search_documents) ASC, rowid DESC
    ├─ conversations + characters (parameterized LIKE)
    │     - bound character names
    │     - deduplicated with title match (title takes precedence)
    ↓
Deduplicated SearchResults with UTF-8 safe snippets
    ↓ flutter_rust_bridge
Flutter LocalSearchPage (results list, badges, time, navigation)
```

Non-ASCII queries and keywords shorter than three characters also use an escaped
substring query over the same privacy-filtered search documents. FTS hits come first;
the fallback excludes those hits and fills only the remaining result limit.

Key invariants:
- **Strict Privacy Isolation**: Native Reasoning, Tagged Drafts, Tool Calls, Tool Results, ProviderContinuation, Error kinds/messages, image bytes/metadata, persona definitions, preset definitions, and incomplete assistant turns (Generating, Failed, Cancelled, Interrupted) are strictly excluded from the search index and unsearchable.
- **Synchronous Transactional Consistency**: All index mutations (insert, update, delete) occur inside the exact same SQLite transaction as the canonical operation (create conversation, rename conversation, delete conversation, start generation, finish generation, edit user message, truncate, regenerate, retry).
- **Read-Only Invariant**: Executing a search never alters `last_activity_at_ms`, updates timestamps, or feeds into Prompt, Model generation, or RAG.
- **Stale Query Protection**: Flutter UI uses a monotonic request generation counter to discard slow out-of-order search responses.

## Runtime integrity and failure hardening

Phase 11.3 hardens core runtime boundaries, mutual exclusion, and failure recovery across Rust Core, Flutter, and Android:

```text
User / Platform / Network Event
    ↓
GenerationState Guard & Invariant Validation
    ├─ Mutual Exclusion: Tool Runtime Mutation vs Generation Reservation
    │     - reserve_tool_runtime_mutation() acquires RAII guard, rejects if active generation
    │     - reserve_conversation() rejects with RuntimeBusy if MCP mutation active
    ├─ Storage Degradation Gate:
    │     - Terminal persistence failure sets storage_degraded
    │     - All future reservations rejected until restart (prevents DB desync)
    ├─ Authoritative Persisted Mutation Impact:
    │     - inspect_mutation_impact() queries SQLite tool_runs (position >= target)
    │     - Destructive mutations abort if verification query fails
    ├─ Presentation Delivery Single-Flight:
    │     - Flutter bridge single-flight FIFO queue with deduplication & retry
    │     - Stream error or engine teardown triggers explicit clearPresentation()
    └─ Network Scheme Enforcement:
          - Provider/MCP HTTP endpoints require explicit allow_insecure_http flag
          - Security enforced by Rust Core URL scheme validation, not Manifest
```

Key invariants:
- **MCP Connection Concurrency**: Creating and connecting MCP servers uses a shared `BackgroundOperationReservation`, allowing chat, model tasks, and Moments to proceed concurrently. Connecting an already connected server reuses its live service, preserving pending tool requests. Existing generations retain their advertised tool definitions. Destructive MCP edits and disconnects still require `ToolRuntimeMutationReservation` and reject active generation/background work (`ConversationBusy`); restore and configuration mutations remain excluded while a connection is in flight (`RuntimeBusy` for conflicting new operations).
- **Storage Degradation Lifecycle**: If terminal SQLite generation persistence fails, `GenerationState` transitions to degraded state (`storage_degraded`). Core rejects any new generation or profile update with a persistent `CoreErrorKind::Storage` error instructing app restart. This ensures in-memory generation state never diverges from durable storage.
- **Authoritative Persisted Tool Impact**: Whether downstream tool activity exists is determined exclusively by querying SQLite `tool_runs` joined with `generations`. Flutter never assumes absence of tool side-effects upon query errors; all destructive operations (turn deletion, edit & regenerate, conversation deletion) abort immediately if the query fails.
- **Platform Presentation Lifecycle Integrity**: Presentation snapshots are delivered via single-flight FIFO dispatch with retry on transient platform failure. When a generation stream fails after start, `clearPresentation` is invoked explicitly to guarantee no ghost FGS notifications persist.
- **Explicit Insecure HTTP Opt-In**: Local and testing HTTP endpoints require explicit opt-in in provider and MCP settings. Plain HTTP is rejected at the Rust transport layer regardless of platform manifest configuration.

## Backup, restore, and credential boundaries

`rust/src/backup.rs` and `rust/src/storage/backup.rs` own archive validation,
SQLite snapshots, and managed asset transfer. Flutter supplies file paths through
the Kotlin document bridge and displays progress/results.

- Backup sanitization runs on the copied SQLite database. It removes legacy URL
  credentials/query/fragment data and legacy Moments API keys without mutating
  live settings. The sanitized snapshot is physically rewritten with SQLite `VACUUM`
  before hashing and archiving, removing free-page remnants. Diagnostic log files
  remain outside the archive. Flutter reads bound provider and Moments API-key
  records from Android secure storage; Rust validates their names and bindings and
  includes them in the bounded manifest with `secrets_included: true`. The ZIP is
  not encrypted. Custom headers and other secure-storage records are excluded.
- Restore validates the archive and managed asset identities in staging, migrates
  the staged schema, recovers nonterminal generations/tool runs, and clears the
  active provider profile pointer. The runtime returns to an unconfigured provider;
  profile activation is required before further generation. Logging settings are parsed
  and validated, and MCP rows decoded, before the swap. All credential-bearing runtimes
  are cleared before replacement. A post-commit initialization error returns
  a restart flag together with the restored keys through FRB, refreshes the UI
  and blocks generation until restart. Rust-only callers retain the
  `restore_committed_reinitialize` error.
- After the database commits, Flutter writes included API-key records back to
  Android secure storage with their original endpoint bindings, including when
  runtime reinitialization fails. A secure-storage write failure is reported as
  data restored but keys incomplete; retrying restore is safe. Older archives
  without keys leave secure storage unchanged. Imported SAF
  cache copies are cleaned through `DocumentPlatformBridge`, while Rust owns its
  own temporary exports and managed data paths. Character-card imports pass a 10 MiB
  cap to Kotlin, which enforces it while copying the stream and removes failed copies.
- Main-chat model activation carries the same kind/normalized-URL credential target
  used by model tasks. Rust checks it under the provider mutation reservation before
  binding either an API key or custom headers.
- SQLite `user_version = 1` records the atomic historical attachment-index backfill;
  subsequent opens rely on the normal message write/edit paths to maintain the index.

## Diagnostics logging

Logging keeps the same ownership boundary as generation:

```text
Flutter errors / Rust diagnostics / Provider requests / Canonical context
        -> Rust LogStore
Android errors / bootstrap failures
        -> native recovery journal -> Rust LogStore
        -> bounded JSONL files under <dataDir>/logs
        -> thin FRB read/settings/export API
        -> Flutter Logs viewer
        -> existing Kotlin SAF document save for explicit export
```

- **One write owner**: Rust owns files, rotation, retention, size limits, request
  metadata, and canonical context snapshots. Flutter only projects entries and
  forwards errors. Kotlin owns a small, app-private, no-backup recovery journal
  for Android exceptions and failures before Core is available. Rust imports
  records by stable ID into atomic files and only then removes journal records.
  Kotlin also copies explicitly prepared exports to the user-selected document.
- **Provider-wide coverage**: `LoggedProvider` wraps every protocol adapter
  at construction, including providers
  used by Moments. Each tool continuation is recorded as its own provider
  request with duration, outcome, request shape, and usage. Start and terminal
  records share a request ID; a process exit cannot erase the fact that a request
  started. Terminal errors include both the user message and redacted debug context.
- **Private content is opt-in**: application and request metadata logging are on
  by default. Context logging is off by default because it stores the canonical
  prompt text. Provider response chunks and wire-format base64 never
  enter logs; continuation payloads are represented by an opaque placeholder,
  and secret-shaped tool fields and known API-key prefixes are redacted.
- **Bounded and separate from business data**: active files rotate at 4 MiB;
  default retention is seven days with a 50 MiB total cap. Logs live outside
  SQLite and the asset manifest, so full Kevera backups do not contain them.
  Logging settings are business data and are reapplied to the live log store after restore.
  Clearing requires an explicit UI confirmation, while exported JSONL uses the
  existing prepared-file cleanup boundary.
- **Error coverage**: Flutter installs global capture before bootstrap and formats
  exception fields and unfiltered stacks without relying on debug-only diagnostic
  trees. A custom FRB handler records returned API errors before callers simplify
  them, with a whitelist of IDs rather than arbitrary arguments. Generation and
  Moments failures are recorded in Rust even when no page is listening. The Rust
  tracing subscriber records this crate's events and span identity; panic records
  use an atomic file without taking the normal writer lock. Android captures Java
  exception causes/stacks and recovers OS-provided crash/ANR/low-memory metadata
  on the next launch (ANR text traces when available). Native tombstone binaries,
  arbitrary request headers, and attachment bytes are not logged.
- **Completeness and recovery**: detail bodies have no character truncation;
  summaries remain bounded. The viewer pages through all retained records using
  timestamp/ID cursors. Normal writes flush and sync before returning; the error
  FRB call is synchronous. Export holds the writer lock and streams every retained
  file, returning I/O failures instead of silently skipping files. Damaged records
  produce visible warnings while valid records remain readable; raw export retains
  the damaged bytes. A write failure is surfaced and Dart attempts native recovery.
  The bootstrap failure page can export diagnostics without opening Core. Retention
  and size settings still delete old files: this is diagnostic storage, not a
  guarantee of capture under disk exhaustion or an immediate OS kill. OS history
  availability and HyperOS crash behavior require device verification.

## Application Shell & Chat UI Structure

Phase 13 consolidates the Flutter Application Shell and Chat interaction architecture into clear, decoupled, feature-packaged layers while strictly preserving Rust as the sole source of durable business truth:

```text
lib/
├── app/                  Bootstrap & error presentation (KeveraApp, AppErrorView)
├── chat/                 Chat page coordinator, timeline, composer, bubble, export
├── conversations/        Conversation list, archived list, row, management dialogs
├── logging/              Log viewer/settings and Flutter error forwarding
├── platform/             Android/HyperOS bridges (SAF document bridge, FGS presentation)
├── rp/                   RP Library, character/persona/preset editors, profile dialogs
├── search/               Local full-text search page & result item jump handlers
├── settings/             Provider profiles, MCP server manager, secure credentials
├── shell/                Root 4-tab shell (KeveraShellPage) & floating KeTabBar
├── theme/                Design tokens, KeSurface floating material, kevera_theme
└── ui_kit/               Token-driven UI primitives (buttons, cards, controls, menus, app bar)
```

Key invariants:
- **Zero Global State Frameworks**: No Riverpod, Bloc, Cubit, Redux, MobX, or GetX. Page state is driven by ephemeral Flutter state coordinators reading from and writing to `KeveraCore`.
- **Chat Timeline Unidirectional Flow**:
  - `ChatPage` projects generation observations and composer drafts; `ChatGenerationMonitor` owns route-independent submission preparation, and Rust owns accepted sessions.
  - `ChatTimeline` manages scroll anchoring and passes immutable message models and callbacks down to `MessageBubble`.
  - `ChatComposer` encapsulates text input, pending multimodal images, and editing mode banners.
- **Message Bubble Interaction Model**:
  - Tapping message text or the bubble toggles a 48dp-target action row below the bubble, with direct copy, edit/regenerate, and quote actions. Collapsed messages reserve no action-row space; text selection remains available.
  - Long press on the bubble surface or tapping the overflow button (`Icons.more_horiz`) opens a standard `showModalBottomSheet`.
  - User messages offer `Edit message` and `Delete from here`.
  - Completed assistant messages offer `Regenerate`, and either `Delete response` (tail assistant turn) or `Delete from here`.
  - Failed, interrupted, or cancelled assistant messages display a direct, prominent `[ Retry ]` button.
  - During active generation (`actionsEnabled = false`), mutation actions are disabled.
- **AppBar Overflow Menu Consolidation**:
  - Replaces individual IconButtons with conversation title, bound character subtitle, and a single `PopupMenuButton` (`More options`).
  - Provides unified access to `Conversation profile`, `Prompt preview`, `Export`, `Model Providers`, and `MCP tools`.
  - Global RP management belongs to `RpLibraryPage`, one of the four shell tabs.
- **Root Shell Structure (Phase 16)**:
  - `KeveraShellPage` is the app root: a 4-tab `IndexedStack` (Chats, Characters/RP Library, Discover, Settings) behind `extendBody` edge-to-edge chrome. Local search opens from the conversation list; Discover hosts the album and Moments.
  - `KeTabBar` provides floating opaque navigation (`KeSurface` tab-bar role, solid-tint selection lens with AndroidLiquidGlass-style drag/spring interaction) above the extended body, keeping safe-area insets and 44dp tap targets.
  - Tab state is ephemeral widget state; durable truth stays in `KeveraCore`.

## Design System: Tokens, Surfaces, and UI Kit

Phase 16 introduces a token-first design system while leaving all durable business semantics in Rust:

```text
KeTokens (ThemeExtension: colors / spacing / radii / typography / motion / sizes)
        ↓ consumed by
kevera_theme.dart (light/dark ThemeData) · lib/ui_kit/ primitives · migrated feature pages
        ↓ renders as
KeSurface (8 roles) → opaque `floating` fill + border + shadow
```

Key invariants:
- **Single Styling Authority**: `KeTokens` (registered as a `ThemeExtension`) is the only source of color, spacing, radius, typography, motion, and size values; migrated widgets must not carry hardcoded palettes.
- **Floating Surface Boundary**: `KeSurface` is the only sanctioned floating material. Its 8 roles (`navigation`, `tabBar`, `composer`, `sheet`, `popover`, `contextMenu`, `shortInteractionControls`, `overlayClear`) resolve shape from tokens and fill with the opaque `floating` color. Floating surfaces do not use `BackdropFilter`: the earlier Liquid Glass material paid a per-surface backdrop readback and blur every frame over scrolling content, which was too expensive on device.
- **UI Kit Ownership**: `lib/ui_kit/` primitives (`KeButton`, `KeIconButton`, `KeCard`, `KeListGroup`/`KeListRow`, `KeSwitch`, `KeSegmentedControl`, `KeMenuButton`, `KeAppBar`, `KeLargeTitleHeader` for top-level tabs) are the shared widget vocabulary; feature pages compose them instead of re-deriving Material styling.
- **Restyle-Only Migration**: migrating remaining surfaces to tokens/ui_kit changes presentation only — no `flutter_rust_bridge` call path, state coordination, or domain logic may change during the migration.

## Display and Rendering Settings (Phases 23–24)

Phase 23 establishes one persisted display-settings model and Phase 24 consumes
its rendering fields without changing the schema:

```text
Rust DisplaySettings -> business_settings["ui.display"]
        -> thin FRB get/set methods
        -> DisplaySettingsController (serialized optimistic writes + rollback)
        -> DisplaySettingsScope
        -> app ThemeMode + chat Markdown / reasoning / code-block rendering
```

Key invariants:
- **Single durable owner**: Rust-owned `business_settings` stores the seven-field settings snapshot. Flutter holds only the active UI projection.
- **Stable schema boundary**: Phase 23 defines color mode and all Phase 24 rendering fields together; Phase 24 adds consumers, not another persistence model.
- **Native surfaces follow the app theme**: the color mode is also sent over `kevera/platform/display` to `UiModeManager.setApplicationNightMode`, so Android-drawn surfaces (launch window, GeckoView content prompts) resolve `values-night` and the `ke_*` colors in `res/values*/colors.xml`, which mirror `KeColorTokens`. The system persists the override, so the next cold start already uses it.
- **Ordered writes**: controller updates are serialized so a failed older write cannot roll back a newer successful setting.
- **Independent rendering controls**: user, assistant/live, and reasoning Markdown switches do not alter canonical message content.
- **Streaming presentation**: `ChatPage` owns one `LiveMessageProjection`. Coalesced text, reasoning, and usage deltas notify the active timeline row without rebuilding the page or historical bubbles. Structural events still update the page; terminal content is retained until persisted messages are loaded. The existing 30 Hz coalescer schedules rendering on Flutter frames.
- **Markdown reuse**: each `KeMarkdown` caches its stylesheet by theme tokens and prose parameters and shares a stateless code-block builder. Changed live text still goes through complete Markdown parsing; there is no paragraph splitting or incremental parser.
- **Code preservation**: collapsing changes presentation only. Expansion and copy always retain the complete code block, while wrapping selects soft wrap or horizontal scrolling.

## SillyTavern Character Card v3 Interoperability (CCv3)

Phase 14 implements CCv3 character card JSON and PNG interoperability in Rust Core (`rust/src/card/`):

```text
Import Flow:
  bytes (PNG / JSON)
    ├── (PNG) -> png_text::read_card_chunk -> extracts ccv3 (fallback chara)
    └── (JSON) -> direct bytes
          ↓
  card::parse::parse_card (v1 / v2 / v3 tolerant normalization)
          ↓
  CardData (normalized domain + raw Value)
          ↓
  Storage::create_character_full (name, definition, first_message, alternate_greetings, asset_id)
  Storage::set_character_card_raw_with_format (raw JSON payload)

Export Flow:
  Storage::get_character + Storage::get_character_card_raw
          ↓
  card::merge::merge_card (Strategy B restricted) / synthesize_card
          ↓
  merged JSON Value (spec="chara_card_v3", v1 mirrors, private state stripped)
          ↓
  CardFileFormat (JSON / PNG)
    ├── JSON -> pretty-printed UTF-8
    └── PNG  -> dual-chunk write (chara v2 + ccv3 v3) preserving original IDAT image bytes
```

Key invariants:
- **Strategy B (Restricted) Merge Model**: Canonical domain (Rust `Character`) is authoritative for name, definition, first message, alternate greetings, and avatar image. Updates merge into the raw payload while unknown fields, custom extensions, creator info, and tags pass through untouched. SillyTavern private runtime fields (`chat`, `avatar`, `fav`) are stripped on export.
- **Dual-Chunk PNG Export**: Aligns with SillyTavern specifications by writing both `chara` (v2 spec envelope) and `ccv3` (v3 spec envelope) `tEXt` chunks. On import, `ccv3` is preferred over `chara`.
- **Definition Boundary Management**: Description, personality, and scenario are assembled into `definition` upon import with a delimiter (`\n\n---\n\n`). Upon export, cards with existing raw preserve their original sub-fields; native characters export full `definition` to `description`.
- **Codec-Only Scope**: The card codec does not evaluate lorebooks, macros, or `system_prompt` / `post_history_instructions`; those run in the Tavern runtime and the Core-owned worldbook library described below. CHARX/BYAF/YAML archives remain out of scope.

## Character-Based Album (Phase 18)

Phase 18 introduces character-based album management, indexing, and image materialization:

```text
Message Attachments & Asset Indexing Flow:
  User Upload / MCP Tool Result (Image)
          ↓
  materialize_image_bytes -> writes asset file, sets origin ('upload' | 'generated')
          ↓
  reindex_message_attachments -> populates message_attachments (message_id, attachment_id, part_kind)
          ↓
  Album Queries:
    album_buckets -> joins message_attachments, messages, conversations, assets
                     excluding album_hidden_assets, grouped by character_id
    album_photos  -> deduplicates identical asset per character (taking earliest message timestamp)
          ↓
  FRB API -> Flutter UI (AlbumShelfPage, AlbumDetailPage, AlbumPhotoViewer)
          ↓
  Android 17 MediaStore -> saveImageToGallery (or SAF document fallback)
```

Key invariants:
- **Indexed Attachment Registry**: `message_attachments` table with compound primary key `(message_id, attachment_id, part_kind)` replaces table scans (`LIKE '%attachment_id%'`) during asset garbage collection, guaranteeing exact referential integrity and fast album queries.
- **MCP Image Materialization & Prompt Sanitization**: tool results returning `ContentBlock::Image` base64 are immediately materialized to disk with `origin = 'generated'`. The prompt context replaces the multi-megabyte payload with `{"type": "text", "text": "[generated image: <id>]"}`, strictly preventing LLM context window exhaustion. Image `asset_url` / `image_url` fields in structured results or JSON text results are downloaded into the same attachment pipeline, with URL deduplication, the server's HTTP opt-in, no redirects, a download timeout, and the existing image byte/dimension limits. Cancellation or partial failure reclaims all materialized files from that call; ordinary prose URLs are not fetched.
- **Character Album Deduplication**: when a character uses or generates the same asset across multiple messages or conversations, the album deduplicates to a single photo instance with `taken_at_ms` reflecting the earliest message creation timestamp.
- **Soft Hiding**: `album_hidden_assets` preserves historical message content while filtering hidden photos from album shelf cards, counts, and detail grids.
- **Native Platform MediaStore**: Android 17 scoped storage exports images directly to `Environment.DIRECTORY_PICTURES/Kevera` via `MediaStore.Images.Media.insert` without requiring legacy storage permissions or SAF picker interaction.

## Moments Text Domain (Phase 19)

Phase 19 implements the Moments (朋友圈) text domain as an independent, lightweight second generation lane in Rust Core (`rust/src/moments/`), FRB API, and Flutter UI (`lib/moments/`):

```text
Moments Architecture & Data Flow:

User Trigger (Feed/Dialog/Reaction)
        ↓
  FRB API -> MomentRunner::enqueue_*_job
        ↓
  SQLite Persistence (moments, moment_reactions, moment_jobs, moment_job_steps)
        ↓
  MomentRunner (Background Tokio Loop)
    ├── Wakes on notify (enqueue / retry / step completion / restore); takes oldest runnable step (post steps before comment steps)
    ├── Limits concurrent tasks via ConcurrencyGate (default 2, configurable 1..6)
    ├── Resolves Character identity (<=1200 chars card) & recent 5 posts (<=1500 chars)
    ├── Invokes Provider directly via one-shot complete_once (bypasses GenerationSession)
    ├── Parses structured JSON reply or tags with clean fallback
    └── Persists result & updates revision ticker
        ↓
  FRB watch_moments Stream -> Flutter MomentRepository -> UI Re-render
```

Key invariants:
- **Flutter access**: Pages call `KeveraCore` directly for Moments operations. `MomentRepository` only owns the shared revision subscription and its lifecycle.
- **Model output never triggers another model call**: All job step members are fixed at enqueue time. No recursive or cascaded generation loops exist. The only chat-domain action is `outreach`, which directly creates/updates a 1:1 conversation, inserts 1 assistant message into SQLite and FTS5, and schedules nothing downstream.
- **Second Generation Lane**: Moments bypasses `GenerationSession` and can run alongside chat. Activity reservations keep provider configuration stable while a step or provider snapshot is being prepared.
- **Bound Moments credentials**: A saved model uses one in-memory record containing its API key and custom headers, bound to the model ID, provider kind, and base URL. Flutter refreshes that record atomically after secure-store reads; Rust rejects stale targets when refreshing or resolving the provider. Restores clear the record. Unbound presets retain their separate credential path.
- **Notify-driven runner**: `MomentRunner::notify` uses `notify_one`, which keeps a permit when the loop is between waits, so a job enqueued while the queue is being scanned is never missed. An idle runner has no timer wakeups and does not query SQLite. Every job transition bumps the Moments revision, so Flutter pages refresh through `watch_moments` instead of polling.
- **Minimal, self-contained prompts**: Characters post about their own life. Prompt assembly uses strictly character definition (<=1200 chars) and recent 5 posts (<=1500 chars). No chat history, no long-term memory, no MCP tools, no vector DB.
- **Durable Queue & Step Lifecycle**: All 6 job kinds (`post`, `reactions`, `replies`, `banter`, `regenerate`, `outreach`) persist durable steps (`pending`, `running`, `answered`, `failed`, `cancelled`) in SQLite. Failed steps can be individually retried. Finished jobs beyond 50 are automatically pruned.
- **Foreground Synchronization**: When background moment jobs are actively running, Flutter `MomentJobMonitor` coordinates with `GenerationPlatformBridge` to present foreground notifications with progress indication, and clears when idle.

## Moments Image Pipeline (Phase 20)

Phase 20 extends only the post path. Rust remains the owner of image-tool
configuration, execution, asset identity, and persistence; Flutter supplies
user-selected file paths and renders canonical asset projections.

```text
Character post text + image_prompt
        ↓
Bound MCP server/tool + rendered arguments ({{prompt}}, optional {{seed}})
        ↓
ToolRuntime source-scoped execution
        ↓
MCP ContentBlock::Image / JSON image URLs -> managed generated Asset
        ↓
SQLite transaction: Moment + Assets + moment_attachments + answered step
        ↓
MomentPostView.images -> Flutter grid -> viewer -> Android MediaStore export

User image paths -> Rust AssetStore import ────────────────┘
```

Key invariants:
- **Stable tool identity**: the saved binding includes both MCP server ID and tool name. Dispatch verifies both identities instead of resolving a same-named tool globally.
- **Text-first, image-optional behavior**: image generation runs only after a valid post response. Missing prompts, tool failures, and empty image results become bounded step warnings and do not discard the text post; cancellation still follows normal job cancellation.
- **Single asset truth source**: uploaded and generated Moment images use the existing `assets` table and managed asset directory. `moment_attachments` stores only ordered references, and asset pruning counts both chat and Moment references.
- **Atomic visible state**: a generated post, its asset metadata/references, and the answered job step commit together. Materialized files are reclaimed if metadata persistence fails.
- **Thin Flutter boundary**: Flutter never receives MCP image base64 or tool wire payloads. It selects paths, displays resolved `AssetView` files, and delegates gallery export to the existing Kotlin platform bridge.
- **Chat image projection**: persisted tool-result image attachments are projected into ordinary image view parts with managed display paths, alongside their tool status card. Successful continuation appends attachments to the existing message; the same canonical references feed the in-app album without a separate import step.

## Current boundary

The current code includes Phase 25 Scene State snapshots and tool updates.
Phase 18 delivered the
character-based album, Phase 19 the Moments text domain, Phase 21 multi-provider
profiles and multi-server MCP, Phase 22 provider capability controls, Phase 23
the display-settings foundation and color mode, and Phase 24 rendering controls.
The Phase 20 Moments image pipeline is also integrated.
Phase 17 generation interactions are merged. Phase 16's design-system
foundation is merged (its Liquid Glass material has been replaced by opaque `KeSurface`), while its remaining surface migration and HyperOS 4
real-device validation are still pending. Claude Messages and Gemini
generateContent are served by the native adapter alongside OpenAI-compatible
Chat Completions / Responses and Gemini Interactions. Super Island, HyperOS focus/promoted notifications, CVW, and
freeform windowing remain future work.


Built-in assistant worldbooks use a Core-owned named SQLite library with versioned
global/character/chat bindings. Embedded CC books initialize once atomically;
exports overlay the current primary book. Raw generation shares a bounded pure JS
single-pass scanner with its Web preview and verifies book/binding revisions
before committing macro effects. Constant/selective before/after and depth/role groups
are currently supported, including the helper's reverse-history insertion and macro phases. Ordinary generation
runs the same shared scan in Core (`apply_native_worldbook`) and hands its before/after/depth
blocks to the existing assembler; with an active binding but no known model context window it
fails explicitly rather than silently omitting an enabled worldbook.
See `tavern_helper.md` for the exact compatibility and tokenizer limits.
