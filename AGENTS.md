# AGENTS.md

## 1. 项目定位

Kevera Next 是一个**从零重写**的自用 Android LLM Chat / RP App。

目标环境：

* HyperOS 4
* Android 17
* SDK 37
* Flutter UI
* Rust Core
* Kotlin Android / HyperOS Platform Layer

旧 Kevera：

`/home/ss/Projects/ke/`
`https://github.com/fffllight/Kevera`

仅用于：

* 功能需求参考
* 行为参考
* 已验证 edge case 参考
* HyperOS 实现参考
* UI/交互参考

**旧仓库不是架构模板。**

禁止逐文件、逐 service、逐 class 翻译旧 Kevera。

本项目不是：

> 用 Rust 重写旧代码。

而是：

> 用新的边界重新设计 Kevera，只重新实现仍然有价值的需求。

---

# 2. 平台优先级

这是自用 App，不追求跨平台。

能力选择默认优先级：

```text
HyperOS 官方 / 私有能力
>
Android 17 原生能力
>
Flutter Engine / Android Embedding
>
Flutter Framework
>
成熟第三方库
>
自研实现
```

最终判断标准：

```text
目标设备实际效果
>
系统集成程度
>
性能 / 功耗
>
稳定性
>
实现简单
>
可移植性
```

不要因为某种实现：

* 更跨平台
* 更“Flutter-native”
* Kotlin 更少
* Rust 更多
* abstraction 更漂亮

就自动认为它更好。

---

# 3. 三层职责

必须长期保持三个主要边界。

## Flutter

Flutter 只负责：

* UI
* Route
* Widget
* Animation
* Theme
* Rendering
* Text selection
* Context menu
* Scroll
* Frame scheduling
* Local ephemeral UI state

Flutter 不负责：

* Provider protocol
* SSE parsing
* Prompt assembly
* Tool loop
* Domain persistence
* Generation lifecycle

---

## Rust

Rust Core 负责：

* Conversation domain
* Message domain
* Prompt assembly
* Context projection
* Generation session
* Provider runtime
* Streaming protocol decoding
* Tool runtime
* MCP
* Attachment metadata
* Persistence
* Usage accounting
* Cancellation
* Domain errors

Rust 是业务事实的 owner。

---

## Kotlin

Kotlin 负责：

* HyperOS
* Android Framework
* Surface / Display
* Super Island
* Focus / promoted notification
* Notification
* Foreground Service
* CVW / freeform
* MediaSession
* AppWidget
* SAF
* Intent
* Activity / Service / Receiver
* Android 17 platform integration

不要为了“Rust 化”把天然属于 Android Framework 的逻辑强塞进 JNI。

---

# 4. 核心架构约束

必须保持：

```text
Provider
不知道 Flutter

Provider
不知道 Character / RP / UI

Flutter
不知道 OpenAI / Gemini wire protocol

Prompt
不知道 HTTP

Storage
不知道 Flutter

Tool Runtime
不知道具体 Provider

HyperOS
不知道 OpenAI / Gemini

Rust Core
不知道具体 Widget
```

如果实现违反这些边界，先重新检查设计。

---

# 5. 编码前先理解

开始修改前：

1. 阅读相关代码。
2. 找出真正的数据流。
3. 确认 owner。
4. 确认修改属于 Flutter、Rust 还是 Kotlin。
5. 找到最小修改范围。
6. 再编码。

不要：

> 先改代码，再猜需求。

如果存在多个合理方案：

简洁说明 tradeoff，然后选择最小充分方案。

不要因为存在多个方案就停止工作等待确认，除非它会改变核心架构方向。

---

# 6. 计划要求

非琐碎任务开始前给出简短计划。

计划只需要：

* 目标
* 非目标
* 修改范围
* 验收标准

不要写长篇设计文档后才开始工作。

规划可以强。

执行必须轻。

---

# 7. 自主执行原则

对于以下问题自主处理到底：

* 编译错误
* lint
* format
* 明确 bug
* 类型错误
* dependency 小版本问题
* 测试失败
* import
* minor API adjustment
* 明确的 lifecycle cleanup
* 明确的资源泄漏

