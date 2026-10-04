# Project

Repository: <https://github.com/fffllight/KeveraNext>

The application is named Kevera. Settings → About displays application information
and reference projects/specifications, including the AndroidLiquidGlass
interaction reference. Repository, package, and Android application identifiers are unchanged.

## SillyTavern interoperability

The current implementation and its compatibility boundaries are documented in
[sillytavern_interop.md](sillytavern_interop.md). The Rust-owned card, preset,
prompt and persistence behavior is exposed through the RP library and preset
editor; it shares the current built-in Tavern Helper runtime instead of creating
a second prompt engine.

## Built-in Tavern Helper work in progress

The source audit and minimal phased port plan are in [tavern_helper.md](tavern_helper.md).
The work adds bundled Gecko rendering, Rust-owned helper metadata and independent
helper generation to the existing chat domain, including explicit raw message sequences. A synthetic frontend has completed
generation, atomic message/variable updates and force-stop/reopen on an API 37 emulator.
Basic script scope toggles, source editing, buttons and persisted script data now run
in the embedded realm, which stays mounted throughout the current chat page. Native
message refresh preserves unchanged script windows. Imported-card prompt dependencies,
complete script management, cross-chat runtime lifetime and the real-card loop remain incomplete. This is not a
numbered delivered milestone or HyperOS proof.
Display regex rules, current-scope regex APIs and variable macro formatting are now
connected to Rust persistence and the iframe renderer. The supplied preset's original
player HTML loads and its volume control operates on a real audio element; this does
not establish compatibility for the entire preset or its generation dependencies.
Bound named worldbooks now activate in ordinary native chat as well: Core runs the
same shared scan the helper uses and feeds its before/after blocks and depth groups
into the existing assembly, placing the two blocks in an imported preset's own
`worldInfoBefore`/`worldInfoAfter` slots. Previously any conversation with an enabled
bound book refused to generate outside helper raw generation. Entry-level rules that
are still unsupported (extra injection positions, probability, sticky/cooldown/delay,
groups, automation, character filters) keep failing visibly before the provider.
Emulator evidence covers a deterministic fixture request (the real bound book's
before block and its depth group, with entry macro effects committed) and one live
run against the real provider; the same pass also finished the helper panel's Ke
control migration and let the composer menu consume the back gesture instead of
leaving the chat, which restored the Flutter test gate to green.
Native assembly now runs the shared classic macro pass over the preset and card
fields it renders, so `{{getvar}}`/`{{setvar}}`/`{{incvar}}` apply instead of
reaching the provider as template text, and a seeded `{{random}}` re-rolls once per
request. The dependency precheck that hard-rejected preset extension metadata,
creator notes and the card depth note is gone: the same evaluator decides, and the
card depth note is injected even when no world book is bound. Emulator runs show
`RUNS 1` then `RUNS 2` (the committed variable read back) with no literal braces in
any request.
Card runtime macros (`{{chardepthprompt}}`, `{{creatornotes}}`,
`{{charversion}}`, `{{greeting::N}}`) and the model budget macros
(`{{maxPrompt}}`/`{{maxContext}}`/`{{maxResponse}}` and their `Tokens` forms) render
from the same per-request projection. Nested macros stay explicitly unsupported
because they belong to SillyTavern's opt-in experimental macro engine, not its
default one, and `{{input}}` because Kevera's draft lives in Flutter rather than
Core; a scan of 552 cached community card files shows the macros real cards use
(`{{user}}`, `{{char}}`, `{{random}}`, `{{pick}}`, the time family, outlets) are
covered.
A defect audit round fixed three defects in this area: the signed clock form
(`{{time_UTC±N}}`) leaked its literal text when no request stamp existed while every
other clock macro failed, `{{greeting::N}}` failed for a card whose alternates exist
without a `first_mes`, and a normal native send never evaluated the card's
`creator_notes` for its effects because that eager field pass is switched off on the
native path. The card field projection now carries `creator_notes` and native
assembly asks for the unrendered card fields, so the notes' write macros apply while
the helper and `/trigger` paths keep their single JS pass.
World book outlet entries (position 7) activate like any other entry and reach the
request only through `{{outlet::key}}`, matching SillyTavern's
`extension_prompt_types.NONE` handling; the scan, the plan projection and the
native field pass all carry them, and a device import confirmed the storage
round-trip plus a preview where the outlet content appeared exactly once.
Host clock macros (`{{time}}`, `{{date}}`, `{{weekday}}`, `{{isotime}}`,
`{{isodate}}`, `{{datetimeformat}}`, `{{time_UTC±N}}`) render from one timestamp
Core stamps per request, and the same stamp travels through the helper plan so the
Web preview and Core's recompute agree. Core's QuickJS has no Intl, so these use
fixed numeric/English forms instead of moment's locale strings; a device run read
`CLOCK PROBE 03:19 2026-09-11 Friday 19:19` for the local and UTC forms.

## Provider/model management update

Provider connections now own multiple independently configured models. The manager
supports discovery, manual entry, editing/duplication, ordering, favorites, search,
batch deletion and cancellable sequential connection tests. Chat and Moments resolve
model selection through Rust; keys and custom request headers stay in secure storage.

Available model protocols are OpenAI Chat Completions/Responses, Gemini
Interactions/generateContent, and Claude Messages. Provider/model JSON request
overrides are applied inside Rust adapters. Existing Next profiles migrate
transactionally with their IDs and credential bindings preserved. See the current
provider section in `docs/architecture.md`; Phase 21/22 entries below record their
original implementation, whose combined table and editor have now been replaced.

Models whose protocol is OpenAI Chat Completions can enable a single-system
compatibility switch (`single_system_message`, default off). It merges every
system message into one leading message for local chat templates such as Qwen's
that reject a non-leading system role. The rewrite affects only the serialized
request copy, so canonical messages, presets, history and the database keep their
order. Mid-conversation system prompts move to the front, so this is not a
semantics-preserving conversion; the setting text states that explicitly. The
chat template remains the inference server's responsibility.

This update does not add proxy configuration, account balances, multiple-key
rotation, OAuth, Vertex AI, provider sharing/groups, or provider-hosted tools.
Deterministic tests do not constitute real-endpoint or HyperOS-device acceptance.

## Model settings and chat suggestions

Settings → 模型设置 now exposes the global chat model, title summary, chat
suggestions and Scene State model selectors, each with editable instructions and
a restore-preset action. Title and suggestions are off until a model is selected;
Scene State defaults to the chat model's existing tool path. Dedicated task calls
reuse saved model protocols, credentials and headers without activating a different
chat model. Suggestions append to the draft and support multiple selections;
manually editing the draft permits selecting a suggestion again.

## Current milestone

Documentation baseline: `main` at `b658f85` (2026-09-05).

The latest numbered delivery on `main` is Phase 25. Moments images, Scene State,
diagnostics logging, and the subsequent correctness and performance fixes are
integrated. The numbers in the long list below index capabilities; only explicit
`Phase` labels identify delivery batches.

### Phase registry

| Phase | Scope | Status |
| --- | --- | --- |
| 14 | SillyTavern CCv3 character card interoperability | Complete |
| 15 | Prompt Engine V2 | Complete |
| 16 | Design-system UI migration (Liquid Glass material later replaced by opaque `KeSurface`, 2026-10-04) | Foundation merged; remaining surfaces queued |
| 17 | Generation interactions (swipe, continue, impersonate) | Complete; merged into `main` |
| 18 | Character-based album | Complete |
| 19 | Moments text domain | Complete |
| 20 | Moments image pipeline | Complete; merged into `main` |
| 21 | Multi-provider profiles and multi-server MCP | Complete |
| 22 | Provider capability controls | Complete |
| 23 | Display settings foundation and color mode | Complete |
| 24 | Rendering settings | Complete |
| 25 | Scene State Feature Module V1 | Complete |

Phase 0–13 labels remain historical; their sub-phase names and acceptance
records are not renumbered. Unscheduled work such as World Book remains
unassigned.

### Implemented capabilities

1. Android-only Flutter app targeting SDK 37 on HyperOS 4.
2. Rust canonical conversation/message domain, attachment domain, and SQLite storage.
3. Owned, cancellable generation sessions using OpenAI-compatible,
   and Gemini Interactions adapters.
4. Multimodal context projection and provider-specific wire serialization for images
   (JPEG, PNG, WebP) with single-source base64 generation at HTTP dispatch.
