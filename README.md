# Kevera

面向 **HyperOS 4 / Android 17** 的自用 LLM 聊天与角色扮演（RP）应用，采用 **Flutter UI + Rust Core + Kotlin 平台层**，从零构建。

[中文](#中文) · [English](#english)

## 中文

Kevera 将聊天、角色库、提示词编排、工具调用、角色相册和朋友圈放在同一个 Android 应用中。会话与业务数据保存在本地，模型推理由用户配置的远端服务提供。

本项目仍在开发中。下列功能已进入当前主线，但不代表所有界面已完成打磨或通过 HyperOS 4 真机验收。[旧 Kevera](https://github.com/fffllight/Kevera) 仅作为需求与行为参考；本项目不兼容或迁移旧版数据库。

### 已实现功能

| 模块 | 当前能力 |
| --- | --- |
| 聊天 | 流式文本与独立推理展示、图片输入、取消生成、失败重试、编辑消息、重新生成、回复变体切换、续写，以及代拟下一条用户消息到输入框。 |
| 会话管理 | 重命名、置顶、归档与恢复、删除、重启后恢复历史；本地全文搜索会话标题、角色名和可见聊天文本。 |
| 模型配置 | 多 Provider 配置与切换；OpenAI 兼容 Chat Completions / Responses API、原生 Gemini Interactions；模型能力开关、推理强度与上下文预算设置。 |
| RP 角色库 | Character、Persona、Prompt Preset 独立管理，按会话绑定；角色卡 JSON / PNG 导入导出，兼容 CCv3 并接收旧版卡片。 |
| 提示词引擎 | Rust 统一组装系统提示词、角色、用户人设、场景、示例对话与聊天历史；模块排序、启停、角色设置、聊天内深度注入、触发词、预算裁剪与提示词预览。 |
| 工具与 MCP | Provider 共用的 ToolRuntime、工具执行状态展示、有上限的工具循环与取消；通过官方 `rmcp` 客户端连接多个 Streamable HTTP MCP 服务。 |
| Scene State | 按会话管理环境、角色状态、情绪与自定义变量；手动编辑、字段锁定、状态变更查看、提示词投影，以及通过 `update_scene_state` 工具更新。 |
| 角色相册 | 汇集聊天上传图片与 MCP 生成图片，按角色查看、收藏、隐藏、全屏缩放、跳转来源消息、保存到系统相册。 |
| 朋友圈（Moments） | 用户图文动态、角色发帖、点赞与评论、回复、角色互动和主动私聊；持久化任务队列、取消与重试；可绑定 MCP 图片工具为角色动态配图。 |
| 数据管理 | 会话导出为 Markdown / JSON；本地备份与恢复数据库及托管图片资产，备份不携带配置凭据。 |
| 界面与显示 | 不透明浮动表面（`KeSurface`）与浮动底栏、浅色 / 深色 / 跟随系统、分别控制消息和推理的 Markdown 渲染、代码块折叠与换行；启动窗口与系统原生对话框跟随应用配色和深浅色设置。 |
| Android 集成 | 生成任务前台服务与通知取消操作、原生文件选择和保存、MediaStore 相册导出、基于 Surface 的自适应刷新率提示。 |
| 诊断 | 应用、请求与可选上下文日志，可在应用内查看、清理和导出；上下文日志默认关闭。 |

### 使用方式

1. 安装到 **Android 17（API 37）或更新版本**的设备。
2. 在 **Settings → Model Provider** 创建配置，填写协议、API 地址、模型和 API Key，并激活配置。首次安装没有可直接生成的默认 Provider。
3. 在 **Chats** 开始聊天；需要 RP 时，在 **Characters** 管理角色，并为会话绑定角色、人设和提示词预设。
4. 工具服务在 **Settings → MCP Tools** 配置并连接。相册与朋友圈位于 **Discover**；朋友圈配图还需要配置对应的 MCP 服务、工具和参数模板。

OpenAI 兼容配置中的地址是 **API 根路径**，例如 `https://api.openai.com/v1`，应用按所选协议追加 `/chat/completions` 或 `/responses`。Gemini 使用 Interactions 协议，默认连接官方地址，也支持配置自定义根路径。实际文本、视觉、推理和工具能力取决于所用端点与模型；能力开关不会为模型增加其不支持的功能。

Provider 与 MCP 地址默认要求 HTTPS，使用明文 HTTP 需要在配置中显式允许。API Key 通过 Android 安全存储保存；恢复备份后需要重新确认凭据并激活 Provider。

### 运行边界

- 聊天的生成生命周期、取消、消息持久化与上下文投影由 Rust 管理；Flutter 按帧合并流式更新。应用重启后，未完成的生成会按中断状态处理。
- 回复变体与 Scene State 快照关联。模型产生的待定状态更新只在助手回复成功持久化时提交，失败或取消不会将待定更新写成正式状态。
- 朋友圈使用独立的 Rust 任务队列，可以与聊天生成并行；模型输出不会递归触发无限调用。朋友圈配图失败时可保留已生成的文字动态。
- 全文搜索不索引推理、工具结果或私有 Provider 续传数据，也不会把搜索结果自动注入模型上下文。备份包含聊天与图片等私人内容；启用上下文日志也会记录相应内容。
- MCP 当前聚焦 Streamable HTTP 工具调用，不提供 stdio、OAuth、resources、prompts 或自动重连。取消会停止本地等待并发送取消信号，但无法保证撤销远端已经发生的工具副作用。

### 尚未完成与范围限制

- 剩余界面向设计系统的迁移与 HyperOS 4 真机效果验证仍待完成。
- 超级岛、HyperOS 焦点 / promoted 通知、CVW 与自由窗口尚未实现；现有生成通知使用标准 Android 前台服务。
- 尚无原生 Anthropic Provider、World Book、长期记忆、Embedding、向量检索或 RAG。角色卡中保留的扩展字段不等于具备 SillyTavern 的完整运行时能力。
- 当前只面向 Android，不提供 iOS、桌面或 Web 应用，也不提供云同步和旧 Kevera 数据迁移。

### 架构

```text
Flutter：页面、交互、渲染、按帧调度
    ↕ flutter_rust_bridge
Rust Core：会话 / RP / Scene State / Moments
    ├─ 上下文投影与提示词组装
    ├─ Provider 协议、流式解码与生成生命周期
    ├─ ToolRuntime → MCP 工具
    └─ SQLite 业务数据 + 磁盘图片资产

Flutter ↔ Kotlin：Android 生命周期、通知、文件与显示集成
```

Rust 是业务状态与持久化的唯一所有者，Provider 只处理协议，Kotlin 负责 Android Framework。Flutter 与 Rust 在同一应用进程中通过 FFI 通信，不依赖本地 HTTP 后端。

### 开发与构建

当前开发基线为 Flutter **3.47.1** / Dart **3.13.1**。仓库固定 Rust **1.93.1** 和 `flutter_rust_bridge` **2.13.0**；Android 的 `compileSdk`、`targetSdk`、`minSdk` 均为 **37**，NDK 使用 Flutter 配置的版本，Java 编译目标为 **17**。

准备好 Flutter、Android SDK / NDK、JDK 与 rustup 后，在仓库根目录执行：

```bash
git clone https://github.com/fffllight/KeveraNext.git
cd KeveraNext
flutter pub get
flutter run
```

Rust 工具链及目标见 [`rust/rust-toolchain.toml`](rust/rust-toolchain.toml)。Flutter 构建通过 [`hook/build.dart`](hook/build.dart) 编译 Rust 原生库；工具链中的 Linux host target 用于本地测试，并不代表提供 Linux 应用。

修改公共 Rust API 后，使用匹配版本重新生成桥接代码：

```bash
cargo install flutter_rust_bridge_codegen --version 2.13.0 --locked
flutter_rust_bridge_codegen generate
```

提交前门禁（从任意目录执行）。它会先重新生成 FRB 绑定、l10n 和 Tavern bundle，若入库版本已过期则失败；随后运行 Rust、Dart 与 Tavern JS 的格式、静态检查和测试。`--android` 额外运行 Kotlin 单元测试并构建 debug APK：

```bash
tool/check.sh
tool/check.sh --android
```

构建 arm64 release APK：

```bash
flutter build apk --release --target-platform android-arm64 --split-per-abi
```

输出：`build/app/outputs/flutter-apk/app-arm64-v8a-release.apk`。release 使用仓库外的正式签名身份（`android/key.properties` + `android/app/kevera-next-release.jks`，均被 `.gitignore` 忽略）；两者缺失时回退本机 debug 签名并打印 Gradle 警告，该产物仅可本地安装，不得分发。编译、测试或模拟器运行成功不等于通过 HyperOS 4 真机验收。

签名身份丢失即无法覆盖升级已装应用，因此 `android/key.properties` 与 `android/app/kevera-next-release.jks` 必须在仓库外另行备份（两者都不进 Git）。

### 项目文档

- [项目进展与阶段记录](docs/project.md)
- [架构与数据流](docs/architecture.md)
- [Android / HyperOS 显示审计](docs/hyperos_display_audit.md)
- [角色卡互操作审计](docs/sillytavern_character_card_v3_audit.md)
- [提示词管理审计](docs/sillytavern_prompt_manager_audit.md)

阶段记录包含历史状态；判断当前支持范围时，以当前主线代码为准。

---

## English

Kevera is a personal **LLM chat and roleplay app for HyperOS 4 / Android 17**, built from scratch with **Flutter UI, Rust Core, and a Kotlin platform layer**. It brings chat, character libraries, prompt composition, tools, character albums, and Moments into one Android app. Conversations and domain data are stored locally; inference uses remote providers configured by the user.

The project is under active development. The features below are integrated into the current main branch, but UI polish and HyperOS 4 device acceptance remain incomplete. [Legacy Kevera](https://github.com/fffllight/Kevera) serves as a behavioral reference; its database is neither supported nor migrated.

### Implemented features

| Area | Current capabilities |
| --- | --- |
| Chat | Streaming text and separate reasoning display, image input, cancellation, retries, message editing, regeneration, reply variants, continuation, and drafting the next user message into the composer. |
| Conversations | Rename, pin, archive, restore, delete, reload history after restart, and local full-text search across titles, character names, and visible chat text. |
| Providers | Multiple profiles and switching; OpenAI-compatible Chat Completions / Responses API and native Gemini Interactions; capability controls, reasoning effort, and context budgets. |
| RP library | Independent Characters, Personas, and Prompt Presets with per-conversation bindings; JSON / PNG character card import and export, including CCv3 and older card input. |
| Prompt engine | Rust-owned composition of system prompts, characters, personas, scenarios, examples, and history; module ordering, toggles, roles, in-chat depth injection, triggers, budget trimming, and prompt inspection. |
| Tools and MCP | A shared ToolRuntime with execution status, bounded tool loops, and cancellation; multiple Streamable HTTP MCP servers through the official `rmcp` client. |
| Scene State | Per-conversation environment, character state, affect, and custom variables; manual editing, field locks, change inspection, prompt projection, and the `update_scene_state` tool. |
| Character albums | Uploaded chat images and MCP-generated images grouped by character, with favorites, hiding, full-screen zoom, source-message navigation, and system gallery export. |
| Moments | User text/image posts, character posts, likes, comments, replies, character banter, and outreach into private chat; durable jobs with cancellation and retry; optional MCP-generated post images. |
| Data | Markdown / JSON conversation export and local backup/restore of the database and managed image assets, excluding configured credentials. |
| UI and display | Opaque floating surfaces (`KeSurface`) and floating navigation; light, dark, and system themes; separate Markdown controls for messages and reasoning; code folding and wrapping; the launch window and native system dialogs follow the app palette and color mode. |
| Android | Generation foreground service and notification cancellation, native document selection/saving, MediaStore gallery export, and Surface-based adaptive refresh-rate hints. |
| Diagnostics | In-app viewing, clearing, and export of application, request, and optional context logs; context logging is off by default. |

### Getting started

1. Install on **Android 17 (API 37) or later**.
2. Create and activate a profile in **Settings → Model Provider**, supplying its protocol, API root, model, and API key. A fresh installation has no ready-to-use provider.
3. Start a conversation in **Chats**. For RP, manage characters in **Characters** and bind a character, persona, and prompt preset to the conversation.
4. Configure and connect tools in **Settings → MCP Tools**. Albums and Moments are under **Discover**. Generated Moment images additionally require an MCP server/tool binding and an argument template.

OpenAI-compatible endpoints take an **API root**, such as `https://api.openai.com/v1`; the app appends `/chat/completions` or `/responses`. Gemini uses the Interactions protocol with the official root by default and supports a custom root. Actual text, vision, reasoning, and tool support depends on the endpoint and model; capability switches do not add unsupported model features.

Provider and MCP endpoints require HTTPS unless insecure HTTP is explicitly enabled. API keys use Android secure storage. After restoring a backup, review credentials and activate a provider again.

### Runtime boundaries

- Rust owns chat generation, cancellation, message persistence, and context projection. Flutter coalesces stream updates by frame. Unfinished generations are treated as interrupted after restart.
- Scene State snapshots follow reply variants. Pending model-driven updates become durable only when the assistant response is successfully persisted; failure or cancellation does not commit them.
- Moments runs through a separate Rust job queue alongside chat. Model output does not recursively schedule unbounded calls. Failed image generation can leave the completed text post intact.
- Search excludes reasoning, tool results, and private provider continuation data, and does not automatically inject results into model context. Backups contain private chat and image data; enabling context logging also records the corresponding content.
- MCP currently focuses on Streamable HTTP tools, without stdio, OAuth, resources, prompts, or automatic reconnection. Cancellation stops local waiting and sends a cancellation signal, but cannot guarantee reversal of remote tool side effects.

### Incomplete and out of scope

- Remaining design-system surface migration and HyperOS 4 real-device validation.
- Super Island, HyperOS focus/promoted notifications, CVW, and freeform window integration. Current generation notifications use a standard Android foreground service.
- Native Anthropic support, World Book, long-term memory, embeddings, vector search, and RAG. Preserving character-card extensions does not provide the full SillyTavern runtime.
- iOS, desktop, Web, cloud sync, and legacy Kevera database migration.

### Architecture

Flutter owns pages, interaction, rendering, and frame scheduling. Rust owns domain state, prompt composition, providers, generation, tools, SQLite persistence, and managed disk assets. Kotlin owns Android lifecycle, notifications, documents, and display integration.

Providers handle protocols without knowing about RP or widgets. Flutter and Rust communicate through `flutter_rust_bridge` within the same app process; there is no localhost backend.

### Development and builds

The current development baseline is **Flutter 3.47.1 / Dart 3.13.1**. The repository pins **Rust 1.93.1** and **flutter_rust_bridge 2.13.0**. Android compile, target, and minimum SDK levels are all **37**; the NDK follows Flutter's configured version, and the Java compilation target is **17**.

With Flutter, Android SDK/NDK, a JDK, and rustup installed:

```bash
git clone https://github.com/fffllight/KeveraNext.git
cd KeveraNext
flutter pub get
flutter run
```

[`rust/rust-toolchain.toml`](rust/rust-toolchain.toml) declares the toolchain and targets. [`hook/build.dart`](hook/build.dart) builds the Rust native library during Flutter builds. The Linux host target supports local tests, not a Linux application.

Regenerate bindings after public Rust API changes:

```bash
cargo install flutter_rust_bridge_codegen --version 2.13.0 --locked
flutter_rust_bridge_codegen generate
```

Run the pre-commit gate. It first regenerates FRB bindings, l10n output and the Tavern bundle and fails if a committed copy was stale, then runs formatting, static checks and tests for Rust, Dart and Tavern JS. `--android` adds Kotlin unit tests and a debug APK build:

```bash
tool/check.sh
tool/check.sh --android
```

Build a local arm64 release:

```bash
flutter build apk --release --target-platform android-arm64 --split-per-abi
```

Output: `build/app/outputs/flutter-apk/app-arm64-v8a-release.apk`. Release builds use the release signing identity kept outside version control (`android/key.properties` plus `android/app/kevera-next-release.jks`, both gitignored); when they are absent Gradle falls back to the local debug key and prints a warning, and that APK is for local install only. Successful builds, tests, and emulator runs do not establish HyperOS 4 real-device acceptance.

Losing the signing identity means no future build can upgrade an already installed app, so `android/key.properties` and `android/app/kevera-next-release.jks` must be backed up separately — neither is stored in Git.

### Documentation

- [Project progress and phase records](docs/project.md)
- [Architecture and data flow](docs/architecture.md)
- [Android / HyperOS display audit](docs/hyperos_display_audit.md)
- [Character card interoperability audit](docs/sillytavern_character_card_v3_audit.md)
- [Prompt management audit](docs/sillytavern_prompt_manager_audit.md)

Phase records contain historical status; the current main-branch implementation determines what is supported.
