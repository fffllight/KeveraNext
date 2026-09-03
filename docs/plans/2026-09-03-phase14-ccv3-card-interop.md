# Phase 14: SillyTavern CCv3 Character Card Interop Implementation Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** 按 `docs/sillytavern_character_card_v3_audit.md` §22.1 Must 集实现 CCv3 角色卡的 JSON/PNG 导入导出（含 greeting 域扩展与 raw payload 保留），不实现 marker 系统、World Book、CHARX/BYAF/YAML、宏引擎、高级字段运行时（system_prompt/PHI/depth_prompt 仅存 raw）。

**Architecture:** 三层：`rust/src/card/`（纯解析：PNG tEXt 双 chunk 读写 + v1/v2/v3 归一化 + 导出序列化，无 I/O、无 SQLite）→ `storage` 扩展（`characters` 表新列 + raw blob 行 + 迁移）→ `api/core.rs` 新 FRB 函数（bridge 保持薄，Flutter 传路径/字节、Rust 返回视图）。raw payload 采用审计 §21 Strategy B 受限版：导入存原文，导出时已知字段由 domain 覆盖、未知字段原样透传。

**Tech Stack:** Rust（rusqlite 迁移、`png` 新依赖解析/写 tEXt chunk、既有 serde/serde_json/base64）、flutter_rust_bridge 2.13（codegen）、Flutter（RP 库导入导出入口 UI 最小化）。

**关键参考（先读）:**
- 审计报告 `docs/sillytavern_character_card_v3_audit.md`：§4 信封、§5 字段表、§14 导入管线、§15 导出管线、§16 round-trip、§22 范围
- 惯例源：`rust/src/storage/schema.rs:97-180`（列迁移模式）、`rust/src/storage/prompt_library.rs:156-260`（CRUD 惯例）、`AGENTS.md` #23/#24（FRB 薄桥）、#39-#44（验证/提交纪律）

**约束红线（来自任务书与 AGENTS.md）:**
- PNG 解析**必须**：`ccv3` 优先、`chara` 回退；写双 chunk（`chara` 原样 + `ccv3` 重信封）；v1/v2/v3 三态兼容（ST 经 `/edit` 的卡是 v2 信封）
- 未知字段不丢弃（Strategy B）；`group_only_greetings`/`nickname`/decorator/extension **只保存不解释**
- 不自动执行任何 extension 数据；导入的卡是 untrusted input（大小限制、路径规范化）
- 单次迁移内完成 schema 变更；`update_character` 签名扩展须同步 FRB 与调用点
- Flutter 侧不做导入逻辑，只传文件引用；不跨 FFI 传大 base64（导出 PNG 走文件路径）

---

## 背景：数据形态速览（实现者必读）

**导入的 wire JSON（三种信封，归一化到内部 `CardData`）：**

```text
V3: {"spec":"chara_card_v3","spec_version":"3.0","data":{...}}
V2: {"spec":"chara_card_v2","spec_version":"2.0","data":{...}}  ← ST /edit 后的常态
V1: {"name":"...","description":"...","first_mes":"...", ...}  ← 无 data
```

**PNG tEXt：** keyword `ccv3`（优先）或 `chara`，值 = base64(UTF-8 JSON)。写时双写两个 chunk。

**导出 JSON：** `spec:"chara_card_v3"` + `spec_version:"3.0"` + `data`（从 raw merge domain 字段）+ 顶层 V1 镜像（兼容惯例，审计 §15）。

**SQLite 新增（迁移）：** `characters` 加 `first_message TEXT NULL`、`alternate_greetings_json TEXT NOT NULL DEFAULT '[]'`、`card_image_asset_id TEXT NULL REFERENCES assets(id) ON DELETE SET NULL`；新表 `character_card_raw`（见 Task 3）。

---

### Task 1: PNG tEXt chunk 读写模块（纯函数）