不要每遇到一个实现细节就询问。

只有当修改需要：

* 放弃 Rust Core
* 更换 Flutter
* 引入本地 HTTP backend
* 引入大型 framework
* 大改 Message domain
* 大改 Generation model
* 改变 Flutter/Rust/Kotlin 的职责边界
* 引入长期兼容层

才需要暂停并指出原因。

---

# 8. 最小充分实现

默认选择：

> 能正确完成需求的最小实现。

不要提前设计未来可能需要的：

* extension system
* plugin framework
* workflow engine
* generic event bus
* universal provider abstraction
* distributed architecture
* dependency injection framework
* service locator framework
* repository hierarchy
* elaborate state machine framework

未来需求真的出现，再抽象。

---

# 9. 不要过度工程化

禁止为了“架构漂亮”创建大量：

```text
Manager
Service
Controller
Coordinator
Factory
Registry
Facade
Adapter
Repository
UseCase
Interactor
```

如果一个普通：

```rust
struct
enum
trait
fn
module
```

已经足够，就不要再加一层。

同样，不要创建只有一个 implementation 的 interface，除非：

* 测试确实需要；
* 边界确实需要；
* 第二种 implementation 已经存在。

---

# 10. Rust 原则

Rust 代码应：

* idiomatic
* ownership 清晰
* boundary 类型明确
* 使用 `Result`
* 使用结构化 error
* normal runtime 不 `panic!`
* 避免无意义 clone
* 避免隐藏副作用
* 避免全局 mutable singleton
* 避免无界后台任务

不要到处：

```rust
Arc<Mutex<_>>
```

先确定真正的 owner。

只有需要共享 mutable state 时才使用 lock。

不要持锁等待：

* HTTP
* Tool
* DB
* Channel
* long-running async work

---

# 11. Async 原则

默认 runtime：

```text
tokio
```

不要：

```text
spawn everywhere
```

每个 async task 必须知道：

* 谁创建它
* 谁拥有它
* 谁取消它
* session 结束后是否继续
* shutdown 时如何结束

避免 detached task。

Cancellation 从第一天就是正常控制流，不是异常补丁。

---

# 12. GenerationSession

模型生成的核心 owner 是：

```text
GenerationSession
```

不要重新创造一个无边界的：

```text
GenerationService
```

所有：

* send
* retry
* regenerate
* continue
* tool continuation

都必须进入明确的 generation lifecycle。

---

# 13. Generation Event

所有 Provider 流式数据最终必须归一化成 Kevera domain event。

例如：

```text
GenerationStarted

TextDelta
ReasoningDelta

ToolCallStarted
ToolCallDelta
ToolCallCompleted

UsageUpdated

GenerationCompleted
GenerationCancelled
GenerationFailed
```

实际 enum 保持最小。

不要把 Provider chunk 类型暴露给 Flutter。

---

# 14. Streaming

正确数据流：

```text
HTTP stream
    ↓
Provider decoder
    ↓
GenerationEvent
    ↓
GenerationSession
    ↓
Domain state / event
    ↓
flutter_rust_bridge
    ↓
Flutter
```

禁止：

```text
HTTP chunk
→ Flutter
```

---

# 15. Flutter 流式渲染

Rust 决定：

> 新内容什么时候产生。

Flutter 决定：

> 新内容什么时候画。

Flutter 应按 frame/vsync 合并更新。

不要使用：

```text
Timer.periodic(50ms)
Timer.periodic(16ms)
Timer.periodic(8ms)
```

来模拟 frame scheduler。

目标：

```text
delta arrives
→ mark dirty
→ schedule next Flutter frame
→ flush accumulated delta
```

多个 delta 可以在一帧合并。

没有 delta 时不要持续申请 frame。

---

# 16. Provider 原则

Provider 只负责协议。

Provider 输入：

```text
CanonicalGenerationRequest
```

Provider 输出：

```text
GenerationEvent
```

Provider 禁止知道：

* Character
* Persona
* RP
* World Book
* Memory
* UI
* DB conversation implementation
* Super Island
* Flutter
* Android