5. Thin `flutter_rust_bridge` API and minimal chat page.
6. Frame-coalesced stream rendering and restart restoration.
7. Provider-neutral ToolRuntime with durable ToolRun lifecycle and bounded cancellation.
8. Official-rmcp Streamable HTTP backend with atomic tool snapshots.
9. Rust-owned active Prompt Configuration with ContextProjection and PromptAssembler.
10. Android 17 / HyperOS 4 display capability discovery and Adaptive Refresh Rate (ARR)
    Surface hint integration on `FlutterSurfaceView` (`Surface.setFrameRate`).
11. Generation presentation projection (`GenerationPresentationProjector`) deriving
    deduplicated snapshots (`preparing`, `reasoning`, `generating`, `toolRunning`,
    `completed`, `failed`, `cancelled`).
12. Android `dataSync` Foreground Service (`GenerationForegroundService`) and standard
    Android notification (`GenerationNotificationRenderer`, `kevera_generation` channel)
    for reliable background execution.
13. Notification Cancel action routing via MethodChannel to existing Rust `GenerationSession`
    cancellation token.
14. Canonical conversation mutation and causal linear history truncation in Rust Core
    (`edit_user_message`, `edit_user_message_and_regenerate`, `regenerate_assistant`,
    `retry_generation`, `delete_message_and_subsequent`).
15. Atomic Stage A SQLite transaction (linear truncation, cascade generation/tool deletion,
    continuation invalidation, atomic image import, retention, and orphan asset pruning).
16. Conversation busy guard rejecting concurrent mutations during active generation with
    structured `CoreErrorKind::ConversationBusy`.
17. Flutter conversation mutation UI (composer edit mode with cancel/save-only/save-and-regenerate,
    thumbnail bar with retained asset management, assistant regenerate & retry, delete turn,
    and external tool side effect warning dialogs).
18. Independent RP library domain entities in Rust SQLite (`Character`, `Persona`, `PromptPreset`
    with owned custom modules and example dialogue).
19. Lossless migration from Phase 7 singleton schema (`prompt_configuration` / `prompt_modules`)
    to library tables and conversation foreign keys (`character_id`, `persona_id`, `prompt_preset_id`).
20. Fallback and cascade semantics: Character/Persona deletion cascades `NULL` to bound conversations;
    preset deletion atomically rebinds conversations to the non-deletable `Default` preset.
21. Dynamic prompt configuration snapshot assembly at generation dispatch (`resolve_prompt_configuration`)
    leaving `ContextProjection` and `PromptAssembler` pure and unchanged.
22. Active generation busy guard on conversation profile updates (`update_conversation_profile`).
23. Flutter RP Library (`RpLibraryPage` with Characters, Personas, Presets tabs), Prompt Preset Editor
    (`PromptPresetEditorPage` with Character/Persona removed), and Conversation Profile Dialog
    (`ConversationProfileDialog` with profile bindings and prompt preview).
24. Single active generation invariant per conversation strictly enforced in Rust Core via
    atomic pre-mutation `ConversationReservation`, rejecting concurrent generations with
    `ConversationBusy` before any Stage A SQLite mutations or file imports.
25. Conversation deletion busy guard (`ensure_conversation_not_busy`) rejecting deletion
    during active generation.
26. Parent PromptPreset `updated_at_ms` touch on custom prompt module mutations.
27. Default PromptPreset uniqueness enforced via SQLite partial unique index (`WHERE is_default = 1`),
    with migration normalizing multiple defaults to the oldest.
28. Robust migration handling missing prompt config rows and dropping legacy tables cleanly.
29. Stale profile preview disabled with helper guidance when unsaved profile changes exist;
    removed invalid conversation/preset fallbacks in `PromptSettingsPage`.
30. Physical modularization of `Storage` into `rust/src/storage/{mod, schema, conversation,
    message, mutation, generation, prompt_library, asset, tool, tests}.rs` maintaining a single
    `Storage` struct without unnecessary repository abstractions.
31. Android `minSdk = 37` locked in `build.gradle.kts`, removing redundant legacy API conditionals
    in native platform controllers while maintaining robust runtime platform exception handling.
32. Global single active generation invariant strictly enforced across Rust Core, Flutter, and
    Android FGS: atomic pre-mutation reservation prevents multiple concurrent generations anywhere in the app.
33. Causal message truncation atomically clears `generation_id = NULL` on surviving messages linked to
    doomed generations before deleting those generations, preventing dangling generation foreign keys.
34. Android FGS stale payload protection (`shouldAcceptPayload`) rejecting mismatched updates or late
    terminal triggers, and explicit FGS teardown during `cleanUpFlutterEngine`.
35. Flutter presentation delivery success latch and retry, and session-scoped notification permission prompt guard.
36. Flutter composer draft preservation on edit failure and external tool side-effect warning on delete confirmation.
37. Rust-owned conversation management metadata (`is_pinned`, `is_archived`, `last_activity_at_ms`) with idempotent SQLite migration backfilling from historical `updated_at_ms`.
38. Strict activity semantics: `last_activity_at_ms` updates on user send, message edit, regeneration, and retry, while remaining strictly unchanged on rename, pin, archive, or RP profile updates.
39. Pin & archive invariants: archiving a conversation atomically clears pin; unarchiving restores conversation to active list as unpinned.
40. Concurrency busy guards: active generation blocks conversation archive and deletion with `ConversationBusy`, while allowing rename and pin operations.
41. Single-query `ConversationSummary` read projection: retrieves joined character/persona/preset metadata, applies canonical ordering (`is_pinned DESC, last_activity_at_ms DESC, created_at_ms DESC, id ASC`), and generates safe previews (excluding reasoning, tool data, and wire JSON; safely formatting image messages).
42. Flutter conversation management UI (`ConversationListPage`, `ArchivedConversationsPage`, and `ConversationRow`) with title-primary layout, pin badge, character subtitle, activity time formatting, context menu (pin, rename, archive, delete), and confirmation dialogs.
43. Local full-text search (`search_documents` SQLite FTS5 virtual table with `unicode61` tokenizer, parameterized LIKE for canonical Character name join).
44. Strict privacy search boundaries: Native Reasoning, Tagged Drafts, Tool Calls/Results, ProviderContinuation, Error details, secrets, uncompleted assistant generations, and presets/personas/prompts are strictly excluded from search index.
45. Transactional consistency: all index mutations (creation, rename, edit, truncate, regenerate, retry, delete) occur synchronously inside the same SQLite transaction as canonical message/conversation mutation.
46. Search is purely read-only: does not modify `last_activity_at_ms`, does not feed into Prompt, Model generation, or RAG.
47. Flutter local search interface (`LocalSearchPage`) with 300ms debounce, stale request generation protection, empty/loading/no-matches states, and direct navigation into conversation.
48. MCP creation/connection runs concurrently with chat and background generation under a shared Rust Core reservation. Repeated connection reuses the live service so pending remote requests survive. Destructive configuration changes/disconnects retain `ToolRuntimeMutationReservation` protection, and restore remains excluded while connections are in flight.
49. Terminal storage degradation guard: Failure during terminal SQLite generation persistence flags `GenerationState` as degraded (`storage_degraded`), rejecting future generation reservations until app restart to prevent state divergence.
50. Authoritative persisted tool mutation impact: Rust-owned SQLite query (`inspect_mutation_impact`) checks `tool_runs` joined with generations (`position >= target`) to determine whether downstream tools were executed; destructive actions (turn delete, edit/regenerate, conversation delete) abort if this inspection query fails.
51. Single-flight presentation delivery with retry: Flutter `GenerationPlatformBridge` implements single-flight FIFO presentation dispatch with `_isFlushing` lock, pending snapshot coalescing, epoch-based stale cancellation, and single retry on platform exception.
52. Composer draft preservation on failure: Send and regenerate drafts are captured in `_PendingSubmission` and restored to the composer on generation failure or pre-start errors.
53. Foreground service cleanup and stream error presentation clearing: `GenerationForegroundService.teardown(context)` directly cancels notification and stops service on `MainActivity` FlutterEngine teardown; generation stream errors explicitly invoke `clearPresentation` to prevent orphaned background FGS notifications.
54. Insecure HTTP validation and configuration: Rust Core enforces HTTPS endpoints by default for OpenAI-compatible providers and MCP servers, requiring explicit `allow_insecure_http` opt-in with security warnings in UI settings; cleartext security is enforced by Rust endpoint validation rather than the Android Manifest flag.
55. Cleaned legacy bridge API: Removed unused standalone `import_asset` API in favor of unified `sendMessage` asset ingestion.
56. Flutter Application Shell consolidation: Modular feature packages (`lib/app/`,
    `lib/chat/`, `lib/conversations/`, `lib/platform/`, `lib/rp/`, `lib/search/`,
    `lib/settings/`), shrinking `main.dart` from 2,216 lines to a 58-line bootstrap entry point.
