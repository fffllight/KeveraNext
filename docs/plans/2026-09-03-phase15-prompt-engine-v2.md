# Phase 15: Prompt Engine V2 (Token Budget + Layout Ordering + Module Roles + In-chat Injection) Implementation Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** 按 `docs/sillytavern_prompt_manager_audit.md` §17.1 优先级实现 Prompt Engine V2 的三段能力：① token 预算与历史截断（正确性缺口，最优先）；② preset 布局化（锚点 + 模块统一可排序，模块获得 role 与按生成类型的条件注入）；③ 模块可选 in-chat 深度注入（吸收 ST 合并语义、砍掉 order 全域）。不实现 per-conversation 运行时注入、ST preset 格式兼容、角色卡 override（依赖 Phase 14 之后）、真实 tokenizer。

**Architecture:** 两层演进，均不改 provider 线协议。**引擎层**：`rust/src/prompt.rs`（472 行单文件）拆为 `rust/src/prompt/` 模块（`mod.rs` 配置类型 + `estimator.rs` 启发式估算 + `budget.rs` 预算化投影 + `assembler.rs` V2 组装），`ContextProjection` 保持纯投影、截断移入 `budget.rs`；`CoreInner` 增加内存态 `PromptBudgetSpec`（未配置=不截断，保持现状语义）。**数据层**：新表 `prompt_preset_layout`（锚点+模块统一布局，唯一排序权威），`prompt_preset_modules` 加列（role/placement/depth/triggers），旧 `position` 列保留不读。**UI 层**：preset 编辑器改单一 `ReorderableListView`（锚点与模块同列拖拽），模块对话框增 role/placement/depth/triggers，preview 增角色徽标 + token 估算 + 截断标注。

**Tech Stack:** Rust（rusqlite 迁移、既有 serde/serde_json；零新 crate）、flutter_rust_bridge 2.13（codegen）、Flutter（既有 widget 体系）。

**关键参考（先读）:**
- 审计报告 `docs/sillytavern_prompt_manager_audit.md`：§6（注入算法精确语义）、§13（TokenHandler/truncation 区分）、§15（Kevera 现状缺口）、§16-17（借鉴判断与优先级）、附录 B（角色排序以代码为准：assistant→user→system）。
- 既有代码：`rust/src/prompt.rs`（assemble 全流程）、`rust/src/context_projection.rs`、`rust/src/generation.rs:292,719-728`（start_generation 与 build_prompt 接线）、`rust/src/storage/prompt_library.rs:16`（resolve_prompt_configuration）、`rust/src/api/core.rs:744`（preview_prompt）、`lib/rp/prompt_settings_page.dart`、`lib/rp/prompt_preview_page.dart`。
- 上游参考（只读，不 vendor）：SillyTavern `release @ 8172dcd` 的 `openai.js:801-866`（注入算法）、`openai.js:876-1080`（populateChatHistory 截断）。

---

## Task 1: Token 估算器（纯函数）

**目标**：无依赖的保守 token 估算，供预算层使用。CJK 每字 1 token、其余字符 4:1、每条消息 +4 开销，向上取整（高估截断更早，方向安全）。

**步骤：**

1. 新建 `rust/src/prompt/mod.rs` + `estimator.rs`；将 `rust/src/prompt.rs` 原内容移入 `mod.rs`（模块路径 `crate::prompt` 不变，`generation.rs` 无需改动导入）。`lib.rs` 的 `mod prompt;` 不变。
2. `estimator.rs` 实现：