---

# 17. Provider 特判

不要到处出现：

```text
if provider == openai
if provider == gemini
```

Provider 差异应尽量封装在 adapter。

Core 只认识必要 capability。

例如：

```text
supports_tools
supports_reasoning
supports_vision
supports_files
```

只增加真实需要的 capability。

不要预先建立几十项 capability matrix。

---

# 18. Message Domain

项目只允许一套 authoritative message domain。

不要同时建立：

```text
UiMessage
DbMessage
CanonicalMessage
ProviderMessage
LegacyMessage
TemporaryMessage
```

Provider DTO 是边界 DTO，不属于 Domain。

数据库 representation 也不应成为业务模型。

建议 Message 由结构化 `MessagePart` 组成。

至少明确区分：

* Text
* Reasoning
* Image / Attachment
* ToolCall
* ToolResult

Native reasoning、scratchpad/draft、final response 不应混成普通字符串。

---

# 19. Prompt

Prompt assembly 属于 Rust Core。

尽量保持：

```text
input → output
```

纯逻辑。

Prompt 模块不要：

* 网络
* Flutter callback
* SQLite side effect
* Provider HTTP
* HyperOS logic

Context Projection 决定：

> 什么进入下一次模型上下文。

Provider 不负责这个决策。

---

# 20. RP

项目是 Chat / RP App。

需要允许：

* system
* character
* persona
* scenario
* example dialogue
* conversation
* user input
* response format
* reasoning policy

World Book 已由 Core 拥有（见 `docs/architecture.md`）。

当前不要提前实现：

* Memory
* Vector DB
* Embedding
* RAG

需要时再加。

---

# 21. Tool Runtime

Tool 是 Core 一级模块。

```text
GenerationSession
       ↓
ToolRuntime
       ↓
MCP / built-in tool
       ↓
ToolResult
       ↓
GenerationSession
```

Provider 不执行 Tool。

OpenAI/Gemini 不允许各写一套 Tool Runtime。

---

# 22. Tool Result

Tool result 必须是结构化对象。

不要让 Tool 依赖：

```text
任意字符串拼接
Provider JSON
UI JSON
```

Tool lifecycle 至少明确：

* requested
* running
* completed
* failed
* cancelled

Tool loop 必须有上限。

---

# 23. flutter_rust_bridge

Flutter ↔ Rust 默认使用：

```text
flutter_rust_bridge
```

不要手写裸 FFI，除非已有明确技术理由。

Bridge 必须薄。

不要把 Rust 内部所有对象、repository、service 暴露给 Dart。

Bridge 暴露用户真正需要的操作。

例如：

```text
createConversation
listConversations
loadMessages
sendMessage
cancelGeneration
retryGeneration
observeGeneration
```

API 命名以实际生成方式为准。

---

# 24. Bridge 数据量

避免不必要的大数据跨 FFI 来回复制。

尤其：

* image bytes
* file bytes
* huge base64
* large generated artifacts

如果 Rust 能通过路径直接访问数据，就优先传 metadata/path/reference。

Flutter 图片显示仍优先使用 Flutter Image pipeline。

---

# 25. Storage

Rust Core 是 Domain persistence owner。

Flutter 不直接控制业务数据库。

SQLite schema 从新项目需求设计。

不要兼容旧 Kevera schema，也不做旧 Kevera 数据导入。

新项目自身的 schema 演进走 `rust/src/storage/schema.rs` 的迁移，这不是 legacy layer。

---

# 26. 数据一致性

Generation terminal state 与实际 message persistence 必须保持一致。

避免：

```text
UI = Completed
DB = assistant message missing
```

需要事务的地方使用明确 transaction boundary。

App 在 generation 中被杀：

重启后未终结 session 应恢复为合理的 interrupted / failed 状态。

不要假装仍然在生成。

---

# 27. Flutter State

Flutter 可以拥有：

```text
scroll position
selected text
menu state
text controller
animation state
page tab
temporary draft UI
```

Flutter 不应复制 Rust 中：