57. Chat AppBar consolidation: Replaced cluttered multi-button actions with a clean title,
    optional Character context subtitle, and a single consolidated overflow menu (`Icons.more_vert`)
    providing access to `Conversation profile`, `Prompt preview`, `Export`, `Provider settings`,
    and `MCP tools`.
58. Message actions: Tapping text or the bubble reveals direct copy, edit/regenerate, and quote
    buttons below the bubble, with no reserved space while collapsed. Long-press on the bubble
    surface and the overflow button retain the full menu, including `Delete from here` and
    `Delete response` (tail assistant turn). Failed/interrupted/cancelled messages retain direct retry.
    `New chat from here` (`branchConversation`) copies the visible transcript up to that message,
    the conversation profile, chat/message helper variables, the chat worldbook binding, provider
    continuations and anchored Scene State snapshots into a new conversation in one transaction;
    inactive swipes, generation records, suggestions and the context summary stay with the source.
    Chat attachments and Moments single images expand to available width (up to 480dp height),
    preserving the full source and tap-to-view; Moments uses two columns for 2–4 images.
59. Prompt Engine V2: Heuristic Token Estimator (CJK 1:1, non-CJK 4:1 ceil division, 1024 flat image tokens)
    and deterministic budget truncation (`PromptBudgetSpec`, `BudgetedHistory`, `select_history_within_budget`,
    and structured `CoreErrorKind::PromptBudgetExceeded`).
60. Independent per-provider token budget persistence (`StoredProviderConfig.contextWindowTokens` &
    `responseReserveTokens` in `ProviderCredentialStore`), replayed on app startup and provider switch.
61. Explicit current user turn boundary tracking (`StartedGeneration.user_message_id`) across send, edit,
    and regenerate flows, ensuring current input is never purged by context history truncation.
62. Prompt Preset Layout schema (`prompt_preset_layout` table with `UNIQUE(preset_id, position)` and
    `UNIQUE(preset_id, entry_kind, entry_id)`) supporting arbitrary interleaved ordering of the 6 anchors
    (`system`, `character`, `persona`, `scenario`, `example_dialogue`, `chat_history`) and custom modules.
63. Custom Prompt Module V2 domain capabilities: Role (`System`, `User`, `Assistant`), Placement (`Relative`
    in layout vs `In-Chat` injection), In-Chat injection depth (`injection_depth`), and trigger words (`triggers`).
64. Transactional layout reordering and toggle operations with safe two-pass position reassignment avoiding
    SQLite unique constraint collisions, cascade layout deletion, and continuous renumbering.
65. Flutter Preset Editor redesign (`PromptPresetEditorPage`) using compact cards (title, badges, 1-line preview)
    in a `ReorderableListView` with dedicated dialog editing for long text (System Prompt, Scenario, Example Dialogue,
    and Custom Modules), avoiding screen-filling TextFields and preserving drag targets.
66. Design token system (`lib/theme/tokens/`): `KeTokens` ThemeExtension bundling color, spacing, radius,
    typography, motion, and size tokens, wired into `kevera_theme.dart` light/dark `ThemeData` with a
    brightness-based default token fallback and a `BuildContext.keTokens` accessor.
67. Floating surface material: `KeSurface` with 8 roles (`navigation`, `tabBar`, `composer`, `sheet`, `popover`,
    `contextMenu`, `shortInteractionControls`, `overlayClear`) resolving shape from tokens and filling with the
    opaque `floating` color token. The earlier Impeller Liquid Glass shader/`BackdropFilter` material was removed
    because per-surface backdrop readback cost too much GPU time over scrolling content.
68. UI kit primitives (`lib/ui_kit/`): tactile `KeButton` / `KeIconButton`, `KeCard`, `KeListGroup` / `KeListRow`,
    `KeSwitch`, `KeSegmentedControl`, `KeMenuButton`, and `KeAppBar`, all token-driven with 44dp minimum
    tap targets and covered by `test/ui_kit_test.dart`.
69. Chat surface refinement: `MessageBubble` with a collapsible reasoning drawer (`reasoning_drawer.dart`),
    `ToolRunCard` for durable tool run presentation, and a capsule-style `ChatComposer`.
70. Floating tab shell (`lib/shell/`): `KeveraShellPage` hosting a 4-tab `IndexedStack` (Chats, RP Library,
    Search, Settings) with `extendBody` edge-to-edge chrome and `KeTabBar` floating navigation (opaque `KeSurface`, solid-tint selection lens)
    (`test/ke_tab_bar_test.dart`).
71. `SettingsPage` rebuilt as a stateless shell tab body (Model Provider, MCP Tools, Archived Chats,
    Backup/Restore, About), and `ConversationRow` restyled on `KeListRow` tokens.
72. Swipe variant persistence: `messages.variant_group_id` / `variant_active` columns with
    visible-transcript filtering across message loading, conversation summaries, export, provider
    continuation loading, and search backfill; `generations` rebuilt with a `kind` column
    (normal / continue / impersonate) and nullable user/assistant message references.
73. Swipe semantics: regenerating a complete assistant reply archives it as an inactive variant and
    appends a new active variant after the group tail (causally truncating downstream messages);
    failed/interrupted targets keep delete-and-replace retry semantics; `select_variant` browses
    variants without truncation and truncation primitives heal headless variant groups (search
    visibility follows the active flag).
74. Continue generations: `prepare_continue_assistant_stage_a` attaches a `kind='continue'`
    generation to the visible conversation tail; completion appends text parts to the original
    message (search re-indexed), failures and startup/restore recovery leave the original text
    untouched.
75. Impersonate generations: headless `kind='impersonate'` rows (no message rows); the drafted
    user message streams into the composer draft via FRB events carrying no message id and is
    never persisted.
76. Core generation entries `continue_generation` / `impersonate_next_user_message` /
    `select_variant` with synthetic current-turn instructions flowing through the existing
    layout/trigger/budget pipeline; FRB surface `KeveraCore.continueGeneration` /
    `impersonateNextUserMessage` / `selectVariant` / `listSwipeGroups`.
77. Chat UI wiring: Continue action on the completed conversation tail, `i/n` variant switcher row
    on swipe-group bubbles, impersonate (draft-my-next-message) composer action with live draft
    streaming and cancellation.
78. Phase 18 Character-based Album:
    - Added `origin` column (`upload` vs `generated`) to `assets` table with backwards-compatible migration defaulting existing rows to `upload`.
    - Dedicated `message_attachments` index table with compound primary key `(message_id, attachment_id, part_kind)` and cascade deletion, replacing `LIKE '%attachment_id%'` GC scanning with exact indexed queries.
    - Soft-hiding support via `album_hidden_assets` table.
    - Albums only include generated assets; upload/origin UI and filter parameters are removed. Asset origin remains an internal storage property.
    - Independent `generated_image_metadata` stores `(asset_id, message_id, tool_call_id)`, full prompt, and a locally extracted title in the attachment-index transaction. Historical backfill runs atomically when the table is first created; ordinary writes maintain metadata without rescanning all image messages on reopen. Missing or ambiguous prompts remain absent; empty titles are localized by Flutter.
    - Prompt extraction prefers top-level `prompt`, otherwise a unique nested `prompt`; titles use the first short sentence, limited to 24 Unicode characters. Metadata stays outside `ContextProjection`; tool calls/results remain excluded from subsequent chat context. SQLite backups include metadata.
    - Structured `ToolResult::Success { output, attachments: Vec<ToolAttachment> }` materializing MCP `ContentBlock::Image` base64 into generated asset files and substituting summaries (`[generated image: <id>]`) to prevent prompt context bloat.
    - Deduplicated character album read projections (`album_buckets` and `album_photos`) ordering by earliest message appearance timestamp.
    - Backfill scanner `scan_unmaterialized_tool_images` idempotently materializing legacy base64 images into generated assets.
    - Android MediaStore platform bridge (`saveImageToGallery`) for direct gallery export.
    - Flutter Discover Gallery (相册) entry with character shelf cards, dedicated Favorites (我的收藏) bucket card, detail thumbnail grid with favorite badges, and a white fullscreen photo viewer with floating `KeSurface` controls, persisted title/time capsule, synchronized thumbnail filmstrip, pinch-zoom, and an information sheet showing the complete generation prompt.
    - Favorites subsystem: `album_favorite_assets` table tracking favorited assets with timestamps; `album_favorite_bucket` and `album_favorite_photos` queries; one-tap favorite toggling in the fullscreen viewer floating toolbar and long-press action menu.