**Files:**
- Create: `rust/src/card/png_text.rs`
- Test: `rust/src/card/png_text.rs`（`#[cfg(test)]` 内联，对齐 storage 模块惯例）

**Step 1: 写失败测试**

```rust
// rust/src/card/png_text.rs
#[cfg(test)]
mod tests {
    use super::*;

    // 1×1 白色 PNG（IHDR+IDAT+IEND 最小集），测试内手工构造或内嵌常量
    const MINIMAL_PNG: &[u8] = include_bytes!("testdata/minimal.png");

    #[test]
    fn read_prefers_ccv3_over_chara() {
        let card_json = br#"{"spec":"chara_card_v3","spec_version":"3.0","data":{"name":"A"}}"#;
        let png = write_card_chunk(
            write_card_chunk(MINIMAL_PNG.to_vec(), "chara", br#"{"name":"old"}"#).unwrap(),
            "ccv3",
            card_json,
        )
        .unwrap();
        let (keyword, payload) = read_card_chunk(&png).unwrap();
        assert_eq!(keyword, "ccv3");
        assert_eq!(payload, card_json);
    }

    #[test]
    fn read_falls_back_to_chara() { /* 只写 chara，断言读回 chara */ }

    #[test]
    fn read_missing_chunk_errors() {
        assert!(read_card_chunk(MINIMAL_PNG).is_err());
    }

    #[test]
    fn write_replaces_existing_chunks() {
        // 写 chara+ccv3 两次，重写后 read_card_chunk 只见新值
    }

    #[test]
    fn rejects_chunk_crc_mismatch() { /* 构造坏 CRC，断言 Err */ }

    #[test]
    fn rejects_truncated_png() { /* 截断 buffer，断言 Err */ }
}
```

**Step 2: 跑测试确认失败**

Run: `cargo test -p kevera_next png_text`（crate 名以 `rust/Cargo.toml` `[package] name` 为准，先查）
Expected: FAIL — 模块不存在（先建空 `png_text.rs` + `mod.rs` 让编译过，函数未实现→测试编译失败也算预期失败）

**Step 3: 实现最小代码**

```rust
// rust/src/card/png_text.rs
use crate::error::CoreError;

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];

/// 读卡 chunk：ccv3 优先，chara 回退。返回 (keyword, 原始 JSON 字节)。
pub fn read_card_chunk(png: &[u8]) -> Result<(String, Vec<u8>), CoreError> {
    // 1. 校验 PNG signature
    // 2. 遍历 chunk：读 length(4BE) + type(4) + data + crc(4)
    // 3. 对 tEXt chunk：CRC 校验（png crate 或手写 crc32）→ 解析 keyword\0 text
    // 4. 收集第一个 ccv3 与第一个 chara（keyword 匹配大小写不敏感，对齐 ST findIndex）
    // 5. ccv3 有则返回 (ccv3, text)，否则 chara，否则 Err
    // 错误一律走 CoreError（新增 variant，见下）
    todo!()
}

/// 写卡 chunk：删除既有 chara/ccv3 tEXt，插入新 chunk（IEND 前）。
pub fn write_card_chunk(mut png: Vec<u8>, keyword: &str, json: &[u8]) -> Result<Vec<u8>, CoreError> {
    // 1. 校验 signature
    // 2. 重组 chunk 列表：跳过旧 chara/ccv3 tEXt，其余原样（含 CRC 重算）
    // 3. 在 IEND 前插入新 tEXt：keyword\0 + base64(json)（对齐 ST：值是 base64 编码的 JSON）
    todo!()
}
```

实现要点：
- **用 `png` crate 还是手写？** 优先手写（<150 行）：chunk 布局极简单，`png` crate 对 tEXt 写入支持不全。CRC32 用简单查表实现（PNG 用标准 zlib CRC32）。项目已有 `imagesize` 不含 chunk API，**需新增 `crc32fast` 依赖**（或内联 40 行查表，避免新依赖——实现者二选一，计划默认内联）
- `CoreError` 新增 `CardParse(String)` variant（`rust/src/error.rs`，注意 FRB 可见性——若 error.rs 未导出到 api，用既有通用 variant）
- 测试用 `MINIMAL_PNG`：用 Python/zlib 生成一个 1×1 PNG 存 `rust/src/card/testdata/minimal.png`（生成脚本一次性，不入库）