```rust
pub(crate) const IMAGE_TOKEN_ESTIMATE: u64 = 1024;
pub(crate) fn estimate_message_tokens(role: &str, content: &str) -> u64;      // 纯文本便捷入口
pub(crate) fn estimate_parts_tokens(role: &str, parts: &[CanonicalMessagePart]) -> u64;  // 预算层实际入口
pub(crate) fn estimate_text_tokens(text: &str) -> u64;
```

   规则：文本 parts = `chars().filter(is_cjk).count()` + `ceil(非 CJK 字符数 / 4)`；**图片 part 每张固定计入 `IMAGE_TOKEN_ESTIMATE`（1024）**——取各主流视觉模型单图消耗的上界量级（Gemini 258 / OpenAI low 85 / high ~850 / Claude ~1.15k），高估方向安全（代价只是最旧历史提前一条丢弃），低估会超窗触发 provider 400；canonical 图片部件的 `width/height` 为 `Option`，按尺寸计费不可靠，不依赖。每条消息 +4 开销（含 name/role 包装的保守补偿）。tool/reasoning parts 在投影层已剥离，估算层防御性按 0 处理。
3. **先写测试（red）** `rust/src/prompt/estimator.rs #[cfg(test)]`：
   - `empty_text_is_message_overhead_only`：`estimate_text_tokens("") == 0`，`estimate_message_tokens("system", "") == 4`；
   - `latin_text_quarter_ratio`：100 个 'a' → 25（不含开销）；
   - `cjk_text_one_per_char`：`"你好世界"` → 4；
   - `mixed_text_sums_components`：`"你好 abcd!"` → CJK 2 + 非 CJK 6/4 向上取整 2 = 4；
   - `image_part_counts_flat_estimate`：1 图 + 短文本 → 文本估算 + 1024 + 4；
   - `multiple_images_sum_flat_estimates`：2 图 + 空文本 → 2048 + 4；
   - `long_conversation_estimate_is_monotonic`：追加文本或图片永不减少估算值。
4. `cargo test -p kevera-core prompt::estimator` 转绿；`cargo fmt` + `cargo clippy --all-targets --all-features -- -D warnings`。

**验证**：估算器纯函数、无 I/O、无状态；既有 173 个测试不受影响（`cargo test` 全绿）。

## Task 2: 预算模型与预算化历史投影（截断）

**目标**：ST `populateChatHistory`/`canAfford` 的 Kevera 等价物：强制项（锚点 + 模块 + 注入 + 当前输入）必须放得下，否则显式失败；历史按"从最新到最旧"装填，放不下的最旧消息丢弃并在 inspection 中标注。

**步骤：**