79. Phase 19 Moments (朋友圈) Text Domain:
    - Dedicated SQLite tables: `moments`, `moment_reactions`, `moment_jobs`, `moment_job_steps`, `moment_settings` in `rust/src/moments/storage.rs`.
    - Second generation lane: Bypasses `GenerationSession` and single-generation lock, calling `Provider` directly via one-shot completion (`complete_once`).
    - Fixed step member invariant: Model output never triggers another model call; all job step members are fixed at enqueue time. The only chat-domain action is `outreach`, inserting 1 assistant message into SQLite and FTS5 without downstream scheduling.
    - Minimal self-contained prompt assembly: Characters post about their own life using only character definition (<=1200 chars) and recent 5 posts (<=1500 chars).
    - Durable background runner (`MomentRunner` in `rust/src/moments/queue.rs`) supporting 6 job kinds (`post`, `reactions`, `replies`, `banter`, `regenerate`, `outreach`), post-step precedence, step-level concurrency gating (1..6), failed-step retries, and automatic pruning >50 finished jobs. The runner wakes only on `notify_one` (enqueue, retry, step completion, backup restore) with no idle timer, and the jobs/feed pages refresh from the Moments revision stream rather than polling.
    - FRB API surface exposing 15 Moments methods on `KeveraCore`.
    - Flutter UI: `MomentFeedPage` with likes, threaded comments, inline reply composer, and pull-to-post; `MomentJobsPage` with step-level inspection; `MomentSettingsPage` for banter level, concurrency, and custom provider presets; `MomentComposeDialog` for user/character posts; Discover tab integration.
80. Phase 20 Moments Image Pipeline:
    - Rust-owned image-tool preset binds a concrete connected MCP server and tool, with validated JSON arguments using required `{{prompt}}` and optional typed `{{seed}}` placeholders.
    - Character post jobs call the bound image tool only after parsing the text response; image-tool failures are recorded as non-fatal step warnings while the text post still commits.
    - Generated MCP images (inline image blocks or `asset_url` / `image_url` in structured/JSON text results) and user-selected images enter the existing canonical `assets` store and are linked in position order through `moment_attachments`; post, attachment rows, and answered job state share one SQLite transaction. Repeated URLs download once, and failed/cancelled downloads leave no partial assets.
    - Tool execution is source-scoped so a saved server/tool binding cannot silently dispatch to another MCP server.
    - Flutter supports up to 9 images on user Moments, renders 1/4/9-style grids, opens a swipe/zoom viewer, and exports the current image through the existing Android MediaStore bridge.
81. Phase 21 Multi-Provider & Multi-MCP Server Architecture:
    - Multi-provider profile persistence: `provider_profiles` SQLite table with position ordering, display name, kind (`openai_compatible` or `gemini`), base URL, model, cleartext HTTP allowance, and token budgets (`context_window_tokens`, `response_reserve_tokens`).
    - Active profile management: active provider profile pointer stored in `business_settings` (`active_provider_profile_id`). Clearing the provider selection clears the pointer and leaves generation unavailable until a profile is activated. Deletion of the active profile is rejected with `CoreError::invalid_input`. Prompt budgets are updated atomically on profile activation.
    - Secure credential separation: API keys never enter SQLite, stored exclusively in platform secure storage under `profile.<id>.api_key`. One-way idempotent migration (`ProviderProfileCredentialStore.migrateLegacyCredentialsIfPresent`) migrates legacy single-slot credentials.
    - Multi-server MCP manager: `mcp_servers` SQLite table replacing legacy single-slot `mcp_config`. `McpManager` orchestrates concurrent sessions in position order with full connection failure isolation.
    - Incremental tool registration & collision rejection: connected MCP tools register dynamically; name conflicts reject only the colliding server's toolset with `Duplicate tool name: <name>` without corrupting healthy tools.
    - Ephemeral MCP connection lifecycle: connection states, tool counts, and errors are in-memory; reconnection is manual-only (no startup auto-reconnect).
    - Purged hardcoded private gateway endpoints across the entire codebase and documentation.
    - Flutter UI: `ProviderProfilesPage`, `ProviderProfileEditPage`, `McpServersPage`, `McpServerEditPage`, and rewired navigation in `SettingsPage` and `ChatPage`. Deleted obsolete single-slot dialogs.
82. Phase 22 Provider Capability Enhancements (Reasoning Effort / Gemini Custom URL / OpenAI Responses API):
    - Reasoning effort domain & clamping: canonical 8-level effort (`off | auto | minimal | low | medium | high | xhigh | max`), ladder `minimal < low < medium < high < xhigh < max`, upward-then-downward clamping for partial support.
    - Model family normalization: OpenAI chat/completions sends wire `reasoning_effort` with model family adaptations (DeepSeek, Mimo, Kimi, Grok, GPT-5/o-series); Gemini Interactions sends `generation_config.thinking_level: minimal|low|medium|high`.
    - Gemini custom base URL: custom `http`/`https` endpoint resolution to `{base}/v1beta/interactions` with `allow_insecure_http` enforcement.
    - OpenAI Responses API adapter: full `/v1/responses` provider implementation with SSE event parser (`output_item.added`, `text.delta`, `reasoning.delta`, `function_call_arguments.delta`, `output_item.done`, `completed`, `incomplete`, `failed`) and DashScope path rewriting.
    - Storage & API: `reasoning_effort` and `use_responses_api` columns added to `provider_profiles`, exposed through FRB in `ProviderProfileView`/`ProviderProfileInput`.
    - Flutter UI: Reasoning effort dropdown, custom Gemini base URL field, and Responses API switch in `ProviderProfileEditPage`.
83. Phase 23 Display Settings Foundation and Color Mode:
    - Rust-owned `DisplaySettings` persisted as structured JSON in `business_settings` under `ui.display`, with defaults for the complete Phase 23–24 settings schema.
    - Thin FRB methods expose display settings reads and writes without creating a second Flutter business-state source.
    - `DisplaySettingsController` loads at startup, applies optimistic serialized writes with rollback on failure, and drives `ThemeMode.system`, light, or dark immediately.
    - Flutter adds the Display & Appearance settings entry and token-driven display settings page.
84. Phase 24 Rendering Settings:
    - `DisplaySettingsScope` projects the controller snapshot through the Flutter tree and rebuilds rendering consumers on changes.
    - Independent Markdown switches control user, assistant/live, and reasoning text rendering.
    - Long code blocks support a configurable 1–200 line collapse threshold, expansion, and full-content copy; code wrapping switches between soft wrap and horizontal scrolling.
    - Controller, settings UI, message rendering, reasoning, and code-block behavior are covered by focused Flutter tests.
