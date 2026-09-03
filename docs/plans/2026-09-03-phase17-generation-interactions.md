# Phase 17: Generation Interactions (Swipe / Continue / Impersonate) Implementation Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** 补齐 RP 核心生成交互三件套：① **Swipe**（同一回合保留多个 assistant 回复变体，可来回切换，regenerate 从"删除重生成"升级为"新增变体"）；② **Continue**（对会话尾部 assistant 消息续写，原文无损合并）；③ **Impersonate**（以 persona 口吻生成用户下一条消息，产物进 composer 草稿、不落库为消息）。不改 provider 线协议；OpenAI-compatible（双端点场景）与 Gemini Interactions（v1beta 系）适配保持现状；Anthropic 留 `Provider` trait 扩展位，本阶段不实现。

**Architecture:** 全部在既有 durable generation 会话模型内演进，`launch_generation_session` / `run_session` / 恢复管线复用。**数据层**：`messages` 加列 `variant_group_id TEXT NULL` + `variant_active INTEGER NOT NULL DEFAULT 1`（变体=组内独立 assistant 消息行，天然继承 parts / provider_continuations / tool_runs / generation / 搜索文档的既有生命周期）；`generations` 加列 `kind TEXT NOT NULL DEFAULT 'normal'`（normal / continue / impersonate；swipe 属 normal，变体记账在 messages 层）。**语义层**：`assemble_prompt` 引入 `CurrentTurn` 判别——continue/impersonate 注入合成 user 指令常量（不弹栈、不找 user 消息行），trigger 匹配上下文=指令文本。**持久化语义**：continue 流式期间 DB parts 不动（原文始终完好）；impersonate 无消息行（`assistant_message_id=''` sentinel）。

**Tech Stack:** Rust（rusqlite 探测式幂等迁移）+ flutter_rust_bridge codegen + Flutter 最小接线。零新依赖。

**关键参考（先读）:**
- `rust/src/storage/schema.rs`（迁移惯例：`add_column_if_missing` 探测式）
- `rust/src/storage/mutation.rs` `prepare_regenerate_assistant_stage_a`（swipe stage_a 的演进基座；两阶段删除重生成语义）
- `rust/src/storage/generation.rs` `recover_nonterminal_generations_in`（恢复写 Error part 会覆盖 continue 原文——必须 kind 感知）
- `rust/src/generation.rs` `launch_generation_session` / `assemble_prompt` / `run_session`
- `docs/plans/2026-09-03-phase15-prompt-engine-v2.md`（trigger 语义：自由关键词 `contains` 匹配当前回合输入）

---

## Task 1: Schema 迁移 + 变体过滤读路径

- schema.rs 迁移：`messages` + `variant_group_id TEXT NULL`、`variant_active INTEGER NOT NULL DEFAULT 1`；`generations` + `kind TEXT NOT NULL DEFAULT 'normal'`。探测式幂等，旧库升级后所有既有消息=隐式单变体（group NULL→自身即激活）。
- `load_messages`（storage/message.rs）：SQL 加 `AND (variant_group_id IS NULL OR variant_active = 1)`；`load_provider_continuations`（storage/generation.rs）：join messages 时同样过滤（否则同组多变体的 continuation 会重复进 prompt）。
- `Message` domain 结构不动；变体元数据只在 api 视图层用独立查询计算。
- 测试锚：迁移幂等；旧消息读出不受影响；插入非激活变体后 `load_messages` 不返回它。

## Task 2: Swipe 存储语义（stage_a 演进 + 变体切换）

- `prepare_swipe_stage_a(conversation_id, assistant_message_id, provider)`（由 `prepare_regenerate_assistant_stage_a` 改名并升级，`Core::regenerate_assistant` 公开签名不变）：
  1. 目标必须是 assistant；若 `variant_group_id IS NULL` 则分配新 group_id（幂等：有组沿用）；
  2. 组尾 = 组内 `MAX(position)`；`truncate_messages_internal` 截断 position > 组尾（因果一致，同旧 regenerate 但**不再删除组内旧变体**）；
  3. 找组前最近 user 消息作 generation 的 `user_message_id`（沿用既有扫描逻辑）；
  4. 插入新 assistant 变体行 position=组尾+1、`variant_active=1`，组内其余成员置 0；插 generation 行 kind='normal'；
  5. 搜索：新变体行无文档；被去激活变体的搜索文档**删除**（search_documents 以 message_id 为键，非激活内容不再可搜）。