1. 新建 `rust/src/prompt/budget.rs`：

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PromptBudgetSpec {
    pub context_window_tokens: u64,
    pub response_reserve_tokens: u64,
}
pub(crate) struct BudgetedHistory {
    pub kept: Vec<CanonicalMessage>,      // 旧→新（组装顺序）
    pub dropped_message_count: usize,
    pub dropped_estimated_tokens: u64,
}
pub(crate) fn select_history_within_budget(
    projected: &[CanonicalMessage],       // 旧→新
    current_turn_message_id: Option<&str>,// 本轮消息：归强制项，永不参与丢弃
    remaining_tokens: u64,
) -> BudgetedHistory;
```

   算法：先剥离当前轮消息——`current_turn_message_id` 命中 `source_message_id` 的消息归强制项（不计入历史预算）；未提供 ID 时**位置回退**：`projected` 最末一条视为当前轮（现状三条生成路径的当前轮消息均为末位完整消息，见 Task 3 核实记录）。其余历史从最新端倒序累计 `estimate_parts_tokens`（含图片平估），装入 `remaining_tokens` 允许的最大前缀（保留至少 0 条）；返回时恢复旧→新顺序。
2. `rust/src/error.rs` 新增变体 `CoreError::prompt_budget_exceeded(user_message)`；`display/user_message` 映射为 "Prompt 配置超出上下文预算：请提高上下文窗口、降低响应预留或精简 prompt 模块。"（对应 ST `TokenBudgetExceededError` 的用户可见行为，见审计 §13.3）。
3. **先写测试（red）**：
   - `empty_history_keeps_nothing_and_drops_zero`；
   - `history_fits_entirely_when_budget_generous`：3 条小消息全保留、dropped=0；
   - `oldest_messages_dropped_first`：预算只够 2/3 条 → kept 为最新 2 条、dropped=1、顺序旧→新；
   - `zero_remaining_budget_drops_all_history`；
   - `current_turn_message_never_dropped_even_when_over_budget`：预算仅容 1 条 → kept 恰为当前轮那条、其余全丢弃（dropped 计数不含当前轮）；
   - `current_turn_falls_back_to_last_message_when_id_absent`；
   - `image_bearing_history_truncates_earlier`：同预算下含图历史比纯文本历史保留条数更少（1024/图生效）；
   - `budget_exceeded_error_is_user_facing`：`CoreError::prompt_budget_exceeded` 的 user_message 非空且可读。
4. 转绿 + fmt + clippy。

**验证**：截断只发生在 budget 层；`ContextProjection::project` 不动（全量投影职责不变，审计 §15.3 的缺口由本层关闭）。

## Task 3: 预算接线（Core 状态 + 生成链路 + FRB + Provider 设置 UI）

**目标**：预算成为生成链路参数；未配置时行为与现状完全一致（不截断、不报错）——安全滚动发布。

**步骤：**

1. `CoreInner`（`rust/src/generation.rs:80` 附近）增加 `prompt_budget: Mutex<Option<PromptBudgetSpec>>`，构造为 `None`。
2. `generation.rs:719-728` 的 build prompt 路径改造：
   - **当前轮消息显式识别（Preview/Generation 截断一致性的关键）**：三条生成路径（`start_generation` / `regenerate_assistant` / `edit_user_message_and_regenerate`）当前轮用户消息都已入库并位于 `projected.messages` 末位，而 `launch_generation_session`（generation.rs:589）以 `assemble_prompt(&conversation_id, "", None)` 调用。改造：`StartedGeneration`（storage/generation.rs:13）增加 `current_turn_user_message_id: Option<String>`——start 路径 = 新入库消息 id；regenerate 路径 = stage_a 已在 mutation.rs:316-334 解析的 `user_message_id`（透出）；edit+regen = 编辑消息 id（入参）——`assemble_prompt` 由此拿到显式 ID 传入 budget 层归强制项。**注意语义陷阱**：`assemble_prompt` 现有第三参是"投影时跳过该消息"（生产路径从未使用，恒 `None`，仅测试使用 `ContextProjection::project` 的跳过能力），新参数必须改为"留在历史内且归强制项"，否则传 ID 会把当前轮消息整个从投影中剔除。`ContextProjection::project` 自身签名不动（其跳过参数仅测试使用），组装路径恒传 `None` 给投影。
   - 预算为 `None` → 现行为（全量历史，模块组装照旧；当前轮 ID 仅影响 inspection 标注，不改变输出）；
   - 预算为 `Some(spec)` → 计算强制项成本（system/character/persona/scenario/模块/示例对话/当前轮消息——含其图片平估），`available = context - response_reserve - 强制项`；`available` 不足强制项 → `Err(CoreError::prompt_budget_exceeded(...))`（在三个入口统一经既有 Failed 事件路径上报，不新增事件类型）；否则 `select_history_within_budget` 截断。preview 侧 `inspect_prompt` 的草稿文本同样计入强制项（现状语义保持），两侧截断决策同源。
3. FRB（`rust/src/api/core.rs`）：

```rust
pub fn configure_prompt_budget(
    &self,
    context_window_tokens: Option<u64>,
    response_reserve_tokens: Option<u64>,
) -> Result<(), CoreError>;   // None → 清除预算；校验 reserve < window 且两者 > 0
```

4. 运行 `flutter_rust_bridge_codegen generate`（命令以 `docs/plans/2026-09-03-phase14-ccv3-card-interop.md` Task 1 同款流程为准）。
5. Flutter：`lib/settings/provider_settings_dialog.dart` 增两个数值输入（上下文窗口 tokens、响应预留 tokens，留空=不限制）；值持久化进既有 provider 设置存储（与 base_url/model 同级），启动时回放 `configure_prompt_budget`。
6. **先写测试（red）**：
   - Rust：`generation_without_budget_sends_full_history`（对照现状快照）；`generation_with_budget_truncates_oldest`（mock provider 断言 messages 数量）；`mandatory_over_budget_fails_generation_with_user_message`；
   - FRB 参数校验：`reserve_not_less_than_window_rejected`、`zero_values_rejected`；
   - Widget 测试：provider 设置对话框两输入出现、可留空、非法值有提示。

**验证**：`cargo test` + `flutter test` 全绿；mock provider 场景下端到端断言截断生效。

## Task 4: Schema 迁移——layout 表与模块新列

**目标**：布局成为唯一排序权威（锚点+模块同列），消灭 ST 式 enabled/排序分裂（审计 §16.2.1），模块获得 role/placement/depth/triggers 四个新维度。

**步骤：**

1. `rust/src/storage/schema.rs` 迁移（沿用既有 `PRAGMA table_info` 探测式迁移风格）：

```sql
CREATE TABLE IF NOT EXISTS prompt_preset_layout (
  preset_id TEXT NOT NULL REFERENCES prompt_presets(id) ON DELETE CASCADE,
  entry_kind TEXT NOT NULL CHECK(entry_kind IN ('anchor','module')),
  entry_id TEXT NOT NULL,
  position INTEGER NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1,
  UNIQUE(preset_id, position)
);
ALTER TABLE prompt_preset_modules ADD COLUMN role TEXT NOT NULL DEFAULT 'system';
ALTER TABLE prompt_preset_modules ADD COLUMN placement INTEGER NOT NULL DEFAULT 0;  -- 0=relative, 1=in_chat
ALTER TABLE prompt_preset_modules ADD COLUMN injection_depth INTEGER NOT NULL DEFAULT 4;
ALTER TABLE prompt_preset_modules ADD COLUMN triggers_json TEXT NOT NULL DEFAULT '[]';
```

   锚点 id 固定集合：`system` / `character` / `persona` / `scenario` / `example_dialogue` / `chat_history`。锚点行 `enabled` 仅对 `example_dialogue` 有 UI 语义（其余恒 1，DB 层不强制）。
2. 数据迁移：对每个 preset 构建默认布局 = 现固定组装顺序（审计 §15.2）：`system, character, persona, scenario, module_1..module_n（按旧 position 升序）, example_dialogue, chat_history`。旧 `prompt_preset_modules.position` 列保留但从读取路径移除权威性（只读 layout）。
3. **先写测试（red）**（`rust/src/storage/tests.rs` 或新 `prompt_layout_tests`）：
   - `migration_builds_default_layout_for_existing_preset`：建旧库（含 2 模块）→ 跑迁移 → layout 恰 6+N 行、顺序符合上表、模块 entry_id 对应模块 id；
   - `fresh_database_has_default_layout_for_new_preset`；
   - `module_new_columns_have_defaults`：role=system / placement=0 / depth=4 / triggers=[]；
   - `layout_position_unique_violation_rejected`（DB 约束生效）；
   - `delete_preset_cascades_layout`。
4. 转绿 + fmt + clippy。

**验证**：`docs/sillytavern_prompt_manager_audit.md` §17.1.2「锚点顺序可配」从此有了存储载体；round-trip 由 Task 6 的 CRUD 测试兜住。

## Task 5: 配置解析 V2 与 PromptAssembler V2

**目标**：布局驱动组装 + 模块 role + 条件触发 + in-chat 深度注入。算法语义在 Kevera 侧重新定义（吸收 ST 语义、明确简化，审计 §6/§17.1.3）：

- **相对条目**：按 layout 顺序逐条 push；模块以其 `role` 进入消息流（不再是隐式 system）。
- **chat_history 锚点**：展开为预算化历史 + 当前用户输入（输入固定在锚点尾部，ST 同构，模块排在锚点后即天然 PHI/post-history instructions）。
- **in-chat 模块**（placement=1）：对**截断后**的保留窗口应用（注入计入强制项预算、永不被截断丢弃——与 ST 相反的可预期性取舍，写入决策表）：
  - depth 计数方向：从最新消息起，depth=0 → 最后一条消息之后；depth=1 → 最后一条之前；depth=N → 第 N 新消息之前；
  - 同 (depth, role) 的多个模块按 layout 顺序合并为单条消息（`\n` join，ST 合并语义）；
  - 同 depth 不同 role 的消息顺序：`assistant → user → system`（自上而下；ST 代码实测语义，审计附录 B）；
  - depth 上限 64（UI 与解析层双重钳制；无 ST 的万级空循环问题，审计 §16.2.6）；
  - depth 超过保留消息数 → 插到窗口最顶端（最旧侧）。
- **触发过滤**：`triggers_json` 空数组 = 全部生成类型；否则仅列出的类型生效。当前类型集：`normal`（start_generation）/ `regenerate` / `edit_regenerate`。字符集开放（未来 continue/impersonate 直接加值，不改 schema）。
- **强制项超预算**：沿用 Task 2/3 的 `prompt_budget_exceeded`。

**步骤：**

1. `rust/src/prompt/mod.rs` 类型升级：

```rust
pub(crate) enum LayoutEntryKind { Anchor(AnchorId), Module(String) }
pub(crate) enum AnchorId { System, Character, Persona, Scenario, ExampleDialogue, ChatHistory }
pub(crate) struct LayoutEntry { pub kind: LayoutEntryKind, pub enabled: bool }
pub struct CustomPromptModule {
    /* 既有字段 */
    pub role: ModuleRole,          // System | User | Assistant
    pub placement: ModulePlacement,// Relative | InChat
    pub injection_depth: u32,      // 钳制 0..=64
    pub triggers: Vec<String>,     // 空 = 全部
}
pub(crate) struct PromptConfiguration { /* 既有字段 */ pub layout: Vec<LayoutEntry> }
```

   `resolve_prompt_configuration`（prompt_library.rs:16）改读 layout（模块行从 modules 表取字段、顺序从 layout 取）；触发类型由 build path 传入（`start_generation`→`normal` 等，经 `assemble` 新参数 `generation_kind: &str`）。
2. `rust/src/prompt/assembler.rs`：`PromptAssembler::assemble_v2(configuration, projected, current_user_input, generation_kind, budget: Option<PromptBudgetSpec>) -> Result<PromptAssembly, CoreError>`；旧 `assemble` 删除（调用点唯一：generation.rs:723，直接替换；`preview_prompt` 同步换用）。`PromptInspectionEntry` 增字段：`estimated_tokens: u64`、source 增 `Module { id: String }` 变体、新增 `Truncated { dropped: usize }` 条目（置于 history 展开处）。
3. **先写测试（red）**（`assembler.rs #[cfg(test)]`，全部纯函数级）：
   - `default_layout_reproduces_legacy_order`：默认 layout 的输出与旧 assemble 输出逐条相等（回归锚，旧测试 `prompt.rs` 3 个用例迁移过来后必须原样通过）；
   - `module_role_user_enters_message_stream`：role=User 模块产生 user 消息；
   - `layout_reorder_moves_anchor`：charDescription（character 锚点）拖到 chat_history 之后 → 输出顺序变化；
   - `trigger_empty_applies_to_all_kinds`、`trigger_normal_only_skipped_on_regenerate`；
   - `in_chat_depth_zero_after_last_message`：depth=0 模块消息位于最后一条历史之后、当前输入之前；`in_chat_depth_two_before_second_newest`；
   - `same_depth_same_role_modules_merge_with_layout_order`：两模块内容 `\n` join 成一条；
   - `same_depth_role_order_is_assistant_user_system`；
   - `depth_beyond_window_clamps_to_top`；
   - `depth_over_64_rejected_at_parse`（invalid_input）；
   - `injections_survive_zero_history_budget`（历史全截断、注入仍在）；
   - `truncated_inspection_entry_reports_dropped_count`。
