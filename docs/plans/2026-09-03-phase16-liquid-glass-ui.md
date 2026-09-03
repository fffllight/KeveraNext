# Phase 16: Liquid Glass UI Migration Completion Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** 完成 Phase 16（Liquid Glass UI 改造）的剩余迁移：把仍停留在旧样式的表面迁入 `KeTokens` + `lib/ui_kit/` + `KeGlassSurface` 体系，消灭新旧两套视觉并存。**只动表现层**——所有 `flutter_rust_bridge` 调用路径、页面状态协调逻辑、领域语义零改动。设计系统基础（tokens、glass filter/surface、ui_kit、shell、chat、会话列表、设置页）已在前五个提交落地（04c9d0a…309ec6e），本计划是其收尾。

**Architecture:** 逐表面替换 Widget 树中的 Material 原生样式为 ui_kit 原语与 tokens；list 容器换 `KeListGroup`/`KeListRow`，按钮换 `KeButton`/`KeIconButton`，开关换 `KeSwitch`，分段选择换 `KeSegmentedControl`，菜单换 `KeContextMenu`，顶部导航换 `KeAppBar`；悬浮层（dialog 底部面板、popover）按 `KeGlassRole` 白名单选角色。迁移遵守 architecture.md「Design System」一节的全部不变量。

**Tech Stack:** Flutter（既有 widget 体系，零新依赖）；不触碰 `rust/`、FRB codegen、Android Kotlin。

**关键参考（先读）:**
- `docs/architecture.md` § Design System: Tokens, Liquid Glass, and UI Kit（不变量）。
- 既有实现：`lib/ui_kit/`（全部原语）、`lib/theme/tokens/ke_tokens.dart`、`lib/theme/glass/ke_glass_surface.dart`（8 角色白名单）、`lib/shell/kevera_shell_page.dart`（已迁移范例）、`lib/conversations/conversation_row.dart`（列表行迁移范例）。
- 已迁移测试范式：`test/ui_kit_test.dart`、`test/ke_tab_bar_test.dart`。

---

## Task 1: RP Library 页迁移

**目标：** `lib/rp/rp_library_page.dart`（Characters / Personas / Presets 三 tab）整体迁入 tokens/ui_kit。

**步骤：**
1. 顶部导航换 `KeAppBar`；tab 切换若为 Material `TabBar` 换 `KeSegmentedControl` 或保留 FAB 主操作（遵循 44dp tap target）。
2. 实体列表换 `KeListGroup` + `KeListRow`（对齐 `ConversationRow` 的迁移模式：标题、副标题、右侧动作、pin/默认徽标走 tokens 色）。
3. 列表项长按菜单/溢出动作换 `KeContextMenu`；新建/编辑入口按钮换 `KeButton`。
4. 空态/加载态样式走 tokens（`colors.surfaceTransient` 等），不引入新颜色常量。
5. **先写测试（red）**（`test/rp_library_ui_test.dart` 扩展）：
   - 既有用例保持通过（行为回归锚）；
   - 新增：三 tab 行渲染含 `KeListRow`；长按弹出 `KeContextMenu`。
6. `dart format` + `flutter analyze` + `flutter test` 转绿。

**验证：** 页面交互行为与迁移前一致（既有 widget 测试不改断言主体，仅适配选择器）。

## Task 2: 编辑器与 RP 对话框迁移

**目标：** `lib/rp/prompt_settings_page.dart`（preset 编辑器）、`lib/rp/prompt_preview_page.dart`、`lib/rp/conversation_profile_dialog.dart` 迁移。

**步骤：**
1. Preset 编辑器：布局卡片换 `KeCard`/`KeListRow` 混排，role/placement/trigger 徽标用 tokens 色；`ReorderableListView` 拖拽行为与既有测试断言保持不变。
2. 模块/锚点编辑对话框、文本编辑对话框：底部 sheet 容器换 `KeGlassSurface(role: KeGlassRole.sheet)`，输入区保持 Material `TextField`（样式经 `kevera_theme.dart` 统一，不在页面内自定）。
3. Prompt preview：entry 卡片换 `KeCard`，truncation 横幅与 role 徽标走 tokens。
4. Conversation profile dialog：分段选择与绑定行换 `KeSegmentedControl`/`KeListRow`。
5. **先写测试（red）**：`prompt_settings_ui_test.dart`、`rp_library_ui_test.dart` 既有断言全保留；新增 preview 徽标/横幅样式冒烟断言。
6. 三个门转绿。

**验证：** Phase 15 的编辑器交互测试（拖拽、对话框编辑、触发过滤）原样通过——证明只换了皮。

## Task 3: 搜索页、归档页与会话对话框迁移

