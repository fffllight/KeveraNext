# SillyTavern Prompt Manager 完整审计报告

> **2026-09-14 implementation note:** 提示词预设互操作已进入当前源码。实际支持
> 范围、当前 Helper 的交互边界和本轮验证见
> [SillyTavern 互操作](sillytavern_interop.md)；下文保留为历史研究基线。

> **Research date: 2026-09-03**
> 项目：KeveraNext（`https://github.com/fffllight/KeveraNext`）
> 研究对象：SillyTavern（`https://github.com/SillyTavern/SillyTavern`）当前 Chat Completion Prompt Manager
> 原始报告为**纯研究与设计分析**；§0–20 保留 2026-09-03 研究基线。2026-09-07 当前实现的复核与修复见 §21，不能把 §15 的旧缺口当作当前状态。

---

## 0. 研究基线（Source of Truth）

| 对象 | 仓库 / 分支 | Commit SHA | 说明 |
|---|---|---|---|
| SillyTavern（主基线） | `SillyTavern/SillyTavern` @ `release` | `8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8` | 2026-07-07，`release` 是 GitHub 默认分支（`origin/HEAD -> origin/release`） |
| SillyTavern staging | 同仓库 @ `staging` | `4613abc26e5d00791e02038f6a9940da52c7d0e2` | 2026-09-01，领先 release 51 commits，仅用于交叉验证，未用于结论 |
| 1.18.0 release tag | `refs/tags/1.18.0` | `51ad27fb86d39a3daca3ada970375c9670c12df` | 2026-05-03，是 release HEAD 的直接祖先（release HEAD = 1.18.0 + 1 commit） |
| 官方文档 | `SillyTavern/SillyTavern-Docs` @ `main` | `70e5e4d3c239253fca4692fe82e3936cb9c4b1b1` | 2026-07-09，`Usage/Prompts/prompt-manager.md` |
| KeveraNext（本地仓库） | `main` | `314d247`（研究开始时；交付时 HEAD 已被外部推进至 `8234254`，见附录 C） | 只读审计 |

### 0.1 分支语义（以代码为准）

- **`release`**：GitHub 默认分支。经 `git ls-remote --heads` 核实，仓库当前只有 `release`、`staging` 两个长期分支 + 十余个 `feat/*`、`fix/*`、`copilot/*` 短期分支。**`main` 分支已不存在**（`origin/main` 解析为空）。
- **`staging`**：每日多次更新的前沿分支（Docs `Installation` 一贯口径）。
- 用户实际运行的是 release。**本报告全部结论以 release HEAD（8172dcd）为准。**

### 0.2 release 与 staging 在 Prompt Manager 上的差异（已逐 hunk 核对）

- `public/scripts/PromptManager.js`：**零差异**。
- `public/scripts/openai.js`：174 行差异，全部为：① 新增 `getChatCompletionErrorMessage()`（provider 错误信息提取，#5647）；② Gemini 模型名迁移（`gemini-3.1-*-preview` → 稳定名）；③ provider 模型列表刷新。**不触及 prompt 组装逻辑。**
- 结论：**release 与 staging 在 Prompt Manager 语义上完全一致**。研究任一分支得到的结论相同。

### 0.3 研究方法

`PromptManager.js`（2144 行）全量精读；`openai.js`（7249 行）对 prompt 组装相关 ~1200 行定向精读；`script.js` 扩展注入 API、`slash-commands.js`、`authors-note.js`、`world-info.js`、`public/index.html`（模板）定向追踪；官方文档 `prompt-manager.md`（221 行）交叉比对。所有引用均带 `文件:行号`。调查用克隆位于 `/tmp/kevera-research/`，未 vendor 进 KeveraNext，未修改其中任何文件。

---

## 1. 研究目标与范围

回答：

> **2026-09-03 当前 SillyTavern 的 Prompt Manager 到底是怎样工作的？**

完整追踪链路（每一级都落实到了函数名）：

```
Prompt Preset / Service Settings
    → PromptManager（编辑 / 排序 / 启停 / 注入配置）
    → Prompt definition（oai_settings.prompts）
    → Prompt order（oai_settings.prompt_order）
    → markers / runtime sources（角色卡 / WI / Persona / 扩展）
    → relative / absolute injection
    → Message / MessageCollection
    → token budgeting
    → final Chat Completion messages
    → provider request
```

**不研究**（按任务约定）：旧 TavernAI Prompt、历史版本 Prompt Manager、旧 OpenAI preset 迁移史、Text Completion instruct 模板史、World Book 算法本身、Memory/RAG、Character Card schema（已有另报告 `sillytavern_character_card_v3_audit.md`）。旧逻辑仅在解释当前 migration 时简短涉及。

---

## 2. 完整调用链（函数级）

一次普通生成的真实路径：

```
用户点击 Send
  → Generate()                          script.js
      coreChat 构建（最新在前）           script.js:4706-4775
      oaiMessages = setOpenAIMessages(coreChat)   openai.js:561-640
        // 注意：messages[i] = 第 (i+1) 新的消息；m0 = 最新
  → prepareOpenAIMessages({...}, dryRun)   openai.js:1533-1615
      ├─ prompts = promptManager.getPromptCollection(type)   PromptManager.js:1516-1541
      │     // 按 prompt_order 顺序 + entry.enabled + shouldTrigger(injection_trigger, type)
      ├─ preparePromptsForChatCompletion({...})   openai.js:1358-1503
      │     // 1) 构建 systemPrompts[]：WI before/after、charDescription、charPersonality、
      │     //    scenario、groupNudge、impersonationPrompt、personaDescription、
      │     //    各已知扩展槽位（1_memory / 2_floating_prompt / 3_vectors /
      │     //    4_vectors_data_bank / chromadb）+ 未知扩展槽位
      │     // 2) 合并进 PromptCollection（按 identifier 匹配 marker 槽位）
      │     // 3) 角色卡 override：systemPromptOverride → main，jailbreakPromptOverride → jailbreak
      │     //    （均受 forbid_overrides 保护）
      ├─ new ChatCompletion(...) → tokenBudget = context - response
      ├─ populateChatCompletion(prompts, chatCompletion, {...})   openai.js:1176-1332
      │     ├─ 相对（RELATIVE）prompt 按顺序 add()          openai.js:1178-1251
      │     ├─ enhanceDefinitions 指令                      openai.js:1250-1251
      │     ├─ bias                                         openai.js:1253-1255
      │     ├─ populationInjectionPrompts(injections, messages)   openai.js:801-866
      │     │     // 绝对（ABSOLUTE/in-chat）深度注入算法（§6 详解）
      │     ├─ populateDialogueExamples(...)                 openai.js:1092-1090+
      │     ├─ populateChatHistory(...)                      openai.js:876-1088
      │     │     // canAfford() 从最新到最旧装填，装不下即停（真正的上下文截断点）
      │     └─ controlPrompts（impersonate / quiet / continue nudge）置末
      ├─ （可选）squashSystemMessages()                    openai.js:3827
      └─ return [chat, promptManager.tokenHandler.counts]
  → sendOpenAIRequest(type, messages, ...)                 openai.js:3044
      → 按 chat_completion_source 分发到具体 provider 适配器
```

UI 编辑路径（Prompt Manager 面板）：

```
#completion_prompt_manager（HTML 容器）   index.html
  → PromptManager 实例（单例）            openai.js:673（模块级变量）
  → setupChatCompletionPromptManager()    openai.js:666-700
     configuration = { prefix: 'completion_', promptOrder: { strategy: 'global', dummyId: 100001 } }
  → 编辑 / 拖拽 / 启停 → 直接改 oai_settings.prompts / prompt_order
  → saveServiceSettings() = saveSettingsDebounced()        openai.js:694-696
```