85. Phase 25 Scene State Feature Module V1:
    - Rust owns the canonical domain in `rust/src/scene_state/`: environment fields, per-character runtime descriptors and held items, bounded custom variables (`string`, `bool`, `integer`, `number`), model-edit locks, and a five-dimensional affect model. Affect values use `valence` -100..100 and `arousal` / `stress` / `control` / `openness` 0..100; model writes are bounded deltas rather than absolute replacements.
    - The built-in `update_scene_state` tool accepts validated `set`, `remove`, and `affect_delta` operations. Its per-generation schema exposes the bound character's real ID, and the reducer rejects unknown characters/paths, wrong types, oversized strings/patches/collections, invalid variables, and locked fields without granting access to other domain objects.
    - `GenerationSession` owns `base_scene_state` and an in-memory pending copy. A successful terminal write stores the assistant result and full Scene State snapshot in one SQLite transaction; cancellation, provider/tool failure, crash recovery, or an injected terminal-write failure cannot make pending mutations durable.
    - `scene_state_snapshots` stores one full snapshot per assistant message variant (plus an optional root snapshot), with conversation/message foreign keys, a causal `parent_snapshot_id`, and revisions for manual edits and Continue. Existing databases create the table through the normal idempotent migration path, and full backup/restore includes it through the SQLite backup.
    - Active state is derived from the current visible completed branch, not from a mutable conversation pointer. Swipe changes select the matching variant snapshot; Regenerate/Retry starts from the parent turn; Continue updates the current anchor snapshot; failed/cancelled/generating tails are skipped; delete/truncate cascades restore the nearest surviving ancestor; the same selection is reconstructed after reopen.
    - Prompt integration remains inside the existing layout, inspection, and token-budget pipeline. The injected `Current Scene State` block is compact text with deterministic affect wording; Inspector identifies the snapshot and anchor variant, shows the injected content, and reports an estimated token count.
    - Flutter provides a chat-header entry, `SceneStatePage` for environment/character/affect/variable viewing and manual editing, per-field model locks using real character IDs, `SceneStateDiffSheet`, assistant change badges, and settings for enable/model updates/prompt injection/change display. Flutter submits complete typed edits but does not derive branch state.
    - Verified coverage includes reducer validation and limits, malformed tool-call atomicity, successful/failed/cancelled generation, transaction rollback, next-turn prompt projection, Swipe A/B, Retry, Continue and cancelled Continue, delete-to-ancestor, restart recovery, feature-disabled behavior, FRB typed-variable fidelity, Flutter edit/lock behavior, and backup/restore/reopen.
    - Explicit V1 non-goals: affect baseline/decay or momentum, relationship scores, richer diff visualization, scene-state-aware image generation, World Book/Memory/RAG, and a generic state scripting or permission system.
86. Diagnostics logging:
    - Rust-owned bounded JSONL storage records application diagnostics, structured provider request metadata, and opt-in canonical context snapshots without introducing a Flutter business-state copy.
    - One `LoggedProvider` wrapper covers OpenAI-compatible, OpenAI Responses, Gemini Interactions, and the independent Moments provider lane. Tool continuations remain separate request attempts with duration, terminal outcome, request shape, and usage.
    - Context logging is off by default because it contains private prompt text. Request logs omit response chunks and wire payloads; image bytes/base64 and opaque continuation payloads never enter logs, while secret-shaped JSON fields and known key prefixes are redacted.
    - The Settings diagnostics entry opens a three-category viewer with full visible-detail copy, per-category raw JSONL export through the existing SAF bridge, confirmed clearing, capture switches, seven-day retention, and a 50 MB default cap. Logs remain outside SQLite, assets, and full backups.
    - Diagnostic hardening removes detail-body truncation, adds cursor paging beyond the former 300-row view, preserves request start records and redacted debug causes, serializes export with writes, and surfaces damaged records/write failures. Application errors use release-safe exception/stack formatting, a common FRB error handler, Rust background-error/tracing/panic capture, and an Android crash/bootstrap recovery journal. The bootstrap failure screen can export its diagnostics before Core opens. See the diagnostics section of `docs/architecture.md` for privacy and OS-capture limits.

### Subsequent mainline hardening

- Production generation requires an activated provider profile; deterministic
  mock generation exists only in Rust unit tests. OpenAI Chat Completions,
  OpenAI Responses, and Gemini Interactions share the canonical session/tool path.
- Backup creation sanitizes legacy credentials and URL secrets in the copied
  SQLite database without changing live settings. Restore clears the active
  provider selection and recovers interrupted generations/tool runs before use;
  included endpoint-bound API keys are then written back to Android secure storage.
  Local backups are unencrypted and exclude custom request headers; old backups
  without keys leave existing keys unchanged. Backup and restore display a busy
  progress bar through preparation, saving, and restoration.
- Transcript loading uses one ordered message/parts join, retaining empty
  placeholders and active-variant filtering. Shared SSE framing supports LF,
  CR, split CRLF, an initial BOM, and fragmented UTF-8; newline scanning skips
  bytes already examined on the previous push while retaining size limits.
- These changes preserve the Rust/Flutter/Kotlin ownership boundary. The current
  implementation is described in [architecture.md](architecture.md).

## Acceptance

The milestone is accepted when:

- the Android 17 app builds with `compileSdk = 37`;
- Flutter initializes the Rust library and opens the core;
- conversations and completed messages survive reopening the core;
- Rust unit tests use test-only mock text/reasoning deltas through canonical generation events;
- multimodal vision requests serialize cleanly without storing base64 in SQLite or leaking into logs;
- cancellation and provider failure reach stable terminal states;
- Rust storage/session tests, Flutter analysis/tests, Android Kotlin unit tests, and an Android debug build pass;
- `DisplayFrameRateController` attaches to `FlutterSurfaceView` via `onFlutterSurfaceViewCreated` without view-tree traversal or reflection;
- ARR capability and suggested high frame rate are queried dynamically without hardcoding 120 Hz;
- fallback mode selection strictly preserves physical resolution;
- `Surface.setFrameRate` applies `CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS`: adaptive mode requests high refresh only during scrolling, dragging and transitions, releasing to `0f` after 300 ms idle or immediately on pause, power saver or MODERATE thermal throttling; balanced mode leaves refresh choice to Android;
- Flutter sends aggregate motion changes to Kotlin; streaming text alone does not request high refresh. Chat text/reasoning batches are limited to about 30 updates/s, aligned to vsync, with control/terminal events flushed on the next frame;
- `GenerationPresentationProjector` derives presentation snapshots from `GenerationEvent` and deduplicates consecutive reasoning/text deltas;
- `GenerationForegroundService` declares `dataSync` type with standard permissions (`FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`, `POST_NOTIFICATIONS`);
- user-initiated send starts FGS immediately while foreground; background execution continues when switching to Home;
- at most one active generation per conversation is enforced by Rust Core prior to Stage A DB writes;
- RP entities are cleanly separated into Character, Persona, and PromptPreset without a monolithic schema;
- deleting Character/Persona nulls conversation bindings without deleting conversations; deleting a Preset rebinds to Default;
- Default Prompt Preset cannot be deleted and is protected by a partial unique index;
- duplicating a preset deep-copies its modules with new identities;
- active generations are isolated against entity edits, and active conversations reject profile switching or deletion with `ConversationBusy`;
- conversation metadata (`is_pinned`, `is_archived`, `last_activity_at_ms`) is Rust-owned and persisted in SQLite;
- conversation summaries project title, character/persona names, activity time, and clean previews without reasoning;
- main conversation list sorts pinned items first, then by activity descending, with stable tie-breaking;
- archiving clears pin, unarchiving keeps pin cleared, and archived conversations are filtered from main list;
- active generation blocks archive and delete with `ConversationBusy`, but permits rename and pin;
- no legacy Kevera backend code, branching conversation trees, DAGs, or secondary Flutter domain models exist; swipe variants preserve one strictly linear visible transcript;
- full-text search accurately matches conversation titles, bound character names, user messages, and completed assistant messages;
- private reasoning, tools, drafts, errors, presets, and uncompleted generations remain completely unsearchable;
- conversational mutations (edit, regenerate, retry, truncate, delete) maintain synchronous search index consistency;
- active generation strictly blocks MCP tool runtime mutation and vice-versa with `RuntimeBusy`;
- terminal generation SQLite write failures place Core into degraded state rejecting future sessions until restart;
- destructive mutations and deletions query persisted tool activity and abort if the verification query fails;
- presentation updates to Android FGS follow single-flight dispatch with retry, and stream errors clear active FGS notifications;
- provider and MCP endpoints reject unencrypted HTTP unless explicitly opted into via configuration;
- Flutter application shell is organized into modular feature packages without monolithic files;
- Chat AppBar uses a single consolidated overflow menu with character context subtitle;
- Chat message mutations use bottom sheet context menus while preserving direct Retry buttons;
- SillyTavern CCv3 character cards (JSON and PNG) import and export with full raw payload preservation (Strategy B restricted);
- PNG cards prioritize `ccv3` over `chara` chunk on import and dual-write both chunks on export;
- Character greetings domain extension (`first_message`, `alternate_greetings`) is persisted in SQLite and synchronized on export;
- Unknown card fields, extensions, and metadata round-trip verbatim without leaking private runtime state (`chat`, `avatar`, `fav`);
- Token budget estimator accounts for canonical messages, tool definitions, and tool-result images (1024 tokens per image); estimates are heuristic, not provider-token upper bounds;
- History truncation reserves budget for prompt blocks, the current turn, control instructions, and selected tools; each tool continuation is rechecked before dispatch and fails explicitly if over budget;
- Prompt preset layout combines anchors and custom modules; in-chat depths count only retained chat messages, including draft/current input, so previews and sends have the same positions;
- Prompt block contents are sent without automatically added titles; display names remain metadata and user-authored formatting is preserved;
- Custom modules match keywords against real user text captured before history truncation, excluding image metadata and synthetic control instructions;
- Flutter Prompt Preset Editor provides smooth drag-and-drop reordering with compact card views and dialog-based editing.
- Moments image-tool configuration binds a specific MCP server/tool and rejects argument templates without `{{prompt}}`;
- character post image failure never rolls back an otherwise valid text post and remains inspectable as a step warning;
- generated and uploaded Moment images use canonical managed assets, preserve attachment order, and survive feed reload/backup;
- user Moments accept text, images, or both with a maximum of 9 images, and feed images can be viewed, zoomed, swiped, and saved to the Android gallery.