```text
Conversation
Message
Generation
ToolRun
Provider business state
```

成为第二个事实源。

---

# 28. Flutter 原生能力

Flutter 自己已经做好某件事时，优先复用。

尤其检查：

* SchedulerBinding
* Ticker
* MenuAnchor
* OverlayPortal
* TapRegion
* PopScope
* SelectionArea
* HardwareKeyboard
* Scrollable deferred loading
* ClipRSuperellipse
* BackdropFilter / BackdropGroup
* Impeller APIs

不要为了兼容旧 Flutter 自己重造 primitive。

---

# 29. Android / HyperOS 原则

这是 HyperOS 优先项目。

不要默认使用 Flutter plugin 代替 native。

如果：

```text
20 行 Kotlin
→ 直接 Android / HyperOS API
```

比：

```text
Flutter package
→ plugin bridge
→ Android implementation
```

更简单、更可控，则直接 Kotlin。

减少 Kotlin 文件数量不是目标。

减少不必要复杂度才是目标。

---

# 30. HyperOS

以下能力优先 native：

* Super Island
* Focus notification
* promoted notification
* CVW
* freeform
* system window integration
* refresh/display policy
* HyperOS-specific metadata

如果 HyperOS 有比标准 Android 更好的接口，在目标设备验证后优先 HyperOS。

---

# 31. High Refresh

不要硬编码：

```text
120Hz
```

顺序：

```text
HyperOS verified interface
↓
Android Surface.setFrameRate
↓
FlutterSurfaceView
↓
plugin fallback
```

允许系统 adaptive refresh rate。

不要为了“强制高刷”破坏系统 display policy。

---

# 32. 第三方库原则

引入 dependency 前问：

1. 它解决了真实复杂度吗？
2. 它能删除多少自研代码？
3. 直接调用平台 API 是否更简单？
4. 它的维护状态如何？
5. 它会不会把一个简单问题变成框架问题？

不要因为“社区已有 package”就自动使用。

---

# 33. 依赖升级

不要顺手升级所有依赖。

只升级：

* 当前任务需要；
* security/correctness 必须；
* 明确解除 blocker。

升级后检查相关 breaking changes。

不要把功能任务变成 dependency renovation。

---

# 34. Error

Core 使用稳定的结构化错误类型。

至少能区分：

* Network
* Authentication
* RateLimit
* Provider
* Protocol
* Tool
* Storage
* Cancelled
* InvalidInput
* Internal

不要直接把：

```text
reqwest error string
serde error string
SQLite error string
```

当用户 UI 文案。

保留 source/debug context。

---

# 35. Logging

Rust 使用：

```text
tracing
```

重要操作携带：

* conversation_id
* generation_id
* provider
* model
* tool_run_id

禁止记录：

* API key
* OAuth token
* secret
* attachment bytes

默认也不要日志记录完整私密聊天内容。

---

# 36. Secrets

Secret 不得：

* 写日志
* 写普通配置文件
* commit
* 出现在 crash message
* 出现在 test fixture

Android secure storage 采用最简单可靠方案。

不需要为未来平台创建复杂抽象。

---

# 37. 测试哲学

测试真实风险。

不要为了覆盖率写测试。

优先测试：

## Prompt

```text
input
→ exact canonical request
```

## Streaming decoder

覆盖：

* arbitrary chunk boundary
* malformed payload
* UTF-8 boundary
* reasoning
* usage
* tool argument delta
* terminal event

## GenerationSession

覆盖：

* success
* cancellation
* provider error
* tool loop
* tool failure
* retry

## Storage

覆盖：

* save
* load
* ordering
* restart
* transaction
* interrupted generation

---

# 38. Mock

Provider 层必须容易使用 deterministic MockProvider。

不要让 Core 测试依赖真实网络 API。

Mock 应能产生：

* TextDelta
* ReasoningDelta
* ToolCall
* Error
* Completion

---

# 39. 验证顺序

修改后先跑最相关的最小验证。

例如：

```text
cargo fmt
cargo test -p relevant_crate
cargo clippy -p relevant_crate
```