**Step 4: 跑测试确认通过**

Run: `cargo test png_text`
Expected: PASS（6/6）

**Step 5: fmt + clippy + commit**

```bash
cargo fmt && cargo clippy -p <crate> -- -D warnings
git add rust/src/card/ rust/src/error.rs
git commit -m "feat(card): PNG tEXt card chunk read/write with ccv3 precedence"
```

---

### Task 2: CCv3 JSON 解析归一化（v1/v2/v3 → CardData）

**Files:**
- Create: `rust/src/card/model.rs`、`rust/src/card/parse.rs`
- Modify: `rust/src/card/mod.rs`

**Step 1: 写失败测试（含三信封 + 宽容性矩阵）**

```rust
// rust/src/card/parse.rs 底部
#[cfg(test)]
mod tests {
    use super::*;

    const V3: &str = r#"{"spec":"chara_card_v3","spec_version":"3.0","data":{
        "name":"Sera","description":"A guard","personality":"brave","scenario":"night",
        "first_mes":"Halt!","alternate_greetings":["Who goes?"],
        "mes_example":"<START>\n{{user}}: hi\n{{char}}: hello",
        "system_prompt":"","post_history_instructions":"",
        "creator_notes":"by X","tags":["a"],"creator":"X","character_version":"1",
        "creator_notes_multilingual":{"en":"by X"},"group_only_greetings":[],
        "source":["https://example.com"],"creation_date":1700000000,
        "unknown_future_field":{"any":1}}}"#;

    #[test]
    fn parses_v3_with_unknown_fields() {
        let card = parse_card(V3.as_bytes()).unwrap();
        assert_eq!(card.name, "Sera");
        assert_eq!(card.first_message.as_deref(), Some("Halt!"));
        assert_eq!(card.alternate_greetings, vec!["Who goes?".to_string()]);
        assert!(card.raw.len() > 0); // 原文保存，未知字段在内
    }

    #[test]
    fn parses_v2_envelope() { /* spec=chara_card_v2 同结构 */ }

    #[test]
    fn parses_v1_flat() { /* 无 data/name-only，first_mes 等从顶层取 */ }

    #[test]
    fn rejects_missing_name() { /* data 存在但 name 缺 → Err */ }
    #[test]
    fn rejects_missing_data_for_v3() { /* spec 声明 v3 但无 data → Err */ }
    #[test]
    fn tolerates_null_and_empty_strings() { /* description=null/"" → 空串 */ }
    #[test]
    fn example_dialogue_parses_start_blocks() { /* <START> 分块 → Vec<(Role, String)> */ }
}
```

**Step 2: 确认失败**

Run: `cargo test parse`
Expected: FAIL

**Step 3: 实现**

```rust
// rust/src/card/model.rs
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardData {
    pub name: String,
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub first_message: Option<String>,
    pub alternate_greetings: Vec<String>,
    /// 解析后的 mes_example 块（导入 → ExampleDialogueTurn 的中间态）
    pub example_blocks: Vec<ExampleBlock>,
    pub tags: Vec<String>,
    pub creator: String,
    pub creator_notes: String,
    pub character_version: String,
    /// 规范未定字段的原始 JSON（Strategy B 的 raw 面）
    pub raw: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExampleBlock {
    pub turns: Vec<(ExampleRole, String)>, // User / Character
}
```