Phase 16 (design-system UI refresh) additionally requires:
- `KeTokens` is the single styling authority: migrated surfaces consume tokens (directly or via ui_kit) instead of hardcoded per-widget palettes;
- `KeSurface` roles are the only sanctioned floating materials; floating surfaces are opaque and must not use `BackdropFilter`;
- `KeTabBar` floats above `extendBody` content, respects safe-area insets, and keeps 44dp minimum tap targets;
- migrated pages keep their existing `flutter_rust_bridge` read/write paths — the migration restyles widgets only and introduces no new state source;
- `flutter analyze` and `flutter test` remain green across the migration.

### Unified application controls (2026-09-08)

All application-owned editors, selectors, action menus and confirmation dialogs
use the existing Paper & Wine design with opaque `KeSurface` floating surfaces. `KeTokens` also supplies the
Material text theme (body 15, secondary 13, navigation 17), list minimum height 52
and minimum control hit area 44. Typography tokens retain the bundled font family
and CJK fallback even when a control establishes its own default text style.

`KeTextField` places a fixed label above a filled Flutter editor. `KeSelect` is
controlled by the caller: up to six options use an anchored checked menu; larger
sets use a searchable sheet. A selected item with a null value remains distinct
from dismissing the sheet. `KeMenuButton`, `KeDialog` and `showKeSheet` share the
existing `KeSurface` roles; modal bodies keep keyboard avoidance and scroll constraints.
Multi-selection continues
to apply only on confirmation. System font scaling remains enabled. The remaining
Material cards, list tiles, chips, checkboxes, sliders, expansion tiles and progress
indicators have also been replaced by shared Ke components. Cupertino owns the
switch/checkbox/slider/activity primitives and Flutter Expansible owns disclosure animation.
Pull-to-refresh retains Flutter's no-spinner gesture lifecycle and displays the shared
activity indicator; determinate meters use `KeProgressBar`.
The unused old context-menu implementation and unconsumed Material themes were
removed. All action and icon buttons now use `KeButton` / `KeIconButton`, including
menu triggers and the chat scroll action. Their shared spring interaction supports
keyboard activation, a visible focus ring and disabled semantics; the old Material
button and floating-action themes are deleted. Model and RP context quick-switch
rows use checkmarks and selected semantics rather than hand-drawn Android radio
circles. List rows, cards and inline actions share `KePressable`, including long
presses; the old Ink widgets and their redundant Material paint layers are removed.
Segmented controls grow with text scale and provide at least 44 pixels per target,
keyboard activation and selected semantics. Disabled switches and selectable pills
have explicit feedback. Provider avatars use an owned surface.
`showKeNotice` submits localized text through `kevera/platform/toast` to Android's
standard `Toast.makeText`. Android/HyperOS owns appearance, queuing and timing;
each notice is submitted without cancelling earlier ones. Durations up to two
seconds select SHORT, otherwise LONG (including the four-second default); these
are system duration categories, not exact timers. Text is passed unchanged and
may be limited to two lines by the system. Submission success does not guarantee
display. Bridge failures are logged without notice text, with no in-app fallback.
Text editing and selectable content use `KeSelectionToolbar` with Cupertino handles,
Flutter-owned clipboard actions and the shared floating surface. Tooltips use the same
tokens. MaterialApp, Scaffold, Theme, text editing and route/menu mechanics remain
framework foundations, not alternate application presentations.

Editors and selectable content explicitly share the Cupertino magnifier, including
on Android, so Flutter cannot reintroduce the Material loupe through its defaults.
Status indicators, favorites, Prompt badges and provider avatars use semantic color
tokens. The warning token adapts task/log warnings and history truncation banners
to both light and dark themes.

Markdown prose uses a shared selection region with Cupertino handles and floating
clipboard actions; links explicitly use the theme's accent instead of the dependency's
default Material blue. Task markers use token-styled circles and the existing check glyph. Sortable lists keep
their owned card appearance while dragging, without a default Material elevation
wrapper. Application scrolling disables the Android Material overscroll stretch.
Menu item geometry and icon styling are explicitly supplied by the shared tokens.
Overflowing menus also inherit token-colored, rounded scrollbars from the shared
theme, including the scrollbars created internally by Flutter's `MenuAnchor`.

This changes Flutter presentation only, including secondary settings, RP/Prompt,
Scene State, Moments, search/logging and residual overlays on the reference pages.
Rust/FRB, persistence and Android system-owned pickers/permissions are unchanged.
Target HyperOS visual and scrolling acceptance still requires a connected device;
widget screenshots do not prove on-device rendering or scrolling performance.

Phase 17 (generation interactions) additionally requires:
- regenerating a complete assistant reply archives the old text as an inactive swipe variant (durable, restorable) instead of deleting it;
- browsing variants switches visibility only — no truncation, no message row count change, search visibility follows the active flag;
- new swipe generations truncate downstream messages (causal consistency with every other mutation);
- continue appends text to the tail message on success and rolls back to the untouched original on failure or interrupted recovery;
- impersonate drafts never persist message rows (headless generations) and stream into the composer draft only;
- synthetic continue/impersonate instructions are appended separately and counted in the budget, but never participate in keyword matching or authored-chat depth counting;
- startup and backup-restore recovery handle all three generation kinds without clobbering continue target text;
- swipe browsing and mutations are blocked while a generation is active (`ConversationBusy`).

Phase 23–24 display and rendering settings additionally require:
- display settings persist in Rust-owned storage and survive Core reopen;
- system, light, and dark modes apply immediately through the single app-level controller;
- failed writes roll back optimistic UI state without allowing older writes to clobber newer settings;
- Markdown switches independently control user, assistant/live, and reasoning rendering;
- code-block collapse thresholds are clamped to 1–200, expansion preserves full-copy behavior, and wrapping restores horizontal scrolling when disabled.

Emulator/build success is not HyperOS 4 device acceptance. HyperOS-specific
features remain outside this milestone until they are implemented and verified
on the target device.

### Generation lifecycle decoupling (2026-09-07)

Chat generation now belongs to the Rust Core lifetime rather than `ChatPage`.
Start commands return IDs; revisioned snapshot/event subscriptions restore live content
on reentry and can be closed without stopping generation. The application-level chat
monitor keeps Android presentation and automatic Scene State/suggestions/title execution
independent of navigation. Only explicit page/notification Stop actions request cancellation;
Core shutdown and existing interrupted recovery retain their process-lifetime semantics.
Impersonation drafts survive page changes in Rust memory and are claimed without replacing
user edits. This changes no SQLite schema, provider protocol or Android notification payload.

Validation for this change: shared-worktree Rust tests passed (463 passed, 3 ignored),
`cargo fmt --all -- --check` and clippy with `-D warnings` passed. A temporary copy of
`c5500ca0f48c9739de9acfb0fc75bed7036d8092` with only this lifecycle change and freshly
generated FRB bindings passed Flutter analyze and all 238 Flutter tests. The shared
worktree's Flutter gate is separately blocked by concurrent logging API edits
(`appendApplicationLog` return type and `listLogEntries` pagination); those edits were
preserved. Dart formatting and `git diff --check` passed. No ADB device was connected,
so these results do not claim HyperOS device/FGS acceptance.


### Validation record scope