Flutter：

```text
dart format
flutter analyze
flutter test <relevant>
```

再根据改动范围决定是否跑完整 gate。

不要每改两行代码就无脑运行全部测试。

但提交前必须按改动范围通过 gate（在仓库根目录运行）：

```bash
(cd rust && cargo fmt --all -- --check)
(cd rust && cargo test -p kevera_core)
(cd rust && cargo clippy -p kevera_core --all-targets --all-features -- -D warnings)
dart format --output=none --set-exit-if-changed lib/ test/
flutter analyze lib test
flutter test
```

Android / Kotlin 改动另需相关 Kotlin 测试和 APK 构建；Tavern Web 改动运行 `node --test test/tavern_*test.mjs`。

---

# 40. 不要隐藏失败

如果验证失败：

* 指出失败
* 找根因
* 修复
* 重跑

不要：

* 删除测试
* `#[allow]` 掩盖错误
* blanket ignore
* 降低 lint
* 把异常 catch 后吞掉

除非原测试/规则本身已经证明错误。

---

# 41. Warning

不要把真正的问题变成 warning suppression。

`allow(dead_code)`、`allow(clippy::...)` 等必须有明确理由。

优先删除死代码。

---

# 42. Commit

保持小而完整的提交。

一个 commit 应表示一个可解释的逻辑变化。

不要：

```text
500 个文件
refactor everything
```

推荐：

```text
feat(core): add generation session

feat(provider): add OpenAI streaming decoder

feat(storage): persist generation state

feat(bridge): expose generation events

perf(ui): coalesce streaming updates by frame
```

---

# 43. Git 安全

不要：

* force push
* reset --hard
* delete unrelated branches
* overwrite unrelated local work
* amend 用户已有 commit

除非任务明确要求。

发现工作树存在与任务无关的用户修改：

不要覆盖。

---

# 44. 不修改无关范围

任务是 Provider：

不要顺手重做 UI。

任务是 Flutter rendering：

不要顺手改数据库。

任务是 HyperOS：

不要顺手重构 Prompt。

保持 diff 聚焦。

---

# 45. 删除优先

重构的价值之一是删除旧复杂度。

完成替换后检查：

* 旧代码是否还能删
* 旧 branch 是否仍存在
* 旧 feature flag 是否还需要
* duplicate test 是否还需要
* fallback 是否已经永远不会执行

不要：

```text
new implementation
+
old implementation
+
compatibility adapter
+
feature flag
```

永久共存。

---

# 46. 不建立 Legacy Layer

这是新仓库。

禁止主动创建：

```text
legacy/
compat/
migration/
old_backend/
v1_adapter/
```

除非未来有一个真实、明确、一次性的迁移需求。

这里禁止的是兼容旧 Kevera 或旧实现的层；本项目自身的 SQLite schema 迁移（§25）不受限制。

旧 Kevera 不需要被新 Core 兼容。

---

# 47. 不做本地服务化

Flutter 与 Rust 在同一 App 进程内。

禁止为了“前后端分离”创建：

* localhost HTTP
* REST server
* local WebSocket
* gRPC daemon
* sidecar process

使用 FFI / flutter_rust_bridge。

---

# 48. 不提前做这些

当前非目标：

* iOS
* Desktop
* Web
* Long-term Memory
* Embedding
* Vector DB
* RAG
* Cloud Sync
* Multi-device
* Multi-user
* Server backend
* Plugin marketplace
* Agent framework
* Workflow engine
* Microservices
* Event sourcing
* CQRS

除非任务明确要求。

---

# 49. 性能

不要凭感觉优化。

优先：

* correctness
* architecture
* measurable bottleneck

再优化。

Rust 的主要价值不是网络等待时获得更高 token/s。

更重要的是：

* ownership
* concurrency
* domain typing
* lifecycle
* independent testable core

性能优化必须有：

* profile
* benchmark
* frame timing
* allocation evidence
* measurable latency

中的至少一种依据。

---

# 50. 注释

不要解释代码已经明显表达的内容。

好的注释说明：