```rust
// rust/src/card/parse.rs — 解析策略
// 1. serde_json::Value 整体解析（不用严格 derive：未知字段必须保留）
// 2. 信封判定：spec 字段存在 → v2/v3 取 data；不存在且顶层有 name → v1
// 3. 字段提取一律 Value::as_str/as_array + null 容忍（对标 ST readFromV2 宽容度）
// 4. spec 校验：拒绝 spec 存在但 data 非 object（对齐 ST validator 信封级）
// 5. name 缺失/非 string → Err（ST 导入也强 name）
// 6. mes_example → split("<START>") + 说话人行 "{{user}}:"/"{{char}}:" 解析
// 7. raw = 整个原始 Value 原样存（导出 merge 用）
```

注意：**不**用 serde derive 反序列化 `CardData`（会丢未知字段），手工从 `Value` 提取——这是 round-trip 无损的关键。

**Step 4: 测试通过**

Run: `cargo test parse` → PASS

**Step 5: commit**

```bash
git add rust/src/card/
git commit -m "feat(card): tolerant v1/v2/v3 envelope parsing with raw preservation"
```

---

### Task 3: SQLite 迁移 + storage 层（greeting 列 + raw 表）

**Files:**
- Modify: `rust/src/storage/schema.rs`（迁移）、`rust/src/storage/prompt_library.rs`（CRUD 扩展）
- Modify: `rust/src/prompt.rs`（`Character` 域结构 + `CharacterPrompt`）、`rust/src/api/core.rs`（`CharacterView` + FRB 签名）
- Test: `rust/src/storage/tests.rs`

**Step 1: 写失败测试**

```rust
// rust/src/storage/tests.rs 追加
#[test]
fn character_card_migration_and_roundtrip() {
    let directory = tempfile::tempdir().unwrap();
    let storage = Storage::open(directory.path()).unwrap();

    // 旧库升级路径：先建旧 schema 写一行，再 open 新版本？——
    // 简化：直接验证新列存在且旧 API 不变
    let c = storage.create_character("Hero", "Courageous").unwrap();
    assert_eq!(c.first_message, None);
    assert!(c.alternate_greetings.is_empty());

    let updated = storage
        .update_character_full(
            &c.id,
            "Hero",
            "Braver",
            Some("Halt!".to_owned()),
            vec!["Who?".to_owned()],
        )
        .unwrap();
    assert_eq!(updated.first_message.as_deref(), Some("Halt!"));

    // raw payload 写读
    storage.set_character_card_raw(&c.id, br#"{"spec":"chara_card_v3"}"#.to_vec()).unwrap();
    assert_eq!(storage.get_character_card_raw(&c.id).unwrap().unwrap(),
        br#"{"spec":"chara_card_v3"}"#.to_vec());
}

#[test]
fn character_raw_deleted_with_character() { /* 删角色 → raw 行级联 */ }

#[test]
fn migration_adds_columns_idempotent() {
    // 连续 open 两次（迁移幂等，对齐现有 last_activity_at_ms 测试写法）
}
```

**Step 2: 确认失败** — `cargo test character_card` FAIL

**Step 3: 实现**

`schema.rs` 迁移（对齐 L134-160 模式）：

```rust
// characters 表新列（PRAGMA table_info(characters) 检查后 ALTER）
// first_message TEXT NULL
// alternate_greetings_json TEXT NOT NULL DEFAULT '[]'
// card_image_asset_id TEXT NULL REFERENCES assets(id) ON DELETE SET NULL
// 新表（CREATE TABLE IF NOT EXISTS，天然幂等）：
// character_card_raw(
//   character_id TEXT PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
//   raw_json TEXT NOT NULL,          -- wire 原文（信封未知字段全量）
//   imported_at_ms INTEGER NOT NULL,
//   format TEXT NOT NULL)            -- 'json' | 'png'
```

`prompt.rs`：

```rust
pub struct Character {
    // 既有字段不变…
    pub first_message: Option<String>,
    pub alternate_greetings: Vec<String>,
}
```

`prompt_library.rs`：`create_character`/`update_character` 保持旧签名兼容（新参数走 `update_character_full`），行序列化扩展读写新列。