- `select_message_variant(conversation_id, target_variant_message_id)`：事务内校验同组→翻转组内 active 标志→重建搜索文档（去激活删、新激活建，用其现有 parts）→bump conversation `updated_at_ms`（不动 `last_activity_at_ms`）。浏览切换**不截断**——可见转录即上下文真相（与 ST 行为一致）。
- 删除语义不变：`truncate_conversation_after`/`delete from here` 按 position 阈值删除，天然把整组（各占独立 position）连同后续一起删。
- 测试锚：regenerate 旧变体保留可切回；组内恰一个 active 不变量；非激活变体不进 load_messages/continuations/搜索；对非尾部变体 swipe 正确截断组尾之后；迁移后旧行为回归（`regenerate` 既有测试改断言"旧回复保留为变体"）。

## Task 3: Continue + Impersonate 存储语义

- `start_continue_generation(conversation_id, assistant_message_id, provider)` 事务：目标=会话可见尾部（`load_messages` 最后一行）assistant 消息、状态非 generating；置其 status='generating'；插 generation 行 `kind='continue'`、`user_message_id=NULL`、`assistant_message_id=目标`。
- `start_impersonate_generation(conversation_id, provider)` 事务：仅插 generation 行 `kind='impersonate'`、`user_message_id=NULL`、`assistant_message_id=''`（空串 sentinel：避免重建 generations 表约束；写死注释锚定；恢复/收尾路径必须先判 kind）。
- `finish_generation*` kind 感知：
  - **impersonate**：`assistant_message_id=''` → 跳过全部消息/parts/搜索写回，只落 generation 终态；
  - **continue + 完成**：写回 parts 前先把目标现有 parts 读出，文本 part 前置合并（`Text{原文+续文}` 一段，Reasoning 追加，Error 丢弃），status='complete'，重建搜索文档；
  - **continue + 取消/失败**：不删 parts、不写 Error part，status 回 'complete'（原文无损；错误只记 generation 行）；
  - **continue + 启动恢复**：目标 status 回 'complete'、parts 原样（绝不写 Error part——那是恢复管线的破坏性路径）。
- `recover_nonterminal_generations_in`：按 kind 三分支处理上述差异（impersonate 跳过消息更新；continue 回 complete 保原文；normal 维持现状写 Error part）。签名不变（backup restore 共用路径同步生效）。
- 测试锚：continue 完成→单 Text part=原文+续文、原文中间取消→parts 原样 status complete、重启恢复 continue 行→原文完好、impersonate 各终态无消息副作用、空串 sentinel 不产生孤儿 parts 行。

## Task 4: Core 层生成类型 + prompt 组装

- `assemble_prompt` 签名改造：`current_user_input/current_user_message_id` 收敛为 `CurrentTurn` 枚举（`UserMessage{ text, message_id: Option }` / `SyntheticInstruction{ text }`）：Synthetic 分支不 pop 尾部 user、不按 message_id 弹栈；trigger 上下文=指令文本。四条调用点（start/edit+regenerate/regenerate/inspect）传 UserMessage。
- 指令常量（generation.rs）：
  - `CONTINUE_INSTRUCTION: "Continue your previous reply exactly where it stopped. Do not repeat any text you already wrote."`
  - `IMPERSONATE_INSTRUCTION: "Impersonate {persona}. Write their next message in the chat, in their voice and style. Output only the message text."`（无 persona 用 "the user"）
  - 常量包含 "Continue"/"Impersonate" 字样→in-chat 模块 trigger 关键词可直接命中。
- `Core::start_continue_generation(conversation, assistant_message_id, sink)`：reserve_conversation→storage stage→assemble(CurrentTurn::SyntheticInstruction, kind="continue")→launch（run_session 输出照常流式，事件 `assistant_message_id=目标`，UI 合并显示原文+delta）。
- `Core::start_impersonate_generation(conversation, sink)`：同构，事件 `assistant_message_id=''`；Completed 后 UI 自行将全文放入 composer。
- run_session / tool loop / cancellation / usage / provider_continuation 写回全部复用（continuation owner=目标消息，continue 天然正确）。
- 测试锚：mock provider 下 continue 请求体最后两条=[assistant(原文), user(CONTINUE_INSTRUCTION)]；impersonate 请求体尾=[user(IMPERSONATE..含 persona 名)]；trigger 模块在 continue/impersonate 下按指令文本命中；budget 路径下指令条目进 mandatory 不被截断。