* 为什么
* 平台 bug
* upstream limitation
* HyperOS 特殊行为
* unsafe invariant
* protocol edge case

不要：

```rust
// Increment counter
counter += 1;
```

---

# 51. 文档

重要架构决定写入：

```text
docs/architecture.md
docs/project.md
```

但不要每个实现细节都写文档。

文档必须随着实际代码变化更新。

不要留下设计与实现相反的文档。

---

# 52. 第一原则

遇到问题先问：

> 这个职责真正属于哪一层？

然后才问：

> 用什么 API 实现？

不要反过来。

---

# 53. 第二原则

不要假设。

遇到：

* Flutter API
* Rust crate API
* HyperOS API
* Android SDK API
* Provider protocol

如果不确定当前版本行为：

查实际文档、源码或项目锁定版本。

不要依赖模糊记忆实现。

---

# 54. 第三原则

能用已有正确 primitive，就不要重造。

但：

> existing package

不自动等于：

> better implementation。

平台原生接口对本项目拥有更高优先级。

---

# 55. 第四原则

一个功能只有一个 owner。

如果一个状态同时由：

```text
Flutter
Rust
Kotlin
```

三边维护，

先重新设计 ownership。

避免同步三份状态。

---

# 56. 第五原则

边界比抽象数量重要。

宁愿：

```text
两个清晰模块
```

也不要：

```text
八层 abstraction
```

---

# 57. 第六原则

正确的数据流比漂亮的类图重要。

任何架构判断优先从实际数据流检查：

```text
input
→ transformation
→ state
→ side effect
→ output
```

---

# 58. 第七原则

任何 temporary workaround 都要尽量：

* 局部
* 显式
* 可删除
* 有原因说明

不要让 workaround 变成新的核心 abstraction。

---

# 59. 当前开发节奏

优先纵向打通，而不是横向铺功能。

例如：

```text
conversation
→ send
→ provider
→ stream
→ persist
→ render
→ restart restore
```

新功能先完整打通这条链路，再横向扩展。

不要同时铺十个半成品模块。

---

# 60. 最终检查

完成任务前确认：

### Correctness

需求真的解决，而不是只改表象。

### Ownership

职责是否在正确层。

### Simplicity

是否存在更简单实现。

### Duplication

是否留下旧实现。

### Scope

是否修改了无关代码。

### Testing

相关路径是否实际验证。

### Documentation

如果行为或架构改变，文档是否同步。

### Git

工作树状态是否符合预期。

---

# 61. 最终汇报

完成任务后简洁报告：

1. 做了什么
2. 为什么这样做
3. 关键文件
4. 删除了什么旧逻辑
5. 验证结果
6. 仍存在的已知限制

不要输出冗长开发日志。

如果任务未完全完成：

明确说明 blocker。

不要假装完成。

---

# 62. 总纲

始终遵循：

> 理解需求后再编码。
> 规划可以偏强，执行必须偏轻。
> 不要过度工程化。
> 不要为了抽象而抽象。
> 不要为了跨平台牺牲 HyperOS。
> 不要为了 Rust 而 Rust。
> 不要为了 Flutter-native 而 Flutter-native。
> 一个状态只有一个 owner。
> Provider 只处理协议。
> Flutter 只负责显示。
> Rust Core 负责业务事实。
> Kotlin 负责 Android / HyperOS。
> 能删除旧复杂度的重构才是真正有价值的重构。

---

# 63. 国际化

新增用户可见静态文案时：

* Flutter 必须通过 `gen_l10n` 生成的 `AppLocalizations` 取值，并同步更新所有 ARB 语言文件。
* Android / HyperOS 原生层必须使用 `res/values*/strings.xml`，不得在通知、前台服务或其他界面中直接写文案字面量。
* Rust Core 只返回稳定结构化 code 和诊断上下文，不返回最终展示文案；由 Flutter 根据 code 本地化。
* 用户内容、角色名、Prompt、日志正文和模型返回内容保持原文，不得翻译或改写。

提交前运行 `flutter gen-l10n` 和国际化硬编码检查 `flutter test test/localization_contract_test.dart`。