4. `generation.rs` 接线替换 + 既有集成测试修复（`regenerate_assistant_replaces_response_and_uses_latest_prompt_config` 等继续通过）。
5. 转绿 + fmt + clippy。

**验证**：组装语义全部有纯函数测试锚定；每条语义都标注了与 ST 的取舍差异（决策表）。

## Task 6: 存储 CRUD 扩展 + FRB 视图

**目标**：布局与模块新维度全链路可读写。

**步骤：**

1. `rust/src/storage/prompt_library.rs` 扩展：
   - `update_custom_prompt_in_preset` 增 role/placement/injection_depth/triggers 参数（triggers 存 JSON 数组，去重、未知值拒绝或原样保留？——**拒绝**，`invalid_input`，避免脏数据）；
   - 新 `reorder_preset_layout(preset_id, ordered_ids: Vec<String>)`：整体替换 position（事务内 DELETE+重插或 UPDATE 位置；entry 由 `anchor:<id>` / `module:<id>` 字符串寻址）；position 连续性 1..=N；
   - `set_layout_entry_enabled(preset_id, entry, enabled)`（仅 example_dialogue 锚点与模块接受，其余锚点返回 invalid_input）；
   - `create_prompt_preset` / `duplicate_prompt_preset` / `get_prompt_preset` / `resolve_prompt_configuration` 全部覆盖 layout（duplicate 深拷贝布局行）；
   - `add_custom_prompt_to_preset`：新模块插到 layout 中 chat_history 锚点之前（PHI 语义位置）。