The records below are historical results from their stated phases or revisions,
not a full regression result for the documentation baseline above. The
2026-09-05 documentation refresh checked source consistency and the Markdown diff;
it did not claim a new app build, test-suite run, or target-device acceptance.
For code changes, run `tool/check.sh`: it fails on stale generated files (FRB
bindings, gen-l10n output, Tavern bundle), then runs the Rust, Dart and Tavern
Web gates. Android/platform changes use `tool/check.sh --android`, which adds
the Kotlin unit tests and a debug APK build.
These automated gates run without private samples or live provider credentials.

Ignored tests are separate manual entrypoints, not part of a passing default suite:

- Sample round trips require explicitly supplied local files via
  `KEVERA_TAVERN_PRESET`, `KEVERA_ST_SAMPLE`, or `KEVERA_ST_CARD_SAMPLE`.
  Synthetic input checks the test path only; it does not establish real-sample acceptance.
- The live Gemini Interactions test requires `KEVERA_GEMINI_TEST_BASE_URL`,
  `KEVERA_GEMINI_TEST_API_KEY`, and `KEVERA_GEMINI_TEST_MODEL`.
- `benchmark_load_messages` and `benchmark_fragmented_sse_line` are manual
  release-mode measurements, run by name with `--release -- --ignored --nocapture`.
- `write_tavern_android_fixture` creates synthetic emulator data in a new directory
  supplied through `KEVERA_TAVERN_FIXTURE_DIR`; creating it does not verify device behavior.

Run only the intended ignored test by name with `-- --ignored`, supplying its input
explicitly. Report automated, manual sample, endpoint, performance, emulator, and
HyperOS device results separately and retain their tested revision identities.