---

## 3. Prompt 数据模型

### 3.1 字段矩阵（以 PromptManager.js:157-198 `Prompt` 类为准）

| Field | Type | Default | Persisted? | UI Editable? | Runtime Meaning |
|---|---|---|---|---|---|
| `identifier` | string | 必填（新建时 uuidv4） | ✅ preset JSON | ❌ 不可改 | 永久身份 ID：合并键、排序引用、marker 身份、override 键、token 记账键、DOM 键（§3.2） |
| `name` | string | 必填 | ✅ | ✅ | 仅显示名。改名**不改** identifier（§3.3） |
| `role` | string | `'system'` | ✅ | ✅（system/user/assistant） | 生成 Message 的 chat role（§3.6） |
| `content` | string | `''` | ✅ | ✅（受 marker/extension 限制） | prompt 文本，支持宏替换 |
| `system_prompt` | bool | `false` | ✅ | ❌ | **受保护标志**，非 role！（§3.7） |
| `marker` | bool | `false` | ✅ | ❌ | 无内容，纯组装槽位（§3.8） |
| `position` | string\|number | — | ✅ | ❌ | 列表位置提示（'start'/'end'），非注入语义 |
| `injection_position` | number | `0`（RELATIVE） | ✅ | ✅（Relative / In-chat） | 0=相对排序；1=绝对注入（§6） |
| `injection_depth` | number | `4`（DEFAULT_DEPTH, PromptManager.js:31） | ✅ | ✅（0-9999） | in-chat 深度（§6.3） |
| `injection_order` | number | `100`（DEFAULT_ORDER, PromptManager.js:32） | ✅ | ✅（0-9999） | 同深度排序键（§6.4） |
| `injection_trigger` | string[] | `[]` | ✅ | ✅（多选） | 空 = 所有生成类型（§7） |
| `forbid_overrides` | bool | `false` | ✅ | ✅（仅 main/jailbreak） | 禁止角色卡 override（§3.10） |
| `extension` | bool | `false` | ✅ | ❌ | 扩展占位标志（§3.9） |

**注意：`enabled` 不在 Prompt 定义上，而在 `prompt_order` entry 上**（§3.5）。

### 3.2 identifier：一人分饰六角

`identifier` 同时承担：

1. **stable ID**：preset 序列化的稳定键（不随改名变化）；
2. **preset serialization key**：`prompts[]` 数组内去重（`sanitizeServiceSettings`，PromptManager.js:1006）；
3. **marker identity**：`worldInfoBefore` / `chatHistory` 等 marker 靠 identifier 被 `preparePromptsForChatCompletion` 的 systemPrompts 识别并填充内容（openai.js:1448-1494 合并循环）；
4. **override key**：角色卡 `system_prompt` 覆写 `main`、`post_history_instructions` 覆写 `jailbreak`，按 identifier 定位（openai.js:1486-1503）；
5. **token accounting key**：`TokenHandler.counts` 按 identifier 归集（openai.js:3325-3341）；
6. **UI DOM key**：列表项渲染、quick-edit textarea id（`${identifier}_prompt_quick_edit_textarea`，PromptManager.js:1328-1334）。

### 3.3 name 与 identifier

`rename prompt` 只改 `name`，`identifier` 永不变。因此 **identifier 是永久 identity**，name 是纯显示层。导入冲突（§11.3）也按 identifier 而非 name 判定。

### 3.4 Prompt vs prompt_order：双数组 split-brain 模型

持久化形态（都在 Chat Completion Preset JSON 内，openai.js:369-370 `settingsToUpdate`）：

```jsonc
{
  "prompts": [ { "identifier": "...", "name": "...", "role": "...", ... } ],   // 定义
  "prompt_order": [                                                            // 排序+启停
    { "character_id": 100001, "order": [ { "identifier": "main", "enabled": true }, ... ] }
  ]
}
```

- `prompts` = **定义层**（内容、role、注入参数）。
- `prompt_order` = **排序 + 启停层**（每个 entry 仅 `{identifier, enabled}`）。
- Chat Completion 使用 **global 策略**：`promptOrder.strategy = 'global'`，`dummyId = 100001`（openai.js:687-690）。`getPromptOrderForCharacter`（PromptManager.js:1207-1209）按 `character_id` 查找；global 模式下所有角色共用 `character_id: 100001` 的哑元条目。
- 代码里保留 `character` 策略分支（PromptManager.js:1152-1158），但当前**无任何使用方**——`new PromptManager()` 全仓库仅 openai.js:673 一处（PromptManager 原本为给 instruct 等 UI 复用设计，`prefix` 配置机制是遗迹）。

### 3.5 enabled：定义层没有 enabled

- `Prompt.enabled` **不存在**（Prompt 类字段列表中无此字段，PromptManager.js:157-198）。
- 启停状态 = `prompt_order[].enabled`（PromptManager.js:949-953 `isPromptDisabledForActiveCharacter` 直接读 order entry）。
- 运行时：`getPromptCollection`（PromptManager.js:1521-1533）遍历 order，`entry.enabled && shouldTrigger(...)` 才加入集合。
- **含义**：同一 prompt 定义可被多个 order 列表引用并独立启停（理论能力）；当前 global 策略下退化为"定义与排序一一绑定"。

### 3.6 role：什么时候真正进入 message

- 可选 `system` / `user` / `assistant`（编辑表单 select，index.html）。
- 相对（RELATIVE）prompt：`preparePrompt` 创建 `Message(role, content, identifier)`，role 直接成为最终 chat completion message 的 role。
- 绝对（in-chat）prompt：role 参与深度分组（§6.5），同 (depth, order, role) 合并为一条该 role 的 message。
- 默认 prompts 中只有 4 个非 marker 项（main/nsfw/jailbreak/enhanceDefinitions）默认 role=system；用户可自由新建 user/assistant prompt。

### 3.7 system_prompt 字段：名字有误导性

`system_prompt: true` 的真实含义（运行时代码验证）：

1. **不出现在"新增 prompt"里**：`addPrompt`（PromptManager.js:988-1000）固定 `system_prompt: false`。
2. **不参与导出**：Full/Character Export 都过滤掉它（PromptManager.js:634-635）。
3. **不出现在可附加列表**：`append` 下拉列表过滤 `!prompt?.system_prompt`（PromptManager.js:1620-1622）。
4. **migration 的重置目标**：重置 marker（如 `worldInfoBefore`）时从此字段识别默认身份（PromptManager.js:505-545 区域 switch）。

即：**`system_prompt: true` = "这是系统内置（出厂）prompt 条目"**，与 `role === 'system'` 完全正交。一个 `role: 'user'` 的内置条目理论上也可以 `system_prompt: true`。

### 3.8 marker：无内容的组装槽位

`marker: true` 的 prompt：

- **不携带真实内容**（content 恒为空），是 Prompt Assembly 的 **slot / anchor**。
- 运行时由 `preparePromptsForChatCompletion` 构建的 `systemPrompts[]` 按 **identifier 精确匹配**填充：`worldInfoBefore` ← `formatWorldInfo(worldInfoBefore)`；`charDescription` ← 角色描述；`charPersonality` ← `personality_format` 格式化；`scenario` ← `scenario_format` 格式化；`personaDescription` ← `power_user.persona_description`（仅 `IN_PROMPT` 位置时）；`dialogueExamples` ← 例子对话；`chatHistory` ← 全部聊天消息。
- marker 在最终输出中**展开为 0..N 条 Message**（§10），不是 1:1。
- marker 可被拖动重排（这就是"槽位可重排"），可禁用（等于丢弃该信息源）。