2. FRB（`rust/src/api/core.rs`）：`PromptPresetView` / `CustomPromptModuleView` 增字段；新增 `LayoutEntryView { kind, id, label, enabled, role?, placement?, depth?, triggers? }`；`reorder_prompt_preset_layout` / `set_prompt_layout_entry_enabled` 暴露。跑 codegen。
3. **先写测试（red）**：
   - `reorder_round_trips`（读→改序→读，位置连续且集合不变）；
   - `reorder_with_unknown_entry_rejected`；
   - `duplicate_preset_copies_layout_rows`；
   - `module_update_persists_all_new_fields`；
   - `unknown_trigger_value_rejected`；
   - `anchor_toggle_rejected_for_system`（enabled 语义边界）。
4. 转绿 + fmt + clippy。

**验证**：单一排序权威（layout 表）经 round-trip 测试锁定；FRB 视图字段与 Rust 侧一一对应。

## Task 7: Flutter 编辑器与预览升级

**目标**：preset 编辑器成为布局编辑器（锚点+模块同列拖拽），preview 成为带预算语义的检查器。

**步骤：**

1. `lib/rp/prompt_settings_page.dart`（`_PromptPresetEditorPageState`）：
   - 模块区与固定区合并为单一 `ReorderableListView.builder`：数据源 = layout entries（锚点行与模块行混排）；锚点行视觉区分（图标+浅底、拖拽手柄可用），模块行显示 role 徽标、placement 徽标（`In-chat @ N`）、trigger 徽标（非空时显示类型列表）；
   - 拖拽落定 → 调 `reorder_prompt_preset_layout`（乐观更新 + 失败回滚）；
   - `example_dialogue` 锚点行提供开关（调 `set_prompt_layout_entry_enabled`），其余锚点行无开关；
   - `_CustomPromptDialog` 增：role 单选（System/User/Assistant）、placement 开关（相对/In-chat）、depth 数字输入（0-64，placement=in_chat 时可见）、triggers 多选（normal/regenerate/edit_regenerate，默认全空=全部）；
   - 预设级"上下文预算"入口复用 provider 设置两值，编辑器顶部显示当前预算与"未限制"状态提示。