2026-09-07 non-destructive context summaries (working tree based on `main@4f03b54`):
Core now attempts budget-triggered relay summarization inside the existing generation
session. The feature is off by default under Model settings; its model/prompt use
existing task settings. Summary input contains only the newly covered projected
prefix and a valid previous summary, with sequential batches constrained by the
summary model's budget. Three recent complete turns, the current turn, images and
continuation targets are protected. Persisted summaries bind ordered message
identity/content; transactional commit and read-time validation reject stale
coverage without editing or deleting transcript messages. Inspector shows summary
content/coverage/fingerprint and labels the pre-summary fallback preview. Failure
reports a localized nonterminal warning and retains the original budget policy;
cancellation and the 120-second summary timeout do not leave partial summaries.
See [architecture.md](architecture.md#non-destructive-context-summaries).

Review fixes release the Core owner before summary network waits, keep summary
warnings out of generation error snapshots, show the warning during impersonation,
and reuse one UTF-8 boundary index across relay batches.

Final validation after review: Rust full suite **491 passed, 3 ignored**, including
13 new summary regressions; Cargo fmt and Clippy (all targets/features, warnings
as errors) passed. Flutter full suite **254 passed**, including settings/Inspector,
chat/impersonation warnings and localization hardcoding contracts; Dart format and
Flutter analyze passed. `flutter gen-l10n` completed; the feature includes regenerated
FRB bindings. No new dependency or second runtime
was introduced. This records deterministic Core/widget validation, not live-model
summary quality, an APK delivery or HyperOS device acceptance.

2026-09-07 prompt assembly fixes: removed automatic block titles, aligned draft/send placement,
made injection depths independent, isolated control instructions from keyword triggers,
and included tools in initial and continuation budget checks. Rust: 454 passed, 3 ignored;
fmt and Clippy passed. Prompt preview/settings Flutter tests: 4 passed. Details and
scope are recorded in [the prompt manager audit, §21](sillytavern_prompt_manager_audit.md#21-keveranext-复核与修复2026-09-07).

Historical Phase 15 validation:
- Rust regression gates: `cargo fmt --check`, `cargo test -p kevera_core`, `cargo clippy -p kevera_core --all-targets --all-features -- -D warnings` (225 passed, 0 failed, 1 ignored);
- Flutter regression gates: `dart format --output=none --set-exit-if-changed lib/ test/`, `flutter analyze lib test`, `flutter test` (67 widget/unit tests passed);
- Character Card Interop suite & Prompt Engine V2 suite (heuristic token estimation, budget truncation, layout migration, module CRUD, in-chat injection, trigger matching, and Flutter compact editor tests).

Phase 16 foundation delivery record (historical migration inventory):
- Rust Core is untouched by Phase 16; the Phase 15 Rust gates above record that baseline only.
- Completed and committed: design tokens, Impeller liquid glass filter & surface (removed 2026-10-04 in favour of opaque `KeSurface`), ui_kit primitives,
  chat bubble / reasoning drawer / tool run card / composer refinement, conversation row refinement,
  settings tab body, and the 4-tab floating shell (`KeveraShellPage` + `KeTabBar`).
- Flutter gate status on the foundation commits: `flutter analyze lib test` — no issues; `flutter test` — 74 tests
  passed (67 Phase 15 baseline + ui_kit primitives + KeTabBar selection), re-run per migration task
  (see `docs/plans/2026-09-03-phase16-liquid-glass-ui.md`).
- Migration scope recorded at the foundation delivery (not a fresh page-by-page audit): `lib/rp/` (library, editors, preset editor, prompt preview, profile dialog),
  `lib/search/local_search_page.dart`, `lib/conversations/archived_conversations_page.dart` and
  conversation dialogs, `lib/settings/` provider/MCP dialogs, `lib/conversations/backup_restore_dialogs.dart`,
  and `lib/chat/conversation_export_dialog.dart`.
- Real-device floating-surface / ARR validation on HyperOS 4 remains pending (see below).

HyperOS 4 real-device validation remains pending until a physical HyperOS 4 device is connected via ADB.

Phase 17 validation record (now merged into `main`):
- Rust regression gates: `cargo fmt --check`, `cargo test -p kevera_core` (251 passed, 0 failed, 1 ignored),
  `cargo clippy -p kevera_core --all-targets --all-features -- -D warnings` — all green after FRB codegen regeneration;
- Flutter regression gates: `dart format --output=none --set-exit-if-changed lib/ test/`, `flutter analyze lib test`
  (no issues), `flutter test` (75 tests passed);
- Phase 17 suites: 9 storage tests (variant archiving, browsing, causal truncation, failure replacement,
  healing, continue append/rollback/guards/recovery, headless impersonate) + 3 core integration tests
  (mock-provider continue append, headless draft streaming, variant switching with busy guard);
- Provider scope confirmed: OpenAI-compatible (both endpoint shapes) and Gemini Interactions (v1beta family)
  are the primary adapters; Anthropic remains a reserved `Provider` trait extension point, not implemented.

Historical post-Phase 17 cumulative regression validation (2026-09-04, branch `main`,
base revision `6272f90d60ab5c846423db0bdb7d0a08d2d24e90`, including the formatter-only
working-tree corrections recorded below):
- Rust full gate: `(cd rust && cargo fmt --all -- --check)` passed;
  `(cd rust && cargo test)` passed with 314 passed, 0 failed, and 1 ignored out of 315 tests
  (the ignored test requires an explicitly configured external Gemini Interactions endpoint);
  `(cd rust && cargo clippy --all-targets --all-features -- -D warnings)` passed with no warnings.
- Flutter full gate: `dart format --output=none --set-exit-if-changed lib/ test/` passed across 105 files;
  `flutter analyze` passed with no issues; `flutter test` passed all 126 tests.
- The first Dart format check found 7 unformatted files. They were changed only by `dart format`, then the
  format check, analyzer, and full Flutter test suite were rerun successfully.
- This historical cumulative gate covers the implemented Phase 18,
  Phase 19, and Phase 21–24 code paths. Phase 20 was implemented on
  `codex/moments` afterward and has since been merged into `main`.

Phase 20 validation (2026-09-04, branch `codex/moments`,
base revision `7daf9efa996312ddd1ad3714e98789f08a27653d`):
- Rust full gate: `(cd rust && cargo fmt --all -- --check)` passed;
  `(cd rust && cargo test -p kevera_core)` passed with 346 passed, 0 failed,
  and 1 ignored external-endpoint test; `(cd rust && cargo clippy --all-targets
  --all-features -- -D warnings)` passed with no warnings.
- Flutter full gate: `dart format --output=none --set-exit-if-changed lib/ test/`
  passed across 105 files; `flutter analyze` passed with no issues; `flutter test`
  passed all 126 tests.
- Android debug build passed at `build/app/outputs/flutter-apk/app-debug.apk`.
- MCP image generation and gallery export still require acceptance with a real
  configured MCP image server and the target HyperOS 4 device.

## 外部项目参考策略

Kevera 的 Rust Core 由 Kevera 自己设计和实现。外部开源项目只作为：

- 协议事实参考；
- 已知 edge case 参考；
- bug 排查参考；
- Provider API 行为参考；
- Rust/Android 实现经验参考。

外部项目不是 Kevera 的架构来源。

当前主要参考项目：

### ZeroAI

官方仓库：<https://github.com/Natfii/ZeroAI>

ZeroAI 是 Kotlin + Rust 的 Android AI Agent App。遇到具体的 Android/Rust
Core 集成问题时，可以定向参考。

ZeroAI 根仓库使用自定义许可证，不应默认将其所有代码视为标准 MIT。
`app/`、Android glue 和 FFI glue 默认只读参考，不直接复制。未来确实需要
移植具体代码时，必须先检查该文件实际许可证来源。

### ZeroClaw

官方仓库：<https://github.com/zeroclaw-labs/zeroclaw>

ZeroClaw 是 Rust AI Agent runtime。遇到具体的 Provider、streaming、tool、
MCP、error handling 问题时，可以定向参考。

ZeroClaw 当前采用 MIT / Apache-2.0 双许可。即使许可证允许，也只能借鉴
协议事实和 edge case，不继承它的架构。

### 核心原则

默认自己实现。只有 Kevera 遇到已经明确的问题，才去外部项目寻找该问题
的成熟处理方式：

```text
Kevera 遇到具体问题
        ↓
先定位问题和正确边界
        ↓
如果实现存在不确定性
        ↓
定向搜索 ZeroAI / ZeroClaw 对应模块
        ↓
理解它解决的具体问题
        ↓
提取协议事实 / edge case / 算法经验
        ↓
按照 Kevera 自己的架构重新实现
```

禁止先浏览外部 Core，再照着它设计 Kevera。

### 不主动同步外部架构

不要周期性查看 ZeroAI 或 ZeroClaw 新增了什么并搬入 Kevera，也不要因为
外部项目存在某个 abstraction，就主动在 Kevera 增加对应 abstraction。
例如 `Channel`、`Memory`、`Observer`、`RuntimeAdapter`、`Sandbox`、
`Peripheral`、`Agent Runtime`、`Gateway`、`Plugin Runtime` 并不代表
Kevera 需要这些结构。只有 Kevera 出现真实需求后才考虑。

### 可以重点参考的内容

遇到实际问题时，允许优先定向参考：

- Provider wire protocol：OpenAI、OpenAI-compatible、Gemini、Anthropic、
  OpenRouter 及未来其他 Provider 的 request serialization、response parsing、
  SSE、reasoning、usage、tool call、finish reason 和 Provider quirks；
- Streaming edge cases：TCP chunk 与 SSE event 边界不一致、UTF-8 跨 chunk、
  malformed SSE、`[DONE]`、JSON partial data、connection interruption、
  reasoning delta 和 tool argument incremental streaming；
- Error handling：HTTP 401、403、408、429、`Retry-After`、quota exhaustion、
  context window exceeded、Provider structured error 和 retry/backoff。优先提取
  实际 API 行为，不简单复制字符串 heuristic；
- Tool / MCP：Tool definition、JSON Schema、invocation、structured ToolResult、
  MCP lifecycle、tool continuation、cancellation 和 failure semantics。

Tool Runtime ownership 仍由 Kevera 自己定义。

### 明确禁止直接继承的内容

不要从 ZeroAI 或 ZeroClaw 引入第二套 Message model、Conversation model、
Generation model、Agent runtime、Storage model 或 Provider-facing domain model。
Kevera 当前自己的 `Conversation`、`Message` / `MessagePart`、
`GenerationSession`、`GenerationEvent` 和 Rust-owned SQLite 继续作为
authoritative domain。如果外部代码要求改变这些基本 ownership 才能接入，
默认不采用该代码。

Provider 边界必须继续保持：

```text
Kevera Domain
      ↓
CanonicalGenerationRequest
      ↓
Provider Adapter
      ↓
Provider-specific wire DTO
```

外部项目中的 `ChatMessage`、`ConversationMessage`、`ChatResponse`、
`StreamChunk` 等类型只能作为理解参考，不得直接变成 Kevera domain object。

### 外部代码复制规则

第一选择是理解实现后，按照 Kevera 架构重新写。只有某段代码同时满足通用、
独立、已经过大量 edge-case 验证，并且直接复制明显优于重新实现时，才允许
考虑实际移植。

移植前必须：

1. 检查该具体文件的 license 来源；
2. 确认 copyright / attribution；
3. 确认没有把外部 architecture dependency 一起带入；
4. 保留必要 license notice；
5. 添加测试证明符合 Kevera contract。

不要仅因为仓库公开就复制代码。

### 参考仓库不是依赖

ZeroAI 和 ZeroClaw 只是在 Kevera Git worktree 外部保存的只读开发参考源码，
不是 Kevera 的上游、依赖或架构模板。它们不得：

- 加入 Kevera Cargo workspace；
- 加入 Flutter dependencies；
- 成为 Git submodule、git dependency 或 path dependency；
- 被 Kevera build script 自动读取；
- 被打进 APK；
- 被 CI 当作构建输入。

Kevera 必须在参考目录不存在时仍能正常 build、test 和 run。参考仓库不自动
更新；需要时由人工决定是否拉取，以保留问题排查时的 revision identity。
参考 clone 保持 upstream clean，不在其中修改、提交、写笔记或加入
Kevera-specific 配置。实验性修改应使用单独的临时 worktree。

The built-in Tavern Helper raw-input path evaluates classic macros and prompt
regexes with shared source in Gecko and bounded Core-owned QuickJS-NG. Stateful
input macros are immediately visible in the existing Web projection; Core checks
the result and atomically commits global/chat effects before generation. API 37
acceptance confirmed single application of a non-idempotent regex, persistence of
input effects after failure/cancellation, and canonical message-data recovery
after restart. Assistant text requests now run ordered GENERATE_AFTER_DATA hooks
with real JSON/YAML and custom macro-like callbacks, followed by Core validation.
API 37 verified async waiting, cancellation, navigation cleanup and restart.
Explicit raw chat_history now uses canonical active variants, depth-aware prompt
regexes, classic macros and imported character depth notes. API 37
verified the canonical history request order, unchanged message count, original
message-data update and restart recovery. The existing Core token estimator
retains upstream's individual-then-aggregate raw budget checks.
Raw history effects now use the existing synchronous Web projection and Core
versioned transaction, with private acknowledgement before public prompt hooks.
Core regressions verify persistence after cancellation/budget failure and reject
stale plans; Web regressions preserve newer writes across acknowledgements.
API 37 verified sequential success, Provider failure and pre-request cancellation:
each committed history effects once, and restart recovered both scopes and the
original message's result with no added messages or running generation.
Preset macro effects, preset-history/source regexes, worldbooks, native-send and
multimodal hooks, and whole-card compatibility remain incomplete;
see [tavern_helper.md](tavern_helper.md).


Native `/trigger` shares the helper prompt hook: the assembled request passes real Web
`GENERATE_AFTER_DATA` and `CHAT_COMPLETION_SETTINGS_READY` callbacks before any Provider
work, and worldbook activation projects the real bound entries to
`WORLDINFO_ENTRIES_LOADED` so listeners can remove them; Core revalidates messages,
sampling and removals. `CHAT_COMPLETION_SETTINGS_READY` also carries the tool definitions
the Core runtime resolved for that request, so a listener can drop a tool but cannot
advertise one the runtime cannot execute; `tool_choice` stays unprojected because Core
owns no such value. The scan's real activated entries reach `WORLD_INFO_ACTIVATED`
through a host callback injected into the shared preparation, while
`WORLDINFO_SCAN_DONE` stays unsupported because ST emits it from a scan loop whose
mutable payload steers the scan. Device acceptance of that lifecycle is still
outstanding.

Assistant worldbook phase: named Core library, current bindings, public entry
conversion/CRUD and actual Web editor; raw constant/selective before/after scan
now reaches Provider input with versioned macro-effect commits and restart/export
coverage. Depth groups now combine with character notes using the helper's macro phases
and reverse-history insertion. Advanced activation, normal generation integration
and real full community-card acceptance remain incomplete (`docs/tavern_helper.md`).