### 3.9 extension 字段

`extension: true` 的真实影响（以 `AUTHOR'S NOTE` 等 extension prompts 的注册路径归纳）：

- **ordering**：无特殊排序逻辑（不参与 injection 分组的特殊待遇）；
- **editing**：内容在 Prompt Manager 中只读（"content is pulled from elsewhere"提示，index.html）；
- **persistence**：不持久化内容（内容每次生成时由扩展通过 `setExtensionPrompt` 动态注册，见 §9）；
- **override**：同普通 prompt；
- **UI**：显示来源标签（`promptSources` 映射，PromptManager.js:301-306+）。

### 3.10 forbid_overrides：只防角色卡 override

追踪结论（openai.js:1486-1503）：

```js
// Apply character-specific system prompt
if (systemPromptOverride && systemPrompt && systemPrompt.forbid_overrides !== true && !isDisabled) { ... override }
// Apply character-specific jailbreak
if (jailbreakPromptOverride && jailbreakPrompt && jailbreakPrompt.forbid_overrides !== true && !isDisabled) { ... override }
```

**forbid_overrides 防的仅是 Character Card 的 `system_prompt`（→main）与 `post_history_instructions`（→jailbreak）两个字段对 preset 内容的运行时替换。** 不防 preset 之间的切换、不防用户手动编辑、不防运行时其他注入。只有 `main` 和 `jailbreak` 两个 identifier 是 override 目标，因此该字段事实上只对这两项有意义（UI 也仅对这两项显示）。

---

## 4. Default Prompts（chatCompletionDefaultPrompts，PromptManager.js:2001-2081）

### 4.1 默认条目矩阵

| Identifier | Display Name | Role | Marker? | system_prompt? | 默认 order 中 enabled | 真实内容来源 |
|---|---|---|---:|---:|---:|---|
| `main` | Main Prompt | system | ❌ | ✅ | ✅ | preset 文本（默认 "Write {{char}}'s next reply in a fictional chat between {{charIfNotGroup}} and {{user}}."），可被角色卡 `system_prompt` override |
| `worldInfoBefore` | World Info (before) | — | ✅ | ✅ | ✅ | 运行时 WI 扫描结果（before 部分） |
| `personaDescription` | Persona Description | — | ✅ | ✅ | ✅ | `power_user.persona_description`（仅 IN_PROMPT 位置） |
| `charDescription` | Char Description | — | ✅ | ✅ | ✅ | 角色卡 description |
| `charPersonality` | Char Personality | — | ✅ | ✅ | ✅ | 角色卡 personality（经 `personality_format` 格式化） |
| `scenario` | Scenario | — | ✅ | ✅ | ✅ | 角色卡 scenario（经 `scenario_format` 格式化） |
| `enhanceDefinitions` | Enhance Definitions | system | ❌ | ✅ | ❌（默认禁用） | preset 文本（`default_enhance_definitions_prompt`）；启用时作为普通相对 system prompt 参与组装（openai.js:1250-1251） |
| `nsfw` | Auxiliary Prompt | system | ❌ | ✅ | ✅ | preset 文本（默认空，`default_nsfw_prompt`） |
| `worldInfoAfter` | World Info (after) | — | ✅ | ✅ | ✅ | 运行时 WI 扫描结果（after 部分） |
| `dialogueExamples` | Chat Examples | — | ✅ | ✅ | ✅ | 角色卡 mes_example（解析为 user/assistant 序列，§10.3） |
| `chatHistory` | Chat History | — | ✅ | ✅ | ✅ | 全部聊天消息（token 预算内从最新向最旧装填） |
| `jailbreak` | Post-History Instructions | system | ❌ | ✅ | ✅ | preset 文本（`default_jailbreak_prompt`），可被角色卡 `post_history_instructions` override |

（默认顺序 `promptManagerDefaultPromptOrder`，PromptManager.js:2087-2136，即上表行序；`promptManagerDefaultPromptOrders` @2083 按 dummyId 100001 存放。）

### 4.2 默认值常量

- `DEFAULT_DEPTH = 4`、`DEFAULT_ORDER = 100`（PromptManager.js:31-32）。
- 新建 in-chat prompt 表单默认值同此（index.html injection_depth value=4, injection_order value=100）。

---

## 5. 编辑生命周期（UI 操作 → 状态 → 持久化 → 下次生成）

所有操作的保存路径统一为：改内存对象（`oai_settings.prompts` / `prompt_order`）→ `saveServiceSettings()`（= `saveSettingsDebounced()`，openai.js:694-696，**debounce 即"近似立即"**）→ 整个 settings.json（含 prompts / prompt_order 快照）持久化到服务端；preset 文件只在显式"保存 preset"时写 `/api/presets/save`（§12）。下次生成直接读内存中的 `oai_settings`。

| 操作 | 修改的状态 | 关键代码 |
|---|---|---|
| **toggle（启停）** | `prompt_order[]` 中该 entry 的 `enabled` 翻转 | PromptManager.js（onToggle → order entry），保存 |
| **drag reorder** | 重排 `prompt_order[].order` 数组顺序（**不动 prompts 定义**） | render 列表 + saveSettingsDebounced |
| **edit（marker/普通）** | `prompts[]` 中该条目的 name/role/content/injection_*；marker 的 name 只读、content 置灰（"pulled from elsewhere"） | `updatePromptWithPromptEditForm` PromptManager.js:902-936 |
| **add（+ new prompt）** | 新对象 push 进 `prompts[]`（`system_prompt:false, enabled:false, marker:false` + `identifier: uuidv4()`，PromptManager.js:988-1000）；同时 `unshift` 进当前 `prompt_order`（`appendPrompt`，PromptManager.js:961-966，enabled:false → 新 prompt 默认**不启用**，需手动开启）；默认 role=system、injection_position=RELATIVE、depth=4、order=100 | — |
| **delete** | 仅删除**自定义** prompt：从 `prompts[]` 移除定义 + 从 `prompt_order` 移除引用（内置/marker 不可删，UI 不提供） | handleDeletePrompt |
| **detach** | 只从当前 `prompt_order` 删引用（`detachPrompt`，PromptManager.js:975-980）；**定义保留**在 `prompts[]`，可再 append 回来 | — |
| **append** | 把一个已存在的 prompt 定义重新挂回当前 `prompt_order` 末尾（enabled:false）（`appendPrompt`，PromptManager.js:961-966）；下拉列表只显示非 system_prompt 的条目 | — |
| **reset prompt** | 恢复单个 prompt 的出厂内容：switch(identifier) 回填 defaultPrompts（main/nsfw/jailbreak/enhanceDefinitions 回默认文本；marker 内容清空等待运行时填充；`forbid_overrides` 重置） | PromptManager.js:505-545 |
| **character reset** | 当前无此独立操作（global 策略下无 per-character 状态可重置；`character` 策略是死代码） | — |

**delete / detach / disable 三者区别**：

- **delete**：定义 + 引用全删（仅限自定义 prompt，不可逆，preset 保存后才落盘）；
- **detach**：仅摘除排序引用，定义仍在库中（可重新 append）；
- **disable**：引用保留、位置保留，`enabled:false`，运行时跳过。

---

## 6. Injection Position（核心）

### 6.1 枚举与顶层语义