## Task 5: FRB 暴露 + Dart 最小接线

- api/core.rs：`start_continue_generation` / `start_impersonate_generation` / `select_message_variant`；`MessageView` + `variant_group_id: Option<String>`、`variant_index: u32`、`variant_count: u32`（0/1 基于组内 position 序）；`GenerationEvent` 各变体 `assistant_message_id` 保持非 Option（impersonate=空串，Dart 端空串路由到 composer 草稿流）。
- flutter_rust_bridge codegen（`flutter_rust_bridge_codegen generate`）。
- Flutter 最小接线：气泡上下文菜单尾部 assistant 加 "Continue"；composer 侧 "Impersonate" 动作（生成中禁用输入，完成后草稿填入）；气泡上变体指示器 "n/m" + 左右切换（点 `select_message_variant` 后刷新）；Regenerate 按钮不改（语义已升级为 swipe）。
- 测试锚：widget 测试断言菜单项存在、事件空串路由到 composer 流、切换后 timeline 显示新变体。

## Task 6: 回归门 + 文档收尾

- Rust 门：`cargo fmt --check`、`cargo test -p kevera_core`、`cargo clippy -p kevera_core --all-targets --all-features -- -D warnings`。
- Flutter 门：`dart format --set-exit-if-changed lib/ test/`、`flutter analyze lib test`、`flutter test`。
- Kotlin 直编译验证（TOOLS.md 流程）。
- docs：project.md 里程碑条目 72-74 + 验收项；architecture.md 增 "Generation Interactions" 小节（变体/continue/impersonate 不变量）；本计划勾选完成。

---

## 风险与决策记录（实现者须知）

| 决策点 | 本计划选择 | 备选 | 依据 |
| --- | --- | --- | --- |
| 变体建模 | 同组多 assistant 消息行（独立 parts/续体/工具/搜索生命周期） | message 行内 JSON variants 数组 | 消息行内嵌=所有生命周期消费者都要改；独立行零成本继承 durable generation 全套语义 |
| 浏览切换 | 不截断，可见转录=上下文真相 | 切换时截断下游 | ST 同构；截断式切换毁存档且不可逆 |
| 新 swipe 生成 | 截断组尾之后（因果一致） | 保留下游 | 与既有 edit/regenerate 因果语义一致；变体文本本就未参与下游生成的因果链 |
| impersonate 无消息行 | `generations` 重建：`user_message_id`/`assistant_message_id` 放宽为 NULL + `kind` 列 | 空串 sentinel / draft 消息行 | 原表两列 `NOT NULL REFERENCES messages(id)`，且 backup 恢复跑 `foreign_key_check`——空串违反 FK；draft 行污染全部消息消费者；SQLite 重建表一次性迁移（列探测幂等，FK off→copy→drop→rename→FK on）最干净 |
| continue 失败回滚 | status 回 complete、不写 Error part | 按普通失败写 Error | 流式期间 parts 不动→原文完好，Error part 会覆盖原文；错误信息在 generation 行+事件已足够 |
| continue 指令形态 | 合成 user 指令作为 current turn | 纯 assistant 尾续写（无指令） | 合成指令复用既有 current-turn 管线（布局/trigger/预算全覆盖）；纯尾续写在部分模型上会开新话题而非接续 |
| swipe 的 kind | normal（变体记账在 messages 层） | 独立 'swipe' kind | 生成行为与 regenerate 完全同构，无需第三条管线 |
| 采样参数 | 不做 | 顺带加 temperature | 用户已确认 Phase 17 范围=三件套；采样参数归后续阶段 |

**YAGNI 边界（明确不做）**：per-swipe 变体命名/置顶、变体级导出筛选、 impersonate 草稿持久化（重启即弃，ST 同构）、continue 的多段拼接去重启发式、生成式变体摘要、Anthropic adapter、采样参数。

**依赖链**：Task 1 → 2 → 3 → 4 → 5 → 6（严格顺序；2/3 共享 Task 1 的列，4 依赖 3 的存储入口，5 依赖 4 的 Core 签名）。

**已知外部依赖**：flutter_rust_bridge codegen 需 Flutter toolchain 就绪（环境已配好，见 TOOLS.md）；无其他。