`core.rs`：`CharacterView` 加 `first_message: Option<String>`、`alternate_greetings: Vec<String>`；**同步修正所有调用 `update_character` 的 FRB 与 Flutter 调用点**（`lib/rp/` 下搜索）。

**Step 4: 全量回归**

Run: `cargo test -p <crate>`
Expected: 全 PASS（既有 `character_crud_and_cascade_null` 必须仍绿）

**Step 5: FRB codegen + commit**

```bash
flutter_rust_bridge_codegen generate
cargo fmt && cargo clippy -- -D warnings
git add rust/ lib/src/rust/
git commit -m "feat(storage): character greeting fields and card raw payload storage"
```

---

### Task 4: 导入管线（bytes → CardData → domain + raw）

**Files:**
- Create: `rust/src/card/import.rs`
- Modify: `rust/src/api/core.rs`（FRB `import_character_card`）
- Test: `rust/src/card/import.rs` 内联

**Step 1: 失败测试**

```rust
#[test]
fn import_json_card_persists_domain_and_raw() { /* temp Storage + JSON → 验证 domain 字段 + raw 保留 */ }

#[test]
fn import_png_card_reads_ccv3_first() { /* 用 Task1 函数造 PNG → 导入 → name 来自 ccv3 */ }

#[test]
fn import_rejects_oversized_payload() { /* >10MB JSON / chunk → Err，不落库 */ }

#[test]
fn import_name_collision_appends_suffix() { /* 对齐 ST getPngName：同名加 (2) 递增 */ }

#[test]
fn import_name_sanitized() { /* "A/B" → "A_B" 类清洗，文件名安全 */ }

#[test]
fn duplicate_import_replaces_or_renames() { /* 明确选定策略：与 ST 一致=覆盖同名，测试锁定 */ }
```

**Step 2-3: 实现**

```rust
// rust/src/card/import.rs
pub struct ImportResult { pub character_id: String, pub name: String, pub format: String }

/// 入参：文件字节 + 声明格式（FRB 层由 Flutter 按扩展名传入）
pub fn import_character_card(
    storage: &Storage,
    bytes: &[u8],
    format: CardFileFormat, // Json | Png
) -> Result<ImportResult, CoreError> {
    // 1. 大小闸门（≤10MB）
    // 2. format= Png → png_text::read_card_chunk；Json → 直接
    // 3. parse_card → CardData
    // 4. name 清洗 + 同名冲突（storage 层查重，suffix _2 递增）
    // 5. description/personality/scenario → 拼接 definition（审计 §19：
    //    "presentation 层拼接"，Phase 14 用固定分隔符三段拼接，标记 TODO Phase 15 拆分）
    // 6. first_message/alternate_greetings → 新列
    // 7. example_blocks → prompt preset? 否——存 raw，不自动建 preset（§19 红线：
    //    不乱塞 PromptPreset）
    // 8. raw 原文 → character_card_raw
    // 9. card_image_asset_id：PNG 时图片字节走 AssetStore 存原图（不重编码！
    //    对审计 §14 差异化决策：Kevera 保字节，round-trip 优于 ST）
}
```

**FRB API（薄）**：`import_character_card(bytes: Vec<u8>, format: String) -> CharacterView`——字节跨桥单次（卡通常 <5MB，符合 AGENTS #24 例外；导出用路径避免）。

**Step 4-5: 测试 + commit**

```bash
cargo test import
git commit -m "feat(card): CCv3 import pipeline with raw preservation and collision handling"
```

---

### Task 5: 导出管线（domain + raw merge → wire 格式）

**Files:**
- Create: `rust/src/card/export.rs` + `rust/src/card/merge.rs`
- Modify: `rust/src/api/core.rs`（`export_character_card`）
- Test: 同文件内联

**Step 1: 失败测试（round-trip 是核心验收）**