```js
export const INJECTION_POSITION = { RELATIVE: 0, ABSOLUTE: 1 };   // PromptManager.js:37-40
```

- **RELATIVE（相对）**：prompt 参与的排序对象是 **Prompt Manager 的 prompt_order 列表本身**——即相对"其他 prompt / markers"排列，最终落在 chat history 之外的前置/后置区。`main` 在最前，`jailbreak`（Post-History Instructions）默认在 `chatHistory` marker 之后。
- **ABSOLUTE（in-chat）**：**就是"注入到聊天消息序列内部，位于从末尾数第 depth 条消息之前"**。它不再参与 prompt_order 相对排序（populateChatCompletion 直接跳过，openai.js:1189-1191），改由 `populationInjectionPrompts` 单独处理。

### 6.2 相对区与聊天区如何拼合

`populateChatCompletion` 按顺序把相对 prompt（含展开后的 markers）`add()` 进 `ChatCompletion.messages`（一个 MessageCollection 树，槽位 = prompt_order 中位置）。`chatHistory` marker 占据其中一个槽位；`populateChatHistory` 在该槽内插入 `MessageCollection('chatHistory')` 并装填历史。最终 `getChat()` 按树序展平。

### 6.3 injection_depth 精确语义（populationInjectionPrompts，openai.js:801-866）

前置事实：进入注入算法的 `messages` 数组**最新在前**（`setOpenAIMessages`，openai.js:561-640：`for (i = chat.length-1; i>=0; i--) { messages[i] = chat[j]; j++ }`）。

算法逐字核实：

```js
const maxDepth = getExtensionPromptMaxDepth();            // = MAX_INJECTION_DEPTH = 10000 (script.js:499)
for (let i = 0; i <= maxDepth; i++) {
    const depthPrompts = prompts.filter(p => p.injection_depth === i && p.content);
    // 按 injection_order 分桶；orders 降序处理
    // 每桶内按 roles = ['system', 'user', 'assistant']（"most important go lower"）
    // 同 (order, role) 的所有 prompt 内容 + 该 role 的 extension IN_CHAT prompt（仅 order=100 桶）
    //   以 '\n' join 合并为【一条】message（injected: true）
    if (roleMessages.length) {
        const injectIdx = i + totalInsertedMessages;
        messages.splice(injectIdx, 0, ...roleMessages);   // 插在最新在前数组的第 i 位
        totalInsertedMessages += roleMessages.length;
    }
}
messages = messages.reverse();                            // 转回时序（最旧在前）
```

**计数方向：从最后一条（最新消息）向历史方向数。**

- **depth = 0**：插在数组索引 0 → 时序上位于**最后一条聊天消息之后**（整个 prompt 的最末尾）；
- **depth = 1**：位于**最后一条消息之前**；
- **depth = 4**（默认）：位于**倒数第 4 条消息之前**（即最新 3 条消息之后）。

具体例子（历史 `[u1, a1, u2, a2, u3]`，时序最旧在前）：

- `depth=0` 的 prompt → `[u1, a1, u2, a2, u3, ⟪inj⟫]`
- `depth=1` → `[u1, a1, u2, a2, ⟪inj⟫, u3]`
- `depth=2` → `[u1, a1, u2, ⟪inj⟫, a2, u3]`

注意 `continue` 场景的特殊处理：被 continue 的消息先从原位移出（"Displace the message to be continued from its original position before performing in-chat injections"，openai.js:1309-1322），注入完成后再放回末尾。

### 6.4 injection_order：同深度多 prompt 的排序

- 同一 depth 的 prompt 按 `injection_order` **分桶**；桶按 order **降序处理**，但因数组随后整体 reverse，**最终时序为：低 order 在上（更早），高 order 在下（更靠近最新消息）**——与 UI tooltip 完全一致："Ordered from low/top to high/bottom"（index.html 注入 order 字段提示）。
- **order=100 是扩展融合桶**：所有 extension IN_CHAT prompt（Author's Note、/inject 等，见 §9）在同一深度同 role 下与用户 order=100 的 prompt **合并为一条消息**（openai.js:841-846：`getExtensionPrompt(IN_CHAT, i, separator, roleTypes[role], wrap)` 仅在 `order === '100'` 桶内拼接）。这就是 openai.js:1262 注释 "Keeping prompts in the same order bucket will squash them together during in-chat injection" 的含义。

### 6.5 同 (depth, order) 的 role 排序与 tie-break（代码实锤 + 文档勘误）

代码（openai.js:833-835）：`const roles = ['system', 'user', 'assistant']`，注释 "Order of priority for roles (most important go lower)"。结合"最新在前数组构建 + 最终 reverse"：

**同一 (depth, order) 桶内，最终输出自上而下为 `assistant → user → system`**（assistant 最靠上/较早，system 最靠下/最接近最新消息 = "最重要的放最低"）。

- 同 (depth, order, role) 的多条 prompt：**合并为一条消息**（内容 `\n` join）——tie-break 不存在排序问题，直接融合。
- ⚠️ **官方文档与代码矛盾**：Docs `prompt-manager.md:213-215` 写 "The order is as follows (from top to bottom): User, AI Assistant, System"；而代码实测为 Assistant, User, System，**与 UI 内嵌 tooltip（index.html:7344 "at same order: Assistant, User, System"）一致**。文档该处为漂移/错误。**以代码为准。**

### 6.6 role + depth 组合示例

设 depth=1、order=100，有一个 user prompt（"U"）、一个 system prompt（"S"）、一个 assistant prompt（"A"），历史 `[u1, a1, u2, a2, u3]`：

```
[u1, a1, u2, a2, ⟪A⟫, ⟪U⟫, ⟪S⟫, u3]
```

三条**各自独立成消息**（role 不同不合桶），assistant 在最上、system 在最下、紧贴 u3。

### 6.7 Message merging / squashing

两处独立机制：

1. **in-chat 同桶合并**（§6.4-6.5）：同 (depth, order, role) 合一条，扩展 prompt 并入 order=100 桶。**无条件发生**（不依赖设置）。
2. **`squashSystemMessages`**（openai.js:3827+，用户开关 `oai_settings.squash_system_messages`，prepareOpenAIMessages:1599-1601 dryRun 时跳过）：把**最终序列中连续的无 name 的 system 消息**合并为一条（`\n` join，token 重计），排除名单 `['newMainChat', 'newChat', 'groupNudge']`。动机是 **provider 兼容性**（部分 provider 对多条 system 消息或 system/user 交错敏感，如老版 Claude / 部分 OpenAI 兼容端点）。有 name 的 system 消息不合并。

---

## 7. Injection Trigger

- 字段：`injection_trigger: string[]`（PromptManager.js:194 默认 `[]`）。
- **语义**（`shouldTrigger`，PromptManager.js:1549-1553）：**非数组或空数组 = 触发于所有生成类型**；非空 = 仅当当前 generation type ∈ 数组。
- **可选类型**（index.html:7308-7315，多选 select）：`normal` / `continue` / `impersonate` / `swipe` / `regenerate` / `quiet`，共 6 种（与 group-chats.js:1062 等处生成类型体系一致）。
- 过滤发生在 `getPromptCollection(type)`（PromptManager.js:1522-1527）：`entry.enabled && shouldTrigger(prompt, generationType)`。
- **特例**：trigger 过滤掉 `main` 时，不是简单移除，而是塞入一个 **content 清空的克隆**（注释："Some extensions require main prompt to be present for relative inserts. So we make a GMO-free vegan replacement."，PromptManager.js:1528-1537）——保槽位不保内容。
- UI：placeholder "All types (default)"（openai.js:7115-7119，select2 多选）。

