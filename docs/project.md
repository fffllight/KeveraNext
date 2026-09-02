# Project

Repository: <https://github.com/fffllight/KeveraNext>

## Current milestone

Phase 0-7 establishes the smallest persistent chat, canonical function-tool loop,
and provider-neutral RP prompt path:

1. Android-only Flutter app targeting SDK 37.
2. Rust canonical conversation/message domain and SQLite storage.
3. Owned, cancellable generation sessions using a deterministic mock provider.
4. Thin `flutter_rust_bridge` API and a minimal chat page.
5. Frame-coalesced stream rendering and restart restoration.
6. A provider-neutral ToolRuntime shared by OpenAI-compatible and Gemini
   Interactions, with durable ToolRun lifecycle and bounded cancellation-aware
   continuation.
7. One official-rmcp Streamable HTTP backend whose discovered tools enter that
   same ToolRuntime through an atomic remote snapshot.
8. One Rust-owned active Prompt Configuration with System, Character, Persona,
   Scenario, structured example dialogue, and ordered custom prompt modules.
9. ContextProjection and PromptAssembler prepare the same canonical sequence for
   Mock, OpenAI-compatible, Gemini Interactions, and Prompt Preview.

## Acceptance

The milestone is accepted when:

- the Android 17 app builds;
- Flutter initializes the Rust library and opens the core;
- conversations and completed messages survive reopening the core;
- mock text/reasoning deltas render through canonical generation events;
- cancellation and provider failure reach stable terminal states;
- Rust storage/session tests, Flutter analysis/tests, and an Android debug build
  pass;
- custom prompt add/update/enable/delete/reorder persists across Core reopen;
- reasoning, tagged drafts, UI errors, and past tool transcript do not re-enter
  ordinary future context, while assistant final text does;
- the current user input appears exactly once, examples never enter the messages
  table, and tool definitions remain structured request data;
- Prompt Preview uses the real ContextProjection and PromptAssembler without
  provider wire JSON or continuation metadata;
- no legacy Kevera backend code, provider protocol DTO, fixed-period streaming
  timer, or local backend server exists.

Emulator/build success is not HyperOS 4 device acceptance. HyperOS-specific
features remain outside this milestone until they are implemented and verified
on the target device.

Phase 7 deliberately does not include World Book, long-term memory, embedding,
RAG, automatic summarization/compression, token-budget optimization, a template
DSL, multiple prompt presets, a prompt marketplace, or character/persona
libraries.

Current Phase 7 validation passes the Rust format/test/clippy gates, Flutter
format/analyze/tests, and the SDK 37 debug APK build. The API 37 emulator was
used to verify Character/Persona editing, custom add/drag-reorder/disable,
canonical preview, Mock generation, and restoration after restart. HyperOS 4
real-device validation has not been performed for this milestone.

## 外部项目参考策略

Kevera Next 的 Rust Core 由 Kevera 自己设计和实现。外部开源项目只作为：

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