```rust
#[test]
fn roundtrip_json_preserves_unknown_fields() {
    // 导入 V3 卡（含 unknown_future_field）→ 导出 JSON →
    // 再解析：unknown 字段仍存在；name 改动生效
}

#[test]
fn roundtrip_png_preserves_image_bytes() {
    // 导入 PNG → 导出 PNG → 图片像素 chunk（IDAT）字节一致
    // 卡 chunk 仍是 chara+ccv3 双写
}

#[test]
fn export_edits_name_merges_into_raw() {
    // 导入 → update name → 导出：data.name = 新名，顶层镜像 name 同步
}

#[test]
fn export_json_stamps_v3_envelope() { /* spec=chara_card_v3, 含 V1 镜像 */ }

#[test]
fn export_character_without_raw_synthesizes_card() {
    // Kevera 原生建的角色（无 raw）→ 导出合成最小 V3 卡
    // first_message → first_mes；definition 拆分或全量进 description
}

#[test]
fn export_strips_private_fields() { /* fav/chat 类 ST 私有字段不写出（对齐审计 §15） */ }
```

**Step 2-3: 实现**

merge 策略（`merge.rs`，审计 §21 B 受限版）：

```rust
/// domain 已编辑字段覆盖 raw；未编辑字段原样透传
pub fn merge_card(raw: &serde_json::Value, domain: &Character) -> serde_json::Value {
    // 1. raw 深拷贝
    // 2. data.name/description/personality/scenario/first_mes/alternate_greetings
    //    ← domain 当前值（无论是否被编辑过：domain 是 source of truth）
    // 3. 顶层 V1 镜像同步（name/first_mes 等，对齐 ST 产物形态）
    // 4. spec 强制 "chara_card_v3" + spec_version "3.0"
    // 5. 删除 ST 私有字段：chat/avatar（fav 不存在则跳过）
    // 6. definition ↔ 三段式：若 raw 有 description/personality/scenario 则分别
    //    覆盖（domain 的 definition 是拼接态——用导入时记录的分段边界，见下）
}
```

**definition 三段边界问题（实现前决策点）**：导入时把 `(description, personality, scenario)` 以固定分隔符（如 `\n\n---\n\n`）拼进 `definition`。导出时优先 raw 分段覆盖（round-trip 场景 raw 一定有分段）；**无 raw 的原生角色**导出时 `description = definition` 全量、personality/scenario 空。禁止导出时反向拆分拼接串（歧义不可控）。

PNG 导出：`png_text::write_card_chunk(原始图片字节, "chara", json)` + `write_card_chunk(.., "ccv3", 同 json 改信封)`——注意 ST 的 `ccv3` chunk 与 `chara` 内容仅 spec 头不同（审计 §14），对齐此行为。图片字节取 `card_image_asset_id` 指向的 AssetStore 原图（导入时未重编码，导出天然字节保真）。**无图角色**导出 PNG → 合成 1×1 占位图（或直接拒绝 PNG 导出、提示用 JSON——实现者选，默认占位图）。

**FRB API**：`export_character_card(id: String, format: String, dest_path: String) -> Result<()>`（写文件路径，不跨桥传大 buffer）。

**Step 4-5: round-trip 全绿 + commit**

```bash
cargo test roundtrip
git commit -m "feat(card): CCv3 export with raw merge, dual-chunk PNG and V1 mirrors"
```

---

### Task 6: FRB 桥面 + Flutter RP 库入口（最小 UI）

**Files:**
- Modify: `rust/src/api/core.rs`（确认 Task 4/5 函数在 `crate::api` 可见）
- Modify: `lib/rp/rp_library_page.dart`（导入导出入口）
- Test: `test/` 新增 `character_card_interop_ui_test.dart`

**Step 1: 失败测试（Flutter widget 测试惯例，参考 conversation_export_ui_test.dart）**

```dart
testWidgets('character library import entry exists and invokes bridge',
    (tester) async {
  // pump RpLibraryPage + mock core → 验证 import 按钮存在
  // 文件选择器 mock：file_picker 返回 .json/.png → 调 import_character_card
});
```