---

## 8. 角色卡与 Persona 的注入链

- **override 入口**（openai.js:1486-1503）：`systemPromptOverride`（角色卡 `system_prompt`）→ 覆写 `main`；`jailbreakPromptOverride`（角色卡 `post_history_instructions`）→ 覆写 `jailbreak`。两个条件均要求 `forbid_overrides !== true` 且未被禁用。
- **charDescription / charPersonality / scenario**：内容分别经 `personality_format` / `scenario_format` 模板格式化（openai.js:1359-1360）后注入对应 marker 槽位。
- **personaDescription**：仅当 `power_user.persona_description_position === IN_PROMPT` 时注入（openai.js:1424-1426）；否则走 chat 内深度注入槽位 `PERSONA_DESCRIPTION`（扩展槽位机制）。
- **角色卡深度注入字段**（Depth Prompt / Character Note）：通过扩展槽位 `DEPTH_PROMPT`（§9）实现，非 PromptManager 数据。

---

## 9. 扩展系统与深度注入（Author's Note / /inject / 角色卡 Note）

### 9.1 setExtensionPrompt：统一注册 API（script.js:8866-8875）

```js
setExtensionPrompt(key, value, position, depth, scan = false, role = SYSTEM, filter = null)
// extension_prompts[key] = { value, position, depth, scan, role, filter }
```

- `position`：`extension_prompt_types`（script.js:483-489）：`NONE=-1`（不注入）、`IN_PROMPT=0`（相对区，经 `getPromptPosition` 映射 'start'/'end'）、`IN_CHAT=1`（深度注入）、`BEFORE_PROMPT=2`（移到最前）。
- `role`：`SYSTEM=0 / USER=1 / ASSISTANT=2`（script.js:493-497，`getPromptRole` 映射，openai.js:1148-1158）。
- `depth`：in-chat 深度（§6.3 语义）。
- `filter`：按角色过滤函数（群聊场景按发言者过滤）。
- `MAX_INJECTION_DEPTH = 10000`（script.js:499）；`getExtensionPromptMaxDepth()` 直接返回 10000。

### 9.2 已知槽位（openai.js:1428-1437 `knownExtensionPrompts`）

`'1_memory'`（Summary）、`'2_floating_prompt'`（Author's Note）、`'3_vectors'`（Vectors Memory）、`'4_vectors_data_bank'`、`'chromadb'`（Smart Context）、`'PERSONA_DESCRIPTION'`、`'QUIET_PROMPT'`、`'DEPTH_PROMPT'`（角色卡 Character Note）。它们在 `preparePromptsForChatCompletion` 中被显式转成 systemPrompts（带各自 role/position，openai.js:1380-1426）；**未知名**的扩展槽位走通用循环（openai.js:1440-1447）。

### 9.3 Author's Note / 角色卡 Note 的实际通路

- **Author's Note**（authors-note.js）：内容 + position + depth + role 存于 `chat_metadata`（随聊天持久化），生成前调 `context.setExtensionPrompt(MODULE_NAME, ...)`；关闭时置空值（NONE）。
- **角色卡 Character Note**：以 `DEPTH_PROMPT` 槽位注入，depth/role 来自卡片设置；群聊/单聊切换时 `removeDepthPrompts()`（script.js:8905-8911）清理以 `inject_ids.DEPTH_PROMPT` 开头的槽位。
- **`/inject` 斜杠命令**（slash-commands.js）：把任意文本注册为扩展槽位（key 带前缀），支持 position/depth/role/scan/filter 全参数——用户级 in-chat 注入入口。
- **AN + WI 融合**（world-info.js）：`setExtensionPrompt(NOTE_MODULE_NAME, ANWithWI, ...)` 把 WI 扫描结果并入 Author's Note。
- **生命周期**：扩展关闭 → 停止调用 setExtensionPrompt → 旧值残留在 `extension_prompts` 内存表，直到被置空（关闭时显式置空是扩展自己的责任，如 authors-note.js 置 `''`）。

### 9.4 性能特征（如实记录）

`populationInjectionPrompts` 对 0..10000 每个深度做一次全量 filter——**每次生成都跑 10001 次循环**，即便没有任何 in-chat 注入。常数小（n 为注入 prompt 数 + 扩展数，通常 <20），但这是一个真实的实现性债务（用超大 depth 上限换取"无需配置 max depth"）。

---

## 10. Message / MessageCollection 层

### 10.1 Message（openai.js:3440-3706）

关键字段：`identifier`（从 Prompt 传播而来）、`role`、`content`（string 或 parts 数组，多模态时）、`name`（可选，`setName` 触发 token 重计）、`tokens`、`signature` / `reasoning`（思维链签名，仅同 API+model 时透传，openai.js:614-621）。

- `Message.createAsync(role, content, identifier)`：构造即**异步计数 token**（走 TokenHandler）。
- **identifier 传播**：Prompt.identifier → Message.identifier → ① Inspect 展示、② TokenHandler 按 identifier 记账、③ getChat 时 tool 角色带 `_id`（openai.js:4035-4040）、④ debug 日志。

### 10.2 MessageCollection / ChatCompletion（openai.js:3713-4070）

- `MessageCollection`：有序容器，可嵌套 Message 与 MessageCollection；`getChat()` 递归展平。
- `ChatCompletion`：持 `MessageCollection('root')` + `tokenBudget`（构造时 = context − response tokens，openai.js:~3955-3960）。
- 关键 API：`add(collection, position)`（**加前先 checkTokenBudget**，超预算抛 `TokenBudgetExceededError`，openai.js:4106/3398）、`insertAtStart` / `insertAtEnd`（在指定子集合内插）、`canAfford(message)`、`decreaseTokenBudgetBy`。

### 10.3 Prompt → Message 的基数关系（不是 1:1）

| Prompt 类型 | → Message 数量 |
|---|---|
| 普通相对 prompt（RELATIVE） | 1 : 1（内容非空时；空内容被 getChat 跳过） |
| `main`（被 trigger 过滤） | 1 : 0（替换为空克隆仍无内容 → 最终不出现） |
| `dialogueExamples` marker | 1 : N（每个例子块 = 1 条 system 头（newChat 标记）+ 各轮次 user/assistant 消息，`populateDialogueExamples` openai.js:1092-1090+） |
| `chatHistory` marker | 1 : N（预算内从最新向最旧装填的聊天消息 + newChat 头 + group nudge + continue nudge，populateChatHistory openai.js:876-1088） |
| in-chat（ABSOLUTE）prompt | 多条同 (depth,order,role) → 合并成 1 条（§6.5） |
| squash 开启 | 连续 system 消息再合并（§6.7） |

**即一个 Prompt 可产生 0、1 或多条 Message；多条 Prompt 也可合并为一条 Message。**

---

## 11. Import / Export

| 操作 | 导出内容 | 代码 |
|---|---|---|
| **Full Export** | 全部**用户自定义** prompts（`!system_prompt && !marker`）+ global prompt_order（含 enabled 状态）→ JSON 文件 | PromptManager.js:633-654 |
| **Character Export** | 该角色引用的自定义 prompts + 该角色的 order 列表（character 策略遗迹；global 模式下导出哑元 order） | PromptManager.js:657-672 |
| **Import** | 读 JSON → **同 identifier 直接覆盖**（confirm 弹窗："Existing prompts with same ID will be overridden"）→ order 合并 | PromptManager.js:675-721 |