2. `lib/rp/prompt_preview_page.dart`：
   - entry 卡片增 role 徽标与估算 tokens；出现 `Truncated` 条目时顶部横幅（"已截断 N 条最旧消息"）；preview 走 `preview_prompt`（已带预算）。
3. **先写测试（red）**（widget tests，模式沿用既有 `test/`）：
   - `preset_editor_renders_mixed_anchor_and_module_rows`；
   - `drag_reorder_invokes_fr_reorder_and_updates_list`（fake api）；
   - `module_dialog_validates_depth_range`；
   - `module_dialog_in_chat_fields_hidden_when_relative`；
   - `preview_shows_truncation_banner_and_role_badges`。
4. `dart format lib/ test/`、`flutter analyze`、`flutter test`。

**验证**：UI 不引入任何新状态源（一切经 FRB 读回）；锚点不可删除只可排序，杜绝 ST 式 marker 复制进 preset 的债务（审计 §16.2.4）。

## Task 8: 回归、文档与提交

**步骤：**

1. 全量回归门（与 Phase 13 相同口径）：
   - `cargo fmt --check` / `cargo test` / `cargo clippy --all-targets --all-features -- -D warnings`
   - `dart format --output=none --set-exit-if-changed lib/ test/` / `flutter analyze lib/ test/` / `flutter test`
   - `./gradlew :app:testDebugUnitTest`
   - `flutter build apk --release --target-platform android-arm64 --split-per-abi`