**Step 2: codegen + UI**

```bash
flutter_rust_bridge_codegen generate
```

UI 最小化（不做进度条/预览）：
- RP 库 AppBar overflow menu：`Import character card`（file_picker 限 `.json,.png`）→ 读字节 → `core.importCharacterCard(bytes, format)` → 刷新列表 → snackbar 成功/失败（失败显示 CoreError 文本）
- 角色详情/长按菜单：`Export card` → 格式选择 dialog（JSON/PNG）→ `core.exportCharacterCard(id, format, path)`（路径来自 file_picker save 对话框）

**Step 3: 验证**

Run: `dart format lib/rp && flutter analyze && flutter test test/character_card_interop_ui_test.dart`
Expected: PASS

**Step 4: commit**

```bash
git add lib/rp/ lib/src/rust/ test/
git commit -m "feat(ui): character card import/export entries in RP library"
```

---

### Task 7: 验收 gate + 文档 + 收尾

**Step 1: 全量 gate（AGENTS.md #39）**

```bash
cargo fmt --all && cargo clippy --all-targets -- -D warnings && cargo test
dart format --set-exit-if-changed lib test && flutter analyze && flutter test
```

**Step 2: round-trip 端到端抽样验收（对审计 §16 分类逐条）**

手工/脚本验收清单（结果记入 commit message 或 PR 描述）：
- [ ] 生态真实卡 3 张（Chub JSON 卡、ST 导出 PNG 卡、RisuAI CHARX 卡→转 JSON）导入→导出→diff：未知字段零丢失
- [ ] 导入 PNG → 导出 PNG：IDAT 字节不变（优于 ST）
- [ ] 同名导入两次：第二次不覆盖（与 ST 差异点：Kevera 选拷贝策略须在报告 §16 补记）
- [ ] V1 卡（无 data）导入→导出为 V3 信封
- [ ] >10MB 恶意卡：明确报错不崩溃

**Step 3: 更新审计报告 §16 与 project.md**

- `docs/sillytavern_character_card_v3_audit.md` §16 追加"Kevera 实测差异"小节（同名策略、字节保真、占位图行为）
- `docs/project.md` Phase 14 里程碑补一段（对照既有 Phase 条目风格，2-4 行）

**Step 4: 最终 commit**

```bash
git add docs/
git commit -m "docs: record Phase 14 interop verification results"
```

---

## 风险与决策记录（实现者须知）

| 决策点 | 本计划选择 | 备选 | 依据 |
| --- | --- | --- | --- |
| CRC32 依赖 | 内联查表 | `crc32fast` crate | 避免新依赖，40 行 |
| PNG 解析 | 手写 chunk 遍历 | `png` crate | tEXt 写支持不全，手写更可控 |
| 同名导入 | 拷贝+后缀（`_2`） | ST 式覆盖 | 覆盖会静默丢用户数据，Kevera 私有库更安全；差异已标记须回报告 |
| definition 三段 | 固定分隔符拼接 + raw 分段覆盖 | 导出反向拆分 | 拆分歧义不可控（§19） |
| PNG 图片 | 原字节存储 | ST 式 Jimp 重编码 | round-trip 优于 ST（§14 差异化） |
| 无图角色 PNG 导出 | 1×1 占位 | 拒绝导出 | 互操作友好；提示用户 |
| FRB 传参 | 导入传字节、导出传路径 | 全路径 | file_picker 通用性 + AGENTS #24 大数据原则 |

**YAGNI 边界（明确不做）**：CHARX/BYAF/YAML、宏引擎、system_prompt/PHI/depth 运行时、character_book 解析（raw 保留即可）、tags 系统化、Asset UI 消费、APNG 容忍（报错提示用 JSON）。

**依赖链**：Task 1 → 2 → 3 → 4 → 5 → 6 → 7（严格顺序；Task 1/2 可并行开发但合并按序）。