- **不导出**：markers、内置 prompts 定义（Full Export 依赖目标端自带同 identifier 的默认条目，marker 靠 identifier 匹配自然对齐）、preset 的模型参数、连接设置。
- 导出的是 **prompt 子集，不是整个 Chat Completion preset**（后者是预设管理器自己的功能）。

---

## 12. Persistence（存储层 / 时机 / Migration）

### 12.1 存在哪

- **运行时内存**：`oai_settings.prompts` + `oai_settings.prompt_order`（openai.js 模块级）。
- **settings.json**（服务端用户数据目录）：settings 保存时整体序列化（含 prompts/prompt_order 快照）——**浏览器刷新后恢复的来源**。
- **Chat Completion Preset JSON**（服务端 `/api/presets/save`，openai.js:4493-4524；`getChatCompletionPreset` openai.js:4477-4483 按 `settingsToUpdate` 键白名单序列化，其中含 `prompts` 与 `prompt_order`，openai.js:369-370）——**分享/切换的载体**。加载 preset 时经 `OAI_PRESET_CHANGED_BEFORE` 事件允许扩展改写（openai.js:4745+）。
- **不在** localStorage / IndexedDB / character data 内（角色卡只通过 override 字段影响 main/jailbreak，§8）。
- UI 侧另有一份 prompt_order 的全局 settings 快照逻辑（saveSettingsDebounced 链路）。

### 12.2 Save 时机

- toggle / drag / edit / add / delete / detach / append：统一 `saveServiceSettings()` → **debounced**（saveSettingsDebounced）写 settings.json；随后等待 `SETTINGS_UPDATED` 事件（openai.js:694-696）。
- preset 文件：仅显式"Save Preset"动作写 `/api/presets/save`。

### 12.3 Migration（简述，仅为理解现状）

`registerPromptManagerMigration`（PromptManager.js:45-70）：加载 settings/preset 时，若检测到旧版扁平字段 `main_prompt` / `nsw_prompt` / `jailbreak_prompt` 存在，则把它们灌入 `prompts[]` 中对应 identifier 的条目（一次性迁移，'Default' preset 跳过）。另有 `migrateChatCompletionSettings`（openai.js:4182+）做 preset 字段/模型名迁移。这解释了 prompts 数组为何与扁平设置字段并存过。

---

## 13. Prompt Manager UI 功能 / Inspect / Dry Run / Token

### 13.1 功能清单

启停（toggle）、拖拽重排（sortable）、**Inspect**（弹窗显示该 prompt 在**本次 dry run 中实际生成的 Message**——不是配置原文）、编辑（含注入 position/depth/order/trigger/forbid_overrides）、detach、append、new、delete（仅自定义）、reset（单项恢复默认）、import、full/character export、**token 计数列**（每项显示该 identifier 的 token 数）、**阈值警告**（PromptManager.js:339-340：`warningTokenThreshold: 1500`、`dangerTokenThreshold: 500`——**绝对 token 数**：当 chatHistory 剩余 token 低于阈值时列表项变黄/变红）、错误横幅（预算耗尽等）。

### 13.2 Inspect 与 Dry Run 的实现

- **`tryGenerate`**（openai.js:698-700）：= `Generate('normal', {}, true)`——**dry run**：完整跑一遍 prepareOpenAIMessages（含 WI 扫描、扩展收集、预算装填），只是不发请求。
- dry run 完成后 `promptManager.setChatCompletion(chatCompletion)`（openai.js:1597）把整个 ChatCompletion 树交给 UI——**Inspect 显示的是真实组装产物（Message 展平视图），token 数也是真实计数**。这对 Kevera 的 Prompt Preview 是直接对标物：Kevera 的 `PromptInspectionEntry` 已经是同构设计（§17.2）。

### 13.3 TokenHandler（openai.js:3325-3387）

- 记账桶：`{ start_chat, prompt, bias, nudge, jailbreak, impersonate, examples, conversation }` + **按 prompt identifier 的细粒度 counts**（`tokenHandler.counts[identifier]`）。
- 计数走 `/api/tokenizers/openai/count`（服务端 tokenizer，tokenizers.js:846-876）+ **内容 hash 缓存**（`model-hash` 键）。
- **显示 token ≠ 上下文截断**：Prompt Manager 的 token 列是**展示/警告**；真正的预算裁剪在 `populateChatHistory` 的 `canAfford` 装填循环 + `ChatCompletion.checkTokenBudget`（强制项超预算抛 `TokenBudgetExceededError`，UI 报"mandatory prompts exceed the context size"）。

---

## 14. 世界信息与 Quiet/Control Prompts（简）

- WI before/after 各占一个 marker 槽位；`formatWorldInfo` 格式化。
- `quietPrompt`（隐藏指令）/ `impersonationPrompt` / continue nudge：作为 control prompts 在 chatHistory 之后/末尾注入（populateChatCompletion 尾部），`QUIET_PROMPT` 也是扩展槽位之一。
- groupNudge：群聊 nudge，populateChatHistory:1072-1076。

---

## 15. KeveraNext 当前 Prompt Engine 审计（只读）

### 15.1 数据模型（rust/src/prompt.rs，472 行）

```rust
CustomPromptModule { id, name, content, enabled, order: u32 }          // prompt.rs:36-42
PromptConfiguration { system_prompt, character: Option<CharacterPrompt>,
                      persona: Option<PersonaPrompt>, scenario,
                      example_dialogue: Vec<ExampleDialogueTurn>,
                      custom_modules: Vec<CustomPromptModule> }        // prompt.rs:62+
CharacterPrompt { name, definition } / PersonaPrompt { name, content }
PromptSource = System | Character | Persona | Scenario | CustomModule |
               ExampleDialogue | Conversation{message_id} | CurrentUser
PromptAssembly { messages: Vec<CanonicalMessage>, inspection: Vec<PromptInspectionEntry> }
```

### 15.2 组装管道（PromptAssembler::assemble，prompt.rs:~160-247）

**固定顺序，无任何可配置项**：

```
[system] → [character] → [persona] → [scenario]
→ [custom modules：仅 enabled，按 order 升序]（全部为独立 system 消息块）
→ [example dialogue：每 turn 一条 user/assistant 消息]
→ [projected conversation：全部 Complete 消息（含图片占位符）]
→ [current user input]
```

每块产出一条 `PromptInspectionEntry { source, label, content }`（Kevera 版 Inspect）。入口：`build_prompt`（generation.rs:719-728）= `resolve_prompt_configuration` → `load_messages` → `ContextProjection::project` → `PromptAssembler::assemble`。

### 15.3 ContextProjection（context_projection.rs，262 行）

- 过滤：仅 `MessageStatus::Complete`；剔除当前用户消息；assistant 图片显式拒绝（错误）；reasoning/tool parts 不进上下文；图片 → 文本占位符（asset_id/mime/尺寸，无 base64）。
- **无 token 预算、无历史窗口截断——全量投影**（正确性风险：长对话必然超上下文，§18）。

### 15.4 存储（schema.rs / prompt_library.rs）

```sql
prompt_presets(id, name, system_prompt, scenario, example_dialogue_json, is_default, created_at_ms, updated_at_ms)   -- schema.rs:113-122
prompt_preset_modules(id, preset_id→presets, name, content, enabled, position, UNIQUE(preset_id, position))           -- schema.rs:123-131
conversations(character_id→characters, persona_id→personas, prompt_preset_id→prompt_presets)                          -- schema.rs:24-35
```