2. `docs/project.md` 增 Phase 15 段落（milestone 列表 + 验证记录），口径复用 Phase 13 段落样式。
3. 审计报告 `docs/sillytavern_prompt_manager_audit.md` 不改动（它是研究基线文档）。
4. 提交拆分建议（每 task 一个 commit，消息前缀沿用仓库惯例）：

```bash
git add rust/src/prompt/ rust/src/lib.rs
git commit -m "feat(prompt): split prompt module and add heuristic token estimator"
# ... Task 2-7 各自独立 commit
git add docs/project.md
git commit -m "docs: record Phase 15 prompt engine v2 validation results"
```

---

## 风险与决策记录（实现者须知）

| 决策点 | 本计划选择 | 备选 | 依据 |
| --- | --- | --- | --- |
| Token 估算 | 启发式（CJK=1/字，其余 4:1，+4/消息，向上取整） | tiktoken-rs / 服务端 tokenizer | 移动端零新依赖；保守高估使截断偏早（方向安全）；真实 usage 回填校准留待后续（审计 §13.4/§16.2.6） |
| 预算默认态 | 未配置=不截断（现状行为） | 默认 32k | 安全滚动发布；显式 opt-in 才改变行为 |
| 强制项语义 | 锚点+模块+示例+注入+当前输入计入强制项；超限→用户可读错误 | 静默丢弃模块 | ST 同语义（审计 §13.3）；静默丢内容不可接受 |
| 布局存储 | 独立 `prompt_preset_layout` 表，唯一排序权威 | `prompt_presets` JSON 列 | DB 级 UNIQUE(position) 保证；模块表结构不动；旧列保留不读，避免双写 |
| enabled 归属 | 模块行与 example_dialogue 锚点行；拒绝其他锚点 toggle | ST 式 prompt_order.enabled 全量 | 审计 §16.2.1 拒绝 split-brain；锚点恒在保证组装可解释 |
| in-chat order | 同 (depth,role) 按 layout 顺序合并；同 depth 角色序 assistant→user→system | ST 全域 injection_order | 审计 §17.1.3 建议砍 order 全域；ST 实测角色序（附录 B） |
| 注入 vs 截断 | 注入计入强制预算、作用于截断后窗口 | 注入后截断（ST 行为） | 注入永不被静默丢弃，可预期性优先；差异已对照审计 §6 |
| current 输入归属 | chat_history 锚点尾部 | 独立锚点 | ST 同构；锚点后模块即 PHI |
| depth 上限 | 64（解析+UI 双钳制） | ST 的 10000 | 审计 §16.2.6 万级空循环是反例 |
| triggers 存储 | 模块行 JSON 字符串数组，未知值拒绝 | 封闭枚举 | 未来 continue/impersonate 免迁移；拒绝脏数据保测试可信 |
| 旧 assemble | 直接删除替换 | 保留 v1 并存 | 调用点唯一；`default_layout_reproduces_legacy_order` 回归锚替代并存复杂度 |
| FRB 传参 | 预算独立 `configure_prompt_budget` | 并入 configure_open_ai_compatible | 预算是生成语义不是 provider 线协议；provider 配置已多次变更签名，避免耦合 |