**目标：** `lib/search/local_search_page.dart`、`lib/conversations/archived_conversations_page.dart`、`lib/conversations/conversation_dialogs.dart`。

**步骤：**
1. 搜索页：`KeAppBar`（含搜索框）、结果行换 `KeListRow`、debounce/防过期请求逻辑零改动。
2. 归档页：列表与 `ConversationRow` 复用同一迁移模式；恢复/删除确认对话框按钮换 `KeButton`（destructive 用 `colors.danger`）。
3. 会话管理对话框（重命名、pin/archive/delete 确认、外置工具副作用警告）统一换 ui_kit 原语。
4. **先写测试（red）**：`local_search_ui_test.dart`、`conversation_management_ui_test.dart`、`conversation_mutation_ui_test.dart` 既有断言保留。
5. 三个门转绿。

## Task 4: 设置域对话框与导出对话框迁移

**目标：** `lib/settings/provider_settings_dialog.dart`、`lib/settings/mcp_settings_dialog.dart`、`lib/conversations/backup_restore_dialogs.dart`、`lib/chat/conversation_export_dialog.dart`。

**步骤：**
1. 表单类对话框：容器走 `KeGlassRole.popover` 或 sheet；字段布局沿用，校验错误文案色走 tokens。
2. insecure HTTP 警告、provider token budget 数值输入等已有语义不变（`prompt_settings_ui_test`、`provider_credentials_test` 锚定）。
3. 备份/恢复进度态与确认按钮换 ui_kit；SAF 流程零改动。
4. 导出对话框选项列表换 `KeListRow`/`KeSwitch`。
5. **先写测试（red）**：`conversation_backup_restore_ui_test.dart`、`conversation_export_ui_test.dart`、`provider_credentials_test.dart` 既有断言保留。
6. 三个门转绿。

## Task 5: 全量回归、文档与提交

**步骤：**
1. 全量回归门：
   - `dart format --output=none --set-exit-if-changed lib/ test/` / `flutter analyze lib/ test/` / `flutter test`；
   - Kotlin 直编译验证（gradle 完整构建在当前环境不可用，见 TOOLS.md 备忘；`flutter test` 已含 native_toolchain_rust 编译覆盖 Rust 侧）。
2. `docs/project.md`：Phase 16 状态段改为完成口径 + 记录最终验证数据；`docs/architecture.md` Current boundary 更新为 Phase 16 完成。
3. 提交拆分（沿用仓库惯例，每 task 一个 commit）：

```bash
git commit -m "feat(ui): migrate RP library page to tokens and ui_kit"          # Task 1
git commit -m "feat(ui): migrate preset editor, preview, and profile dialogs"   # Task 2
git commit -m "feat(ui): migrate search, archived list, and conversation dialogs" # Task 3
git commit -m "feat(ui): migrate settings, backup, and export dialogs"          # Task 4
git commit -m "docs: record Phase 16 liquid glass migration completion"          # Task 5
```

---

## 风险与决策记录（实现者须知）

| 决策点 | 本计划选择 | 备选 | 依据 |
| --- | --- | --- | --- |
| 迁移范围 | 表现层 only，FRB/状态/领域零改动 | 顺手重构 | architecture.md「Restyle-Only Migration」不变量；新旧并存期间回归锚全部保留 |
| dialog 容器 | `KeGlassRole.popover` / `sheet` | 全部 sheet | 表单类居中对话框用 popover，底部上滑用 sheet，与 8 角色语义一致 |
| TabBar 形态 | 页内 tab 用 `KeSegmentedControl`，不用第二个 `KeTabBar` | 复用 KeTabBar | KeTabBar 是 shell 级导航语义；页内分段是 control 语义 |
| 测试策略 | 既有断言不改主体，新增样式冒烟断言 | 重写测试 | 行为不变是验收核心；重写断言会掩盖回归 |
| 徽标/危险色 | tokens 语义色（danger/warning/accent） | 页内自定色 | Single Styling Authority 不变量 |
| shader 实机表现 | 不在本计划内验证 | — | Impeller fragment shader 在 widget test 环境 rasterizes differently；实机表现归 HyperOS 4 真机验证批次 |

**YAGNI 边界（明确不做）**：动画体系升级（motion tokens 之外的新动效）、adaptive layout / 平板布局、桌面端、主题运行时切换 UI、新页面、Rust/FRB 任何改动、`KeGlassSurface` 新角色。

**依赖链**：Task 1 → 2 → 3 → 4 → 5（顺序执行；Task 2-4 之间无代码耦合，可按序互换，但提交粒度要求逐个完成）。

**已知外部依赖**：无。全部在既有 Flutter 体系内完成。