- `resolve_prompt_configuration`（prompt_library.rs:16+）：按 conversation 三元组 JOIN 出完整 PromptConfiguration；模块按 position 排序。
- regenerate 使用**最新配置**（测试 `regenerate_assistant_replaces_response_and_uses_latest_prompt_config`，generation.rs:3943）。

### 15.5 Flutter UI

- `prompt_settings_page.dart`（732 行）：preset 列表 + 编辑器（system prompt / scenario / 例子对话 / 自定义模块 ReorderableListView 拖拽 + 启停开关 + 新建/删除对话框）。
- `prompt_preview_page.dart`（100 行）：只读 inspection 列表 = Kevera 版 Inspect。
- `conversation_profile_dialog.dart`（373 行）：会话绑定 character/persona/preset。

### 15.6 Kevera 没有的东西（与 ST 对齐差距清单）

| 能力 | ST | Kevera |
|---|---|---|
| token 预算 / 历史截断 | ✅ canAfford 装填 + 强制项预算异常 | ❌ 全量投影 |
| 槽位级重排（信息源顺序） | ✅ markers 可拖 | ❌ 固定顺序 |
| in-chat 深度注入（depth/order/role） | ✅ §6 | ❌ |
| 按生成类型条件注入（trigger） | ✅ 6 种 | ❌ |
| 模块 role（system/user/assistant） | ✅ | ❌（恒 system） |
| 角色卡 override + forbid_overrides | ✅ | ❌（无 override 概念） |
| 同类合并 / squash | ✅ | ❌（无需：无 in-chat 注入） |
| prompt 集 import/export | ✅ | ❌ |
| 扩展运行时注入点 | ✅ setExtensionPrompt | ❌ |
| token 记账 / 阈值警告 | ✅ | ❌（有 provider usage 回填，generation.rs:1127-1129，但组装前无计数） |

---

## 16. 对比分析：哪些抽象解决真问题，哪些是生态债务

### 16.1 ST 抽象中解决的是 Kevera 真实问题的

1. **token 预算感知组装**（canAfford + 强制项异常）——Kevera 当前最大的正确性缺口（§15.3），与 UI 无关，是引擎级必需品。**任何演进方案都必须先补这个，而非先做可排序 UI。**
2. **信息源槽位可排序（markers）**——ST 用 marker 解决"内容与位置解耦"：内容由运行时注入，位置由用户编排。Kevera 的 PromptSource 枚举已是同构概念（System/Character/Persona/Scenario/ExampleDialogue 对应 ST 的非 chat marker 集合），只差"顺序可配置"这一层。**语义锚点（semantic anchors）+ 有序模块正是 Kevera 既有结构的自然延伸，不是照搬。**
3. **in-chat 深度注入**（depth/order/role + 同桶合并）——解决"把指令放到模型注意力最有效的位置"这一真实需求（ST 的 Author's Note、角色卡 Note、/inject 全靠它）。对移动端 RP 应用同样成立。合并语义（同 depth+order+role 融一条）是 token 效率与可预期性的良好折中。
4. **按生成类型条件注入**——impersonate/quiet/continue 场景下省 token 且防串扰；Kevera 的编辑/重生成路径（edit_user_message_and_regenerate 等）同样存在多生成类型。
5. **角色卡 override 与 forbid_overrides**——角色卡生态（CCv3 已支持 depth_prompt 等字段，见既有 CCv3 审计）落地必需。

### 16.2 ST 复杂度中属于长期兼容/扩展生态债务的（不建议照搬）

1. **enabled 的 split-brain**（定义层无 enabled、排序层有）：为多 order 列表复用同一定义而生，global 策略下退化为纯认知负担。Kevera 单表 `prompt_preset_modules.enabled` 一列讲完同一故事，更干净。
2. **`system_prompt` 命名**：实为"出厂内置"标志却叫 system_prompt，且与 role 语义撞名（§3.7）。
3. **markers 复制进每个 preset**：默认 order + 12 个出厂条目随 preset 序列化/迁移/导出对齐（import 依赖目标端 identifier 对齐）——分布式数据漂移的温床。Kevera 把信息源锚点做成引擎常量（PromptSource）、preset 只存用户数据，是更稳的设计。
4. **dry-run 预览依赖完整 Generate 流程**（tryGenerate 跑全管线）：功能强但代价是 UI↔引擎强耦合。Kevera 的 build_prompt + inspection 已是纯函数式预览，更轻。
5. **MAX_INJECTION_DEPTH=10000 + 每次生成 10001 次空循环**：实现性债务（§9.4）。Kevera 若做 depth，用"取注入集合最大 depth"即可。
6. **服务器端 tokenizer 往返 + hash 缓存**：浏览器架构约束；Kevera 的 Rust 侧可本地计数（tiktoken-rs 等），无需 HTTP 往返。
7. **双重持久化**（settings.json 快照 + preset 文件，靠 migration 对齐）：Kevera SQLite 单源已规避。

### 16.3 文档与代码漂移的警示

ST 官方文档对 role 排序的描述与代码不一致（§6.5）——可排序注入系统的语义复杂到"文档都写错过"。Kevera 若引入 depth/order 语义，**必须以引擎行为测试（golden test）而非文档为规范源**，并且语义要显著简化（如：只保留 depth + 合并规则，砍掉 order 的 0-9999 全域）。

---

## 17. 结论与建议（供决策，非实现）

回答任务的核心问题：

> **SillyTavern 当前 Prompt Manager 如何把大量异构 Prompt Source 转化成最终 Chat Completion message sequence？**

答：**双层模型 + 双通道注入**。"定义层（prompts[]）+ 排序层（prompt_order[]）"分离；信息源以 marker（identifier 匹配的空槽）形式进入相对排序通道，用户 prompt 与运行时扩展内容可改走绝对通道（depth/order/role 分桶、同桶合并、最新在前数组上 splice(i) 后整体 reverse）；组装全程 token 预算感知（强制项超预算即失败、历史从新到旧装填截断），最后可选 squash 连续 system 消息，展平成 provider 消息序列。

> **其中哪些抽象解决的是 Kevera 真实存在的问题，哪些只是 SillyTavern 长期兼容与扩展生态造成的复杂度？**

答：见 §16.1 / §16.2。一句话：**预算、槽位排序、深度注入、条件触发是真问题；split-brain enabled、system_prompt 命名、marker 随 preset 序列化、dry-run 全管线、万级 depth 扫描、服务端 tokenizer 是生态债。**

### 17.1 对既定路线的判断

维持「semantic anchors + ordered custom prompt modules + optional in-chat injection」的演进方向**成立且被本次研究支持**：

1. **semantic anchors**：Kevera 的 PromptSource 已等价于 ST 的非 chat markers，且更干净（引擎常量 vs preset 内复制）。不需要动。
2. **ordered custom prompt modules**：Kevera 已有（prompt_preset_modules.order）。缺口只在「模块无 role」与「锚点顺序不可配」两个增量，都是纯加法。
3. **optional in-chat injection**：ST 验证了需求真实性（Author's Note / 角色卡 Note / /inject 三个高频功能全靠它）。若做，建议吸收 ST 的合并语义但砍掉 order 全域（例如固定同 depth 同 role 即合并，或仅 2-3 档 order），并把 depth 上限设为一个小常数（如 64），配合 per-conversation（chat_metadata 式）持久化而非 preset 持久化。
4. **第一优先级不是注入，而是 token 预算**：Kevera 无截断全量投影（§15.3）在长对话下必然失败——这是 ST 侧 `populateChatHistory`/`checkTokenBudget` 解决的、与所有排序能力无关的独立正确性问题。