**YAGNI 边界（明确不做）**：per-conversation 运行时注入（Author's Note / /inject 等价物）、ST preset JSON 导入导出兼容、dry-run 生成式预览（`preview_prompt` 已是纯函数式）、usage 回填校准估算器、角色卡 override / forbid_overrides（等 Phase 14 CCv3 落地后的 note 字段需求）、相邻同 role squash、真实 tokenizer、per-character 布局（ST 实际也只有 global 哑元，审计 §3.2）。

**依赖链**：Task 1 → 2 → 3 → 4 → 5 → 6 → 7 → 8（严格顺序；Task 4 起依赖 Task 1 的估算器与 Task 2 的错误变体）。

**已知外部依赖**：Phase 14（CCv3 interop）与本计划无代码交集（其 `rust/src/card/` 纯解析层 vs 本计划 `rust/src/prompt/` + schema 扩展），可并行开发；schema 迁移函数都遵循探测式幂等风格，合并顺序无冲突面。

---

## 实施后修订记录（2026-09-03 评审 + 修复轮）

Phase 15 主体实现随 `853dd8e..d02d516` 系列提交落地。实现与计划的关键差异与本轮修复如下，供后续 phase 决策参考。

### 评审问答轮的四个设计决策（已全部按此实施）

1. **图片计费**：`IMAGE_TOKEN_ESTIMATE = 1024`（各主流视觉模型单图消耗的上界量级），不依赖 `width/height`（canonical 部件中为 `Option`，按尺寸计费不可靠）。
2. **当前输入边界**：三条生成路径均以显式 `user_message_id` 归强制项（`StartedGeneration` 透出；regenerate 路径复用 stage_a 已解析的 ID），位置推断仅作回退。旧"投影时跳过该消息"语义保持仅测试使用，生产路径恒传 `None` 给投影。
3. **预算归属**：按 Provider 分桶存储（`StoredProviderConfig.contextWindowTokens/responseReserveTokens`），启动 / 保存 / 会话内切换三处回放 `configurePromptBudget`。
4. **编辑器交互**：紧凑卡片 + 弹窗编辑（锚点/模块统一 `ReorderableListView`）。

### 与计划的偏差（有意为之，已记录）

- **triggers 语义**：计划原文为 ST 式生成类型门控（normal/continue/impersonate…）；实现改为**关键词触发**（对当前轮用户输入做大小写不敏感的子串匹配，空列表 = 恒触发）——语义上更接近迷你 World Info，且 `project.md` 已如实记录为 "trigger words"。原 `_generation_kind` 死参数已在评审修复轮删除；若未来需要生成类型门控，应作为模块的独立字段引入而非复用 triggers。
- **同 (depth, role) 合并**：计划吸收 ST 合并语义；实现为逐模块独立消息（更可预期，token 成本略高）。如需合并属后续优化。

### 评审修复轮（8 项，全部完成）

| # | 级别 | 修复 |
|---|---|---|
| 1 | 🔴 | in-chat 模块注入排序改以 layout 表为唯一权威（旧 `position` 列仅作缺失回退） |
| 2 | 🔴 | `system` / `chat_history` 锚点不可禁用：存储层 toggle 拒绝（禁用方向）+ schema 自愈迁移 + UI 锁图标 |
| 3 | 🟡 | 触发词匹配大小写不敏感（输入与触发词双侧 lowercase） |
| 4 | 🟡 | 删除 `_generation_kind` 死参数及其调用链（偏差记录见上） |
| 5 | 🟡 | 预算截断透出到 prompt 预览：inspection 新增 `HistoryTruncation` source，预览页渲染琥珀色横幅（位于最旧保留消息之前） |
| 6 | 🟢 | 移除 estimator / budget 模块残留的 `#![allow(dead_code)]` |
| 7 | 🟢 | 深度上限 64：存储 add/update 写入校验 + UI 钳制（`MAX_INJECTION_DEPTH` 常量单一来源） |
| 8 | 🟢 | 本计划与审计报告入库跟踪（git），偏差与决策全部留痕 |