**不建议照搬 PromptManager.js 的数据结构**（prompts[]+prompt_order[] 双数组、enabled 分裂、marker 随 preset 序列化）——它们服务于 ST 的 web 端 preset 分发生态，Kevera 的 SQLite 单源 + 引擎常量锚点结构在这些维度上本就优于照搬结果。

**本报告到此为止，不实现 Prompt Engine V2。**

---

## 18. 附录 A：关键文件与行号索引

| 主题 | 文件:行号 |
|---|---|
| INJECTION_POSITION 枚举 | PromptManager.js:37-40 |
| DEFAULT_DEPTH / DEFAULT_ORDER | PromptManager.js:31-32 |
| Prompt 类字段 | PromptManager.js:157-198 |
| shouldTrigger | PromptManager.js:1549-1553 |
| getPromptCollection | PromptManager.js:1516-1541 |
| prompt_order 读写 | PromptManager.js:1207-1240 |
| append/detach/addPrompt | PromptManager.js:961-1000 |
| reset 默认内容 | PromptManager.js:505-545 |
| Full/Character Export、Import | PromptManager.js:633-721 |
| 阈值常量 1500/500 | PromptManager.js:339-340 |
| chatCompletionDefaultPrompts | PromptManager.js:2001-2081 |
| promptManagerDefaultPromptOrder | PromptManager.js:2083-2136 |
| migration | PromptManager.js:45-70 |
| setOpenAIMessages（最新在前） | openai.js:561-640 |
| setupChatCompletionPromptManager | openai.js:666-700 |
| populationInjectionPrompts | openai.js:801-866 |
| populateChatHistory | openai.js:876-1088 |
| getPromptPosition / getPromptRole | openai.js:1131-1158 |
| populateChatCompletion | openai.js:1176-1332 |
| preparePromptsForChatCompletion | openai.js:1358-1503 |
| knownExtensionPrompts | openai.js:1428-1437 |
| prepareOpenAIMessages | openai.js:1533-1615 |
| TokenHandler | openai.js:3325-3387 |
| Message / MessageCollection / ChatCompletion | openai.js:3440-4070 |
| squashSystemMessages | openai.js:3827 |
| saveOpenAIPreset / getChatCompletionPreset | openai.js:4477-4524 |
| sendOpenAIRequest | openai.js:3044 |
| extension_prompt_types / roles / MAX_INJECTION_DEPTH | script.js:483-499 |
| setExtensionPrompt / removeDepthPrompts | script.js:8866-8911 |
| Generate → prepareOpenAIMessages | script.js:5226 |
| trigger 选项（HTML） | index.html:7305-7315 |
| Kevera：PromptAssembler | rust/src/prompt.rs:160-247 |
| Kevera：ContextProjection | rust/src/context_projection.rs:15+ |
| Kevera：build_prompt | rust/src/generation.rs:719-728 |
| Kevera：resolve_prompt_configuration | rust/src/storage/prompt_library.rs:16+ |
| Kevera：schema | rust/src/storage/schema.rs:24-131 |

## 19. 附录 B：官方文档与代码不一致清单

1. `prompt-manager.md:213-215` role 排序 "User, AI Assistant, System"（自上而下）vs 代码 `assistant → user → system`（openai.js:833-835 + 数组 reverse 语义）。**以代码为准**；index.html 内嵌 tooltip 与代码一致。
2. `getExtensionPromptMaxDepth` 中被注释掉的"取实际最大深度"实现（script.js:3224-3229）——说明万级上限是主动选择而非历史巧合。

## 20. 附录 C：Git（KeveraNext，报告完成时）

研究开始时 HEAD 为 `314d247`；研究期间用户并行提交了 foreground service 修复，交付时状态如下（本任务仅新增报告一个文件，未触碰任何其他改动）：

```text
branch:   main
commit:   8234254 fix(platform): stop idle foreground service after stale stop or cancel
working tree（untracked）:
  ??  android/build/                                     （外部构建产物，非本任务）
  ??  docs/plans/                                        （外部计划文件，非本任务）
  ??  docs/sillytavern_character_card_v3_audit.md        （既有文件，非本任务）
  ??  docs/sillytavern_prompt_manager_audit.md           （本任务唯一新增产出）
tracked files: 无修改（git diff 为空）
```

上游研究克隆位于 `/tmp/kevera-research/`（SillyTavern @ 8172dcd，SillyTavern-Docs @ 70e5e4d），未 vendor，未修改。


## 21. KeveraNext 复核与修复（2026-09-07）

复核基线：`main @ a0a47a47b646a9cfd1defc04a73144f04574e7e9`，包含工作区已有的自定义模块标题修复。本节记录当前实现变化，不重写上游历史研究结论。

| 问题 | 修复后的行为 | 验证依据 |
|---|---|---|
| 模块标题混入正文，固定块也自动加标题 | 固定块、自定义模块均只发送非空正文；名称/来源仅供管理与检查。正文自己写的标题保留 | 既有精确正文与顺序测试覆盖 System、Character、Persona、Scenario、Scene State 和自定义模块 |
| 注入深度受此前插入模块影响 | 按原始聊天序列计算插入槽位；从前到后插入并补偿偏移，同槽位以 layout 排序；注入不计入其他模块的深度 | `injection_depth_is_independent_of_other_modules_and_layout_order` |
| Preview 与发送的当前输入位置不同 | 草稿先作为聊天序列最后一条用户消息参与组装；后置模块、depth=0/1 与发送一致 | `draft_and_persisted_input_have_identical_layout_and_injection_positions` |
| Continue/impersonate 指令意外匹配触发词 | 控制指令独立追加；触发文本只取草稿或最新真实用户消息的 Text parts，并在裁剪前固定 | `keyword_context_ignores_control_instructions_and_image_metadata_after_truncation` |
| 工具定义与工具续轮绕过预算 | 工具名称、描述、Schema 先占用强制预算；每次 Provider 调用前检查消息、工具定义和响应预留；超限明确失败，不静默删除工具结果 | `tool_definitions_and_tool_continuations_cannot_bypass_prompt_budget`，验证首次超限不调用 Provider、续轮超限仅调用一次 Provider 且落库 Failed |

### 21.1 保留的设计边界

- §15 的“无预算、无布局、无深度注入”已被 Phase 15 实现取代。
- 关键词触发与逐模块独立消息是实施后明确记录的选择，并非遗漏 ST 生成类型过滤或同桶合并。
- 注入作用于裁剪后聊天窗口；depth=0 在最新聊天消息之后，depth=1 在其之前，过深时夹到窗口开头。控制指令位于组装结果末尾，不计入聊天深度。
- 预算仍使用本地启发式估算，不宣称是各模型真实 token 数上界。Provider 包装与不透明续接元数据可能有额外成本；预览消息行不单列工具定义的估算值。
- 聊天组装与预算仍归 Rust；本轮没有改变 Flutter/Rust 公共接口、数据库格式或 Provider 协议。

### 21.2 本轮验证

- Rust：`cargo fmt --all -- --check`、`cargo clippy -p kevera_core --all-targets --all-features -- -D warnings` 通过。
- Rust 全量：`cargo test -p kevera_core`，454 passed、0 failed、3 ignored；忽略项未执行。
- Flutter 定向：`flutter test --no-pub test/prompt_preview_ui_test.dart test/prompt_settings_ui_test.dart`，4 项通过。
- 未运行 APK 构建或 HyperOS 真机验收；本轮修改为 Rust 提示词行为与文档，公共 Bridge/数据库格式未变。
