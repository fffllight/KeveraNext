# SillyTavern Character Card V3 Audit

> **2026-09-14 implementation note:** 角色卡互操作已进入当前源码。实际支持范围、
> 当前 Helper 的交互边界和本轮验证见 [SillyTavern 互操作](sillytavern_interop.md)；
> 下文保留为历史研究基线，不代表当前实现状态。

> Research date: 2026-09-03
> 状态：只读调研报告（Investigation / Design Report）。本报告不含任何实现代码，
> 不代表 Phase 14 已被批准。所有结论基于当日各仓库 HEAD 的实际源码，非二手资料。
>
> **合并说明**：本文件是 2026-09-03 两份独立审计的合并终版——本审计与一份
> 外部模型审计（交叉审阅对象）。两份审计的全部事实主张均已逐项回到上游
> 源码验证；对方的失效引用（Extension-GroupGreetings 的 `f7136eb` SHA 在
> 上游不存在，实际 HEAD 为 `52e74dd`）与两处事实错误（PNG 导入并非
> "pixel buffer used directly"而是必然 Jimp 重编码；JSON 导出信封并非恒为
> v2）已被修正后吸收。两份审计仅存的设计判断分歧（round-trip 策略 A/B）
> 在 §21 显式标注，决策权归 Phase 14 kickoff。
>
> **Roadmap note (2026-09-04):** §22–§23 中的 Phase 15/16 编号是实施前的历史提案。
> 实际 Phase 15 用于 Prompt Engine V2，Phase 16 用于 Liquid Glass UI；World Book
> 仍是未编号的延期项，不属于 Phase 16。

---

## 1. Executive Summary

- 2026-09-03 当前的"最新 Character Card 格式"是 **CCv3（`spec: "chara_card_v3"` /
  `spec_version: "3.0"`）**，官方规范为 kwaroran/character-card-spec-v3 的 `SPEC_V3.md`
  （2024-07-20 之后无修订，可视为事实冻结的 de facto standard）。
- **SillyTavern v1.18.0（release 分支）是 CCv3 的部分实现**：导入侧接受
  JSON / PNG / YAML / CHARX / BYAF 六种文件；导出侧只产出 PNG 与 JSON，
  **不导出 CHARX**。
- PNG 载体采用 **`chara` + `ccv3` 双 tEXt chunk**：`chara` 存内部原样 JSON，
  `ccv3` 存强制改写 spec 头为 v3 的副本；读取时 **`ccv3` 优先**。
- ST 对 V3 的校验**只查信封**（spec / spec_version / data 存在），不校验任何
  data 内字段；规范里 MUST 的字段（如 `group_only_greetings`）ST core
  **既不消费也不产出**。
- ST 的导入是 **"整卡原样保存 + 规范化镜像"** 模型：PNG 内部存完整 JSON
  （含未知字段），另在顶层维护 V1 兼容镜像。round-trip 接近无损。
- KeveraNext 当前 domain 与 CCv3 的差距是**结构性**的：Character 仅有
  `name/definition`，无 greetings、lorebook、depth 注入、tags、creator 元数据、
  卡图绑定。现有 PromptPreset 的字段语义与卡内字段语义**不可直接互换**
  （system_prompt 是 override 语义，scenario/mes_example 属于角色而非预设）。
- 建议 Phase 14 采用 **"解析已知字段 + 原样保存 raw payload（Strategy B）"**
  的最小互操作范围：JSON/PNG 导入导出为 Must，CHARX 导入为 Should，
  角色书、BYAF、正则扩展全部延后。

---

## 2. Research Baseline

| Source | Repository | Branch / tag | Commit SHA | Version / date |
| --- | --- | --- | --- | --- |
| SillyTavern（正式行为） | `SillyTavern/SillyTavern` | `release`（仓库默认分支，`origin/HEAD → origin/release`） | `8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8` | v1.18.0（package.json），提交日期 2026-07-07 |
| SillyTavern（开发分支，仅对照） | 同上 | `staging` | `4613abc26e5d00791e02038f6a9940da52c7d0e2` | 2026-09-01，未用于结论 |
| 1.18.0 release tag | 同上 | `refs/tags/1.18.0` | `51ad27fb86d39a3daca3adaa970375c9670c12df` | 2026-05-03，是 release HEAD 的祖先 |
| CCv3 规范 | `kwaroran/character-card-spec-v3` | `main` | `f3a86af019fbd99f788f7a1155f399655b34ab35` | 最后提交 2024-07-20 |
| 官方文档 | `SillyTavern/SillyTavern-Docs` | `main` | `70e5e4d3c239253fca4692fe82e3936cb9c4b1b1` | 2026-07-09 |
| 官方扩展 GroupGreetings | `SillyTavern/Extension-GroupGreetings` | `main` | `52e74dd35dd6f1cfe7dbd9ce3b8b6c4a2ac1fba1` | 2026-04-06（`group_only_greetings` 的真实消费方，见 §7） |
| KeveraNext（本地仓库） | `fffllight/KeveraNext` | `main` | `8a67eb2f48d551da99468b801572176378ec483e` | 工作树另有既有未提交改动（见 §18） |

分支语义（Docs `Installation/index.md` @ 70e5e4d）：`release` = 官方推荐、
月度更新的稳定分支；`staging` = 每日多次更新、面向 power user 的前沿分支。
**因此本报告以 release 分支 HEAD（8172dcd）代表 SillyTavern 当前正式行为。**
staging 与 release 在字符卡管线上无格式差异（diff 集中在 provider 与测试）。

调查用的三个上游仓库克隆在 `/tmp/research/`，未 vendor 进 KeveraNext，
未修改其中任何文件。

---

## 3. Current Standard Status

对"支持 V3"必须拆成五件不同的事（全部基于源码验证）：

| 维度 | 结论 | 证据 |
| --- | --- | --- |
| CCv3 spec defines | `SPEC_V3.md` 完整定义信封、data 字段、lorebook、assets、decorator、CBS 宏；`concepts.md` 自我声明过时，以 SPEC_V3.md 为准 | character-card-spec-v3@f3a86af `concepts.md` L1-2 |
| SillyTavern imports | JSON/PNG/YAML/CHARX/BYAF；V3 卡导入时按"有 spec 字段"分支走 `readFromV2` 规范化 | `src/endpoints/characters.js` L1558-1581（formatImportFunctions） |
| SillyTavern exports | 仅 PNG（chara+ccv3 双 chunk）与 JSON（信封 + V1 镜像）；**无 CHARX 导出** | `src/endpoints/characters.js` L1644-1685；`public/index.html` L6406-6409（UI 只提供 png/json 两项） |
| SillyTavern UI exposes | 编辑面板暴露 description/personality/scenario/first_mes/alt greetings/mes_example/system_prompt/PHI/character note(=depth_prompt)/talkativeness/tags/creator 元数据 | `public/script.js` L8743-8746；Docs `Usage/Characters/index.md` |
| SillyTavern prompt runtime consumes | description/personality/scenario/example/system_prompt/PHI/depth_prompt 经 `getCharacterCardFieldsLazy` 进入装配；`group_only_greetings`、`nickname`、`creator_notes_multilingual`、`assets`（UI 部分）core 不消费 | `public/script.js` L3343-3456 |

**规范状态判定：CCv3 是"事实稳定 / 官方文档冻结 / SillyTavern 部分实现"的
de facto standard。** 规范 README 的 Current Status 清单已勾选"Get approval
from developers"与"Living Standard"（自述为获多方开发者认可的活标准），
但仓库 2024-07 后无任何提交——**自述 Living Standard、实际冻结**并存，
引用时应按"冻结的社区标准"对待。ST 实现了其容器的导入与
大部分 prompt 语义，但未实现 `group_only_greetings`、`nickname` 替换、
`assets` 导出、18/20 decorator、`{{hidden_key}}` 等规范条款。

---

## 4. CCv3 Envelope

规范定义（character-card-spec-v3@f3a86af `SPEC_V3.md` L75-113）：

```ts
interface CharacterCardV3 {
  spec: 'chara_card_v3'          // MUST 精确等于 "chara_card_v3"
  spec_version: '3.0'            // MUST 为 "3.0"；按 float 解析比较版本
  data: { /* 见 §5 */ }
}
```

- `spec_version` 解析为 float：> 3.0 视为更新版本（应提示用户但仍导入），
  < 3.0 视为旧版本（SPEC_V3.md L125-133）。
- **V3 是 V2 的超集**（除变更/删除字段），V1/V2 卡片依赖这一兼容链被 ST 接收。
- 未知字段策略（SPEC_V3.md L115-117）：应用 *SHOULD* 忽略未定义字段但**不得拒绝导入**；
  *MAY* 保存未知字段以便安全导出；应用自有数据只能放 `data.extensions`。
- ST 实际校验（`src/validator/TavernCardValidator.js` L143-168）：
  `#validateSpecV3` 只查 `spec === 'chara_card_v3'`；
  `#validateSpecVersionV3` 只查 `3.0 <= Number(spec_version) < 4.0`；
  `#validateDataV3` 只查 data 是对象。**data 内没有任何字段级校验。**
  该 validator 目前仅在 `/merge-attributes` 服务端合并更新路径使用（characters.js L1271 附近），
  普通 `/import` 路径并不调用它。

---

## 5. Complete Field Reference

规范全部 data 字段（SPEC_V3.md L73-112，required/optional 以规范为准，
ST 行为以源码为准）：

| Field | Type | Spec | ST 导入 | ST UI | ST Runtime | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| `name` | string | MUST | sanitize 后作为文件名 | ✔ | `{{char}}` 宏、消息作者名 | ST 另存 V1 镜像 `name` |
| `description` | string | MUST | ✔ | ✔ | 主描述，`main` prompt 区 | |
| `personality` | string | MUST | ✔ | ✔ | `personality_format` 包裹 | ST 默认格式 `{{personality}}` |
| `scenario` | string | MUST | ✔ | ✔ | `scenario_format` 包裹 | |
| `first_mes` | string | MUST | ✔ | ✔ | 新聊天首条 assistant 消息 | 见 §7 |
| `mes_example` | string | MUST | ✔ | ✔ | `<START>` 分块 few-shot | 见 §8 |
| `system_prompt` | string | MUST | ✔ | ✔（Advanced） | 可选 override `main` | 见 §9 |
| `post_history_instructions` | string | MUST | ✔ | ✔ | 可选 override `jailbreak` | 见 §9 |
| `alternate_greetings` | string[] | MUST | ✔ | ✔ | swipe/选择替代首消息 | |
| `group_only_greetings` | string[] | **MUST 存在** | 仅作为未知字段保存 | ✘ | ✘ core 不消费 | ST core 零引用（全库 rg 无匹配） |
| `creator_notes` | string | MUST（V3 变更） | ✔ | ✔ | 非提示词，编辑面板展示 | |
| `creator_notes_multilingual` | Record<string,string> | optional | 保存但 UI 不用 | ✘ | ✘ | |
| `tags` | string[] | MUST | ✔ 且导入 ST 标签系统 | ✔ | 非提示词 | `importCharactersTags()` script.js L10440 |
| `creator` | string | MUST | ✔ | ✔ | 非提示词 | |
| `character_version` | string | MUST | ✔ | ✔ | 非提示词 | |
| `source` | string[] | optional | 保存 | ✘ | ✘ | 规范禁止用户编辑 |
| `creation_date` | number (unix s) | optional | **ST 不写此字段** | ✘ | ✘ | ST 用自有 `create_date` ISO 字符串 |
| `modification_date` | number (unix s) | optional | 不写 | ✘ | ✘ | |
| `character_book` | Lorebook? | optional | ✔ 转存外部 WI 文件 | ✔ | 见 §11 | |
| `assets` | Asset[]? | optional | CHARX 路径提取文件 | ✘（无 assets 编辑） | ✘（不进 prompt） | 见 §12 |
| `nickname` | string? | optional | 保存 | ✘ | ✘ `{{char}}` 仍用 name | |
| `extensions` | Record<string,any> | MUST | ✔ 深合并保留 | 部分 | depth_prompt 被消费 | 见 §10 |

ST 在此之上附加**非规范的私有字段**（`src/endpoints/characters.js`
`readFromV2` L504-557、`charaFormatData` L565-657、`public/scripts/char-data.js`
typedef）：

- 顶层 V1 镜像：`name/description/personality/scenario/first_mes/mes_example/talkativeness/fav/tags`；
- 顶层私有：`avatar`（=png 文件名，事实主键）、`chat`（当前聊天文件名）、
  `create_date`（ISO 字符串）、`creatorcomment`；
- `data.extensions` 内的 ST 私有键：`talkativeness`、`fav`、`depth_prompt`、
  `world`（关联外部 World Info 文件名）。

null / missing / "" 的实际处理（以 `readFromV2` / `charaFormatData` 源码为准）：

- **missing**：`readFromV2` 对映射字段取 `data.*`，undefined 时告警并保留旧值或默认值；
  `importFromJson` 的 V1 分支用 `?? ''` 兜底。ST 容忍一切缺失。
- **null**：当作值透传（无特殊处理），后续 UI 读取时多以 `??`/`||` 兜底。
- **""**：合法值；prompt 侧空字符串字段会在装配时被跳过
  （如 `getCharacterCardFieldsLazy` 返回空串后相应 prompt 块不生成）。
- **[] / {}**：合法空集合；`alternate_greetings: []` 即无替代问候。

结论：**规范的 MUST 与 ST 的容错是两回事**——ST 把所有 data 字段当
"尽量有"处理，仅信封字段决定路由。

---

## 6. Prompt Runtime Semantics

装配入口：`public/script.js` `getCharacterCardFieldsLazy()`（L3343）产出
system / jailbreak / description / personality / scenario / persona / examples，
交 `public/scripts/openai.js`（chat completion 路径）或 storyString 路径
（text completion，script.js L4644+）。

Chat Completion 路径（openai.js `preparePromptsForChatCompletion` L1358-1450）：

```
system prompts（in order）:
  worldInfoBefore      ← 世界信息（前）
  main                 ← charDescription（description）+ enhance_definitions 等
  personaDescription   ← 用户 persona
  personality          ← charPersonality × personality_format（默认 '{{personality}}'）
  scenario             ← scenario × scenario_format
  enhanceDefinitions / nsfw / jailbreak(PHI)
  worldInfoAfter       ← 世界信息（后）
  (objection / continueNudge 等)
then: chat history + messageExamples + currentUser input
in-chat 注入: DEPTH_PROMPT（角色 depth_prompt / Author's Note）按 depth 插入
```

关键行为：

- **description**：始终进入 `main` prompt 区（role=system）；为空则整个块缺失。
  `{{char}}/{{user}}` 宏在发送前展开（`substituteParams`）。
- **personality**：独立 system 块，格式由 `oai_settings.personality_format`
  控制（默认 `'{{personality}}'`，openai.js L112/L429）。与 description
  是并列块，不合并。
- **scenario**：独立 system 块，`scenario_format` 包裹（L1359）。
- Text Completion 路径（script.js L4628-4638）：`power_user.prefer_character_prompt`
  为真且卡内有 system_prompt 时，用卡值整体替换默认 sysprompt，并把
  `power_user.sysprompt.content` 作为 `{{original}}` 一次性替换源
  （L4630-4632）；否则用默认。
- **深度注入**：`depth_prompt` / Author's Note 通过
  `setExtensionPrompt(inject_ids.DEPTH_PROMPT, text, IN_CHAT, depth, allowWIScan, role)`
  （script.js L4420-4426）按消息深度插入对话中，role 默认 system。
- 世界信息：`getWorldInfoPrompt()`（world-info.js L892）产出
  before/after 两段 + EM 示例段，见 §11。

---

## 7. Greetings

**`first_mes` 是对话种子（conversation message），不是 prompt 指令、
不是 few-shot。** 开始新聊天时，ST 将其渲染为第一条 **assistant** 消息
（含 `{{user}}/{{char}}` 宏展开）写入 chat 文件；此后它作为普通历史参与
上下文。选择其它问候不会删除历史首条，而是替换当前 chat 的第一条消息。

- `{{greeting::N}}` 宏（env-macros.js L138-164）：`N=0` → `first_mes`，
  `N>=1` → `alternate_greetings[N-1]`。
- **alternate_greetings 的语义是"候选替换"**：swipe / 问候选择器中与
  first_mes 并列，选中后**替换**首条 assistant 消息，不追加。
- `group_only_greetings`：规范要求实现"仅群聊使用的额外问候"，
  **ST core 零引用**（透传保存，core 运行时行为不存在，语义由官方扩展
  补全，见下）。规范文本自身对该字段的 MUST 措辞
  （SPEC_V3.md L195-199）与生态现实（主要消费方 RisuAI）存在错位。

**群聊问候（core）**：群聊首次发言时 core 从
`[first_mes, ...alternate_greetings]` 中**随机**挑一条作为该成员首消息
（group-chats.js `getFirstCharacterMessage` L577-590），并发出
`CHARACTER_FIRST_MESSAGE_SELECTED` 事件（L591-596）。

**官方扩展 Extension-GroupGreetings**（Priority 4 核实，仓库
SillyTavern/Extension-GroupGreetings，HEAD 52e74dd 2026-04-06）：
- **非 core**：监听 `CHARACTER_FIRST_MESSAGE_SELECTED` 事件替换输出；
- 读卡时 `data.group_only_greetings`（V3 字段）优先、回落
  `data.extensions.group_greetings`（legacy）；保存时双写两处；
- 模式存 `data.extensions.group_greetings_mode`：0=随机、1=弹窗挑选
  （未选/点 Random 按钮则 `_.sample` 兜底）。
即：该字段的真实语义由**官方扩展**补全，core 只负责透传保存。
Kevera 若无群聊功能，仅原样保留字段即可。

---

## 8. Example Dialogue

`mes_example` 语法：以 `<START>` 分隔的多块对话示例；块内行首
`{{user}}:` / `{{char}}:`（或 persona 名）标注说话人。

ST 解析（script.js `getMessageExamples` L3443-3456 + openai.js
`parseExampleIntoIndividual` L720）：

- 不以 `<START>` 开头则自动补一个；
- `split(/<START>/gi).slice(1)` 得到块数组；
- Chat Completion 路径：`parseExampleIntoIndividual(replaced, true)` 把
  块切成消息对——块内按说话人行（`{{user}}:`/`{{char}}:` 或 persona 名）
  归类，`<START>` 边界生成 `example_user`/`example_assistant` 系统块；
  **群聊时附加角色名到示例消息**（`appendNamesForGroup`，L737、L753-775）；
  作为 `messageExamples` 附在历史之后（few-shot）；
- Text Completion 路径：块以 `example_separator`（默认 `New Example` 或
  空行）拼接进 storyString；instruct 模式下用 `<START>` 作块头
  （L3452）。
- `{{user}}/{{char}}` 在示例内同样被宏展开为实际名字。

**Kevera 注意**：Kevera 的 `ExampleDialogueTurn{role: User|Assistant, content}`
与 ST 的"文本块 + 说话人前缀"是两种表示，导入时需要真正的解析器
（识别 `<START>` 与说话人行），不能把 raw `mes_example` 字符串塞进
`content`。

---

## 9. System / Post-History Prompts

两个高级字段都是 **override（整段替换）语义**，且都受用户偏好开关控制：

- **`system_prompt`**：
  - Chat Completion（openai.js L1486-1493）：`systemPromptOverride` 非空、
    卡的 `forbid_overrides !== true`、且 prompt 未被用户禁用时，
    **整体替换** `main`（默认系统 prompt）的内容；
  - 用户开关 `power_user.prefer_character_prompt`（script.js L3356-3358）
    决定卡值是否参与；默认关闭时卡值被忽略；
  - 为空字符串：override 分支不触发，回落到应用默认系统 prompt；
  - `{{original}}`：一次性替换宏（MacroEnvBuilder.js L143-150），
    展开为**被替换掉的默认 prompt 全文**，第二次出现返回空串——
    用于"默认 + 追加"的卡写法 `{{original}}\nExtra rules...`。
- **`post_history_instructions`（UI 名称 Post-History Instructions / 越狱位）**：
  - 同样是替换语义，目标是 `jailbreak`（PHI）prompt 位
    （openai.js L1497 `jailbreakPrompt`），开关
    `power_user.prefer_character_jailbreak`；
  - 位置在 chat history **之后**、当次用户输入之前，是"最后的指令"位。
  - `forbid_overrides` 标志可禁止卡的任何 override。

**Kevera 结论**：这两个字段不能映射到 Kevera `PromptPreset.system_prompt`
——后者是"全局字段"，前者是"角色携带的可选整段覆盖 + 宏引用原文"，
语义不同。强行映射会丢失 override/`{{original}}` 语义。

---

## 10. Character Note / Extensions

`data.extensions` 是规范的开放扩展区。ST 实际使用的键（区分归属）：

| Key | 归属 | Schema | Runtime |
| --- | --- | --- | --- |
| `depth_prompt` | **Core ST** | `{ prompt: string, depth: number, role: 'system'|'user'|'assistant' }`（characters.js `charaFormatData` L624-626 写入；script.js L4420-4426 读取） | in-chat 注入（见 §6）；UI 名称 Character Note |
| `talkativeness` | Core ST | number 0..1（script.js L548 默认 0.5） | 群聊发言频率，非 prompt |
| `fav` | Core ST | boolean | 收藏标记，非 prompt |
| `world` | Core ST | string（外部 WI 文件名） | 绑定已导入的 lorebook |
| `risu`/sprites 数据 | 第三方（RisuAI） | base64 精灵 | 导入时由 `importRisuSprites()`（src/endpoints/sprites.js）落盘为精灵文件 |
| `regex` 脚本数据 | 第三方扩展 | Regex 脚本数组 | 由 regex 扩展解释，core 不执行 |
| TavernHelper 等键 | 第三方扩展 | 各异 | Kevera 应视为未知数据 |

**depth_prompt 是 Kevera 将来 Custom Prompt Module / injection 设计的最直接
参考**：它是"角色携带、按深度插入、带角色"的最小注入单元，schema 就三个字段；
**缺省值 depth=4、role='system'**（`depth_prompt_depth_default`/
`depth_prompt_role_default`，script.js L549-550），UI 名称为 Character Note。

`nickname`：规范说 `{{char}}/<char>/<bot>` 应替换为 nickname、
为空回落 name（SPEC_V3.md L143、L572）；**ST core 未实现**（`{{char}}` 宏取
`env.character.name`，env-macros.js L23；全库无 nickname 消费点）。

---

## 11. Character Book / Lorebook

规范 schema（SPEC_V3.md L209-259）：

```ts
type Lorebook = {
  name?: string
  description?: string
  scan_depth?: number
  token_budget?: number
  recursive_scanning?: boolean
  extensions: Record<string, any>
  entries: Array<{
    keys: string[]
    content: string
    extensions: Record<string, any>
    enabled: boolean
    insertion_order: number
    case_sensitive?: boolean
    use_regex: boolean          // V3 新增，required
    constant?: boolean          // V2 optional → V3 required to implement
    name?: string
    priority?: number
    id?: number|string
    comment?: string
    selective?: boolean
    secondary_keys?: string[]
    position?: 'before_char' | 'after_char'
  }>
}
// lorebook 单独文件信封: { spec: 'lorebook_v3', data: Lorebook }
```

ST 双向转换（这是理解互操作的关键）：

- **卡 → ST**（world-info.js `convertCharacterBook` L5498-5560）：把
  `entries[]` 转为 ST 内部 `entries{uid:...}` map；`position: 'before_char' → 0
  (before)`, `'after_char' → 1 (after)`；`id → uid`；`use_regex` 缺省按 V2
  语义处理；`originalData` 原样保留用于回写。导入时弹窗确认
  （`importEmbeddedWorldInfo` L5612+），存为**独立 World Info 文件**，
  卡内 `data.character_book` 清空（world-info.js L5994-5995），改用
  `data.extensions.world` 引用。
- **ST → 卡**（characters.js `convertWorldInfoToCharacterBook` L663-729）：
  ST 内部条目远比 CCv3 schema 丰富——`world_info_position` 有 8 个值
  （before=0, after=1, ANTop=2, ANBottom=3, atDepth=4, EMTop=5, EMBottom=6,
  outlet=7，world-info.js L855-864），另有 probability/sticky/cooldown/
  recursion/automationId/role/depth/group 等字段。转换时仅 0/1 能映射进
  `position`，**其余 position 与高级字段全部塞进 `extensions`**
  （position 原值、exclude_recursion、display_index 等，L682-690）；
  `use_regex` 恒为 true（"ST keys are always regex"）。
- 运行时：`getWorldInfoPrompt` → `checkWorldInfo` 做 key 扫描、
  递归、预算、概率激活，产出 worldInfoBefore/After 注入（§6）。

**CCv3 decorators（共 20 个 + `@@@` fallback 链）是**规范定义的 Lorebook
内容内联指令**（SPEC_V3.md L420-556，全清单已核对）：`@@activate_only_after`、
`@@activate_only_every`、`@@keep_activate_after_match`、
`@@dont_activate_after_match`、`@@depth`、`@@instruct_depth`、
`@@reverse_depth`、`@@reverse_instruct_depth`、`@@role`、`@@scan_depth`、
`@@instruct_scan_depth`、`@@is_greeting`、`@@position`、
`@@ignore_on_max_context`、`@@additional_keys`、`@@exclude_keys`、
`@@is_user_icon`、`@@dont_activate`、`@@activate`、`@@disable_ui_prompt`。
**ST core 仅实现其中两个**：`@@activate` / `@@dont_activate`
（world-info.js L100 `KNOWN_DECORATORS` + `parseDecorators()` L4540-4570，
含 `@@@` 回退链剥离；语义为"强制激活 / 永不匹配"）。其余 18 个
decorator ST 忽略——ST 用结构化字段表达同等语义。Kevera
将来解析 lorebook 时必须意识到：同一条 entry 的语义可能存在于结构化字段
（ST 卡）或 decorator（Risu 卡）两处；content 原文（含 decorator 行）
应保留，不解释也不主动剥离。

---

## 12. Assets

规范（SPEC_V3.md L161-193）：

```ts
assets?: Array<{ type: string; uri: string; name: string; ext: string }>
```

- **type**：`icon` / `background` / `user_icon` / `emotion` + 应用自定义
  （自定义须以 `x_` 前缀）。`icon` 且 `name: 'main'` = 主图标；
  `assets` 缺省时视为 `[{type:'icon', uri:'ccdefault:', name:'main', ext:'png'}]`。
- **uri** 允许：HTTP/HTTPS URL、base64 data URL、`embeded://path`
  （容器内路径，注意规范故意沿用 RisuAI 的拼写错误"embeded"）、
  `ccdefault:`。应用 MUST 支持 `embeded://` 与 `ccdefault:`。
- **ext**：小写、无点；应用 SHOULD 至少支持 png/jpeg/webp。
- 主 PNG 图片本身与 `data.assets` 的关系：**规范把"卡所在的那张 PNG"视为
  `ccdefault:` 指向的默认 icon**，`assets` 是附加资源；ST 实践里主 PNG
  就是头像/卡面（重编码为 512×768 常规尺寸，见 §14），`data.assets`
  里的条目是额外资源。

ST 实现（`src/charx.js`）：

- 仅在 **CHARX 导入路径**消费 `data.assets`：`collectCharXAssets`（L172-198）
  取 `data.assets[].uri`，识别 `embeded://`、`embedded://`（纠错）、
  `__asset:`（RisuAI 前缀）三种容器内 URI，映射到 zip 内路径；
  `emotion/expression` 类型 → 精灵目录（覆盖同名）、`background` →
  用户图片目录、`storageCategory misc` → misc 目录（L360-395）。
  `icon`/`user_icon` 类型条目不落盘（无对应 UI 消费）。
- **ST 导出从不生成 `data.assets`**；spec 定义的 PNG 资产 tEXt 扩展
  （`chara-ext-asset_:{path}` chunk，SPEC_V3.md L30）**ST 未实现**
  （全库 rg 无 `chara-ext-asset` 匹配）。

---

## 13. Containers: JSON / PNG / Latest Archive

| 容器 | 规范 | ST 导入 | ST 导出 | 说明 |
| --- | --- | --- | --- | --- |
| `.json` | 信封 = CharacterCardV3 对象 | ✔ | ✔ | 见 §15 导出细节 |
| `.png` / APNG | `tEXt` chunk：`chara`（V2 兼容）与 `ccv3` | ✔ | ✔（双写） | 见下 |
| `.charx` | **规范正式名称 CHARX，扩展名 `.charx`**（SPEC_V3.md L36-38；`concepts.md` 的 "XCHAR" 为过时称呼） | ✔ | ✘ | ZIP：根 `card.json` + `assets/{type}/{images|audio|video|l2d|3d|ai|fonts|code|other}/`；SFX 自解压头容忍（charx.js `findZipStart` PK\x03\x04） |
| `.yaml/.yml` | 非规范 | ✔（字段大量丢失） | ✘ | 仅 name/context→description/greeting→first_mes（characters.js L731-760） |
| `.byaf` | 非规范（Backyard AI 第三方） | ✔ | ✘ | `src/byaf.js`：manifest + character + scenarios + images + chatBackgrounds |

**PNG chunk 细节**（任务重点关注，`src/character-card-parser.js` 全文核实）：

- 写（`write()` L15-46）：删除全部旧 `chara`/`ccv3` tEXt chunk →
  在 IEND 前写入 `chara`（**内部 JSON 原样**，UTF-8 → base64）→
  再尝试写入 `ccv3`（**解析副本，强制 `spec='chara_card_v3'`、
  `spec_version='3.0'`**，即使内部卡还是 v2）。
- 读（`read()` L54-78）：**`ccv3` 优先**（findIndex 'ccv3'），无则回落
  `chara`；keyword 大小写不敏感；base64 解码为 UTF-8 JSON。
- 因此**导出的每张 ST PNG 都同时是 V2/V1 兼容卡和 V3 卡**；`ccv3` chunk
  里 `spec_version` 恒为 3.0，**不代表 data 内容真的是 V3 语义**。
- 该文件顶部的 JSDoc 注释（"Writes only 'chara'..."，L8-10）与实现相悖，
  属于 ST 自身文档滞后，已列入 §Divergences。
- legacy `chara` 对 importer 的意义：读旧卡（V1/V2）时从 `chara` 取数据；
  ST 自己写的 `chara` 永远与其 `ccv3` 同时存在且仅信封不同。

---

## 14. SillyTavern Import Pipeline

入口：`POST /api/characters/import`（characters.js L1558），`formatImportFunctions`
分发（L1565-1572）：`yaml/yml → importFromYaml`、`json → importFromJson`、
`png → importFromPng`、`charx → importFromCharX`、`byaf → importFromByaf`。

统一管线（以 PNG/JSON 为例，L968-995 / L883-989）：

```
file → multer 落盘
  → readCharacterData()            (PNG: read() chunk 提取; JSON: 读文本)
  → JSON.parse
  → name sanitize + getPngName()   (同名覆盖已存在的卡文件)
  → [spec !== undefined 分支]
      importRisuSprites()          (RisuAI 精灵数据落盘)
      unsetPrivateFields()         (fav=false, 去 chat)
      readFromV2()                 (data.* 提升为 V1 顶层镜像, 建 chat 名)
      create_date = now ISO
  → writeCharacterData()           (Jimp 重编码图片 + 双 chunk 写入)
  → 前端 importCharactersTags()    (tags 进 ST 标签系统)
  → 弹窗 importEmbeddedWorldInfo() (character_book → 外部 WI 文件)
```

- `writeCharacterData`（L220-265）**总是经 Jimp 重新编码**图片
  （`parseImageBuffer`/`tryReadImage` → `cover` → PNG buffer）；常规头像
  尺寸 512×768（`AVATAR_WIDTH/HEIGHT`，constants.js L358-359）仅编辑器
  crop 时应用，导入默认保持原尺寸但**字节不保真**。APNG 等无法解析的图
  回落为原始字节或默认头像（L325-331）。
- 保留文件名：`preserved_name` body 字段（`getPreservedName` L1552-1556，
  取 `path.parse(name).name`）——导入对话/卡时维持外部文件名。
- CHARX 导入：`importFromCharX`（L765-802）→ `ByafParser` 同款的
  `CharXParser`（charx.js）：定位 ZIP → `card.json` → 规范化 → 资产落盘
  （§12）→ `writeCharacterData`（用卡内图片或默认头像）。
- **未知字段行为**：整卡 JSON 原样存入 PNG chunk（V1 镜像之外的一切
  data 字段、未知 extensions 原样保留），即 **preserved, not discarded**。
  唯一主动修改：Risu 精灵提取（不删源数据）、`unsetPrivateFields`、
  `create_date` 覆写。
- **同名冲突即覆盖**（`getPngName`/`writeCharacterData` 直接写
  `{characters}/{name}.png`），旧卡文件被替换。

Import 支持表：

| Container | ST imports | V3 metadata | Avatar handling | Extra assets | Notes |
| --- | --- | --- | --- | --- | --- |
| JSON | ✔ | 完整信封 | 无图 → 默认头像 | Risu 精灵提取 | spec 字段路由 |
| PNG/APNG | ✔（ccv3 优先） | 完整 | Jimp 重编码，字节不保真 | Risu 精灵提取 | 双 chunk |
| CHARX | ✔ | card.json | `icon` 类型资产图（`pickCharXIconAsset`，charx.js L81-105、L203）→ Jimp 重编码；无 icon 资产则默认头像 | emotion/background/misc 落盘 | SFX 容忍 |
| YAML | ✔ | 仅 3 字段 | 无 | ✘ | 大量丢失 |
| BYAF | ✔ | 转换卡 | 卡内图片 | 背景落盘 | Backyard AI 私有 |

---

## 15. SillyTavern Export Pipeline

入口：`POST /api/characters/export`（L1644-1685），UI 仅 PNG/JSON 两项
（index.html L6406-6409；script.js L11970-12000）。

- **PNG 导出**：`read(rawBuffer)` 取内部 JSON →
  `mutateJsonString(rawData, unsetPrivateFields)`（JSON parse →
  `fav=false`、`data.extensions.fav=false`、删 `chat` → re-stringify，
  util.js L1331-1340）→ `write(rawBuffer, mutatedData)` 重写双 chunk
  → 原图字节作为卡图发送。**注意：PNG 导出保留 V1 顶层镜像与
  `create_date` 等私有字段**（只删 fav/chat）。
- **JSON 导出**：`readCharacterData` → `getCharaCardV2()`（spec 存在时
  `readFromV2` 补全 V1 镜像）→ `unsetPrivateFields` → 4 空格缩进 JSON。
  **产物 = CCv3/V2 信封 + V1 顶层镜像并存**（`name/description/...`
  在顶层与 `data.*` 双写）。这不是纯 CCv3 envelope，而是 V2 时代延续的
  兼容惯例（malfoyslastname spec_v2 允许的 legacy mirror）。
- **导出信封的 spec 取决于存储状态**：`/export` 不改写 spec——
  导入后**从未经 UI 编辑**的 V3 卡导出仍是 `chara_card_v3`（readFromV2
  保留 spec）；但 `/edit` 保存（`charaFormatData`，L596-597）与 `/create`
  **强制降写为 `chara_card_v2`/`2.0`**（同时经 `json_data` tryParse 保留
  全部未知字段，L565-567）。因此生态里绝大多数"经 ST 之手"的 JSON 卡
  是 v2 信封；Kevera 导入须 v2/v3 双态兼容，不能只认 v3。
- **无 CHARX 导出、无 assets 导出、无 decorator 产出。**
- `modification_date`（spec）不写；`create_date`（ISO 私有格式）随卡保留。

---

## Observed Spec / Implementation Divergences

| # | Spec says | SillyTavern code does | Docs say | Recommended interop behavior |
| --- | --- | --- | --- | --- |
| 1 | `group_only_greetings` MUST exist，用于群聊问候 | core 零实现，仅作未知字段保存/透传 | 未提及 | 读取时 tolerate missing；保存时原样保留；不实现运行时 |
| 2 | `nickname` 应替换 `{{char}}/<char>/<bot>` | `{{char}}` 恒用 `name` | 未提及 | 不依赖 nickname；原样保留字段 |
| 3 | `creation_date/modification_date` unix 秒 | 用私有 `create_date` ISO 字符串（导入时覆写为 now） | 未提及 | 导入读两者（秒→ms 转换），导出尊重 spec 写 unix 秒 + 保留原值 |
| 4 | `assets` SHOULD 支持（含 `ccdefault:`、PNG tEXt 资产） | 仅 CHARX 导入消费 `embeded://`；`ccdefault:` 与 `chara-ext-asset_` 未实现；导出无 assets | 未提及 | Kevera PNG 导入忽略 assets 数据面，CHARX 导入时再处理 |
| 5 | data 字段 MUST | validator 仅查信封；缺失字段全部容忍 | UI 描述字段"可留空" | Kevera 校验应比 ST 严，但**不得拒绝**（spec 明令） |
| 6 | Lorebook `use_regex` required | 导出恒 `true`（ST keys 恒 regex）；导入按 V2 默认 false 处理 | 未提及 | 按 ST 行为：导入缺省当 false，导出写实际值 |
| 7 | decorator（@@ 系列，共 20 个） | 仅实现 `@@activate`/`@@dont_activate`（world-info.js L100, L4540-4570），其余 18 个不解析 | 未提及 | Kevera 读取时保留 content 原文（含 decorator 行），不实现 decorator 解释 |
| 8 | `{{hidden_key}}` CBS | 未实现（无引用） | 未提及 | 不支持；保留原文 |
| 9 | （spec 无此概念） | PNG 顶层 V1 镜像 + `create_date/avatar/chat` 私有字段 | 兼容惯例 | Kevera 导入忽略镜像（以 `data.*` 为准），导出可选择性双写 |
| 10 | CHARX 命名 | 实现 `.charx`；`concepts.md` 的 "XCHAR" 过时 | — | 正式名称 **CHARX**，扩展名 `.charx` |
| 11 | `spec_version` 非精确匹配仍应导入 | validator 要求 `3.0<=v<4.0`（仅 merge 路径调用） | — | Kevera 接受任意 `spec_version`，>= 4 提示用户 |

另：`src/character-card-parser.js` 顶部 JSDoc（"Writes only 'chara'"）与
实现（双写 chara+ccv3）不符——引用该文件时以代码为准。

---

## 16. Round-Trip Behavior

以"完整 CCv3 卡 → ST 导入 → ST 导出"分类：

- **Lossless（原样保留）**：`data.*` 全部已知字段 + 全部未知字段 +
  未知 extensions（整卡 JSON 原样存 PNG chunk）；`character_book`
  原始数据保留在 `convertCharacterBook` 的 `originalData`（导入后主存
  外部 WI 文件，卡内字段清空——导出时从外部文件重新转回）。
- **Normalized**：V1 顶层镜像重建（`readFromV2`）；`fav/chat` 重置；
  `create_date` 覆写为导入时间；PNG 载体图片重编码（视觉内容近似，
  字节不同）；CHARX 资产散落为文件。
- **Potentially lost**：
  - PNG 内 `chara` 与 `ccv3` 并存但内容不一致的历史卡（读 ccv3，
    chara 版内容丢失）；
  - CHARX 导入的 `data.assets` 声明（文件落盘但 assets 数组不回写，
    再导出 PNG 时资产引用丢失）；
  - spec 的 `creation_date`（ST 不读不写，被 ST `create_date` 替代表达）。
- **Extension-dependent**：regex 脚本、TavernHelper 键等第三方数据
  ——core 原样保存，但只有对应扩展装回时才有行为。
- **Not implemented**：`group_only_greetings`/`nickname` 语义、18/20 个
  decorator（仅 `@@activate`/`@@dont_activate` 已实现）、
  `{{hidden_key}}`、CHARX 导出（format 级丢失）、YAML 导入的字段。

**对 Kevera 的含义**：ST 的"整卡 JSON 原样保存"是它 round-trip 近乎
无损的唯一原因。Kevera 若只存解析后的 domain 字段，round-trip 必然
丢未知字段——这正是 §21 Strategy B 的动机。

### 16.1 Kevera Phase 14 实测差异（2026-09-03 实现验证）

Phase 14 落地后与 ST 行为的实测差异（测试证据：
`rust/src/card/` 全套 + `test/character_card_interop_ui_test.dart`）：

| # | 行为 | ST | Kevera | 动机 |
| --- | --- | --- | --- | --- |
| 1 | 同名导入 | **覆盖**旧卡文件 | **拷贝**（`_2`/`_3` 后缀递增） | 私有库静默覆盖用户数据风险大（计划风险表） |
| 2 | PNG 图片 | Jimp 必然重编码（字节不保真，外来 tEXt 丢失） | **原字节存储**（AssetStore），导出双 chunk 基于原图 | round-trip 优于 ST（§14 差异化） |
| 3 | `chara`/`ccv3` 双 chunk | 写入（`chara`=内部原样含 V1 镜像；`ccv3`=改 spec 头） | 写入（`chara`=merge 结果降级 v2 信封；`ccv3`=同 merge 结果 v3 信封） | 对齐 ST 的互操作惯例；merge 语义按 §21 B |
| 4 | raw 保存形态 | JSON 字符串原样 | `serde_json::Value` 再序列化（**key 排序规整化**、数字格式规范化，语义等价字节不同） | 存储层统一；深度逐字节保真不在范围 |
| 5 | definition 编辑导出 | description/personality/scenario 各自独立编辑 | 段感知合并：未编辑原样保留 / 段数匹配逐段回写 / 结构重构整块进 description | 域模型是单 definition（§19），禁止歧义反向拆分 |
| 6 | `creation_date`（unix 秒） | 不读不写（私有 `create_date` ISO） | **不换算**：domain `created_at` = 导入时刻，raw 原值随卡 round-trip | 导入时刻即 Kevera 实体创建语义 |
| 7 | `example_blocks` | 解析并消费（few-shot） | 解析但**暂无消费方**（Phase 15 marker 系统接入） | 计划 Should 项，解析器先行 |
| 8 | 导入图片不可用 | （Jimp 失败则整卡导入失败） | **容忍**：卡导入成功、无卡图、UI 提示；仅存储/系统错误才失败 | 卡数据与卡图解耦 |

---

## 17. Security Considerations

> **Imported Character Cards must be treated as untrusted data.**（任务
> 原则，ST 源码同样支持该立场：卡内 extensions 只是数据，从不作为代码执行。）

面向未来 Kevera importer 的风险清单（结合 ST 实现证据）：

| 风险 | ST 现状 / 证据 | Kevera 建议 |
| --- | --- | --- |
| 巨大 JSON / 超大 base64 PNG 元数据 | readCharacterData 无显式大小上限（有磁盘缓存） | 导入前限制文件与 chunk 大小（如 ≤ 20MB），超限拒绝 |
| 解压炸弹 / ZIP 炸弹（charx/byaf） | `findZipStart` + 直接解压，无解压配额 | 限制条目数（如 ≤200）、单文件与总解压上限（如 ≤50MiB）与压缩比阈值 |
| Path traversal（zip 条目名） | `normalizeZipEntryPath` + `sanitize-filename`（charx.js/sprites.js） | 同样强制规范化 + 拒绝 `..`/绝对路径 |
| 远程 asset URL（http/https） | spec 允许；ST CHARX 导入只处理容器内 URI，不主动拉取远程 | 不自动下载；展示前经用户确认；默认仅 https |
| `data:` URI 资产 | spec 允许；ST core 不消费 | 限制长度与 mime；不当 vision 输入 |
| 畸形 PNG chunk / 重复 chunk | `read()` 取第一个 `ccv3`（findIndex），`write()` 先删后写 | 解析器严格校验 CRC 与 chunk 顺序；取首个有效 chunk |
| 重复 archive 路径 | zip 解析依赖条目顺序 | 拒绝重复路径或取首个并告警 |
| regex 内容（WI keys、regex 扩展） | ST WI keys 恒为 regex（`use_regex: true`）——ReDoS 面 | 未来实现 WB 时：限制正则复杂度/超时，或先按字面量匹配 |
| HTML/Markdown creator notes | ST 编辑面板渲染文本 | Flutter 侧纯文本/安全 markdown，禁 raw HTML |
| extension script-like payload | ST 卡内 extension 是**数据**，扩展代码来自独立安装的扩展 repo，不从卡执行 | Kevera 原则：**preserve inert，永不自动执行** |

**Extensions ≠ 插件代码**：卡内的 `data.extensions.*` 全部只是 JSON 数据；
ST 真正的扩展逻辑（JS）从 extensions 目录安装，与卡文件无关。这是
"preserve inert" 策略安全的根本依据。

---

## 18. Kevera Current Domain

基于 KeveraNext@8a67eb2 `rust/src/prompt.rs`、`rust/src/domain.rs`、
`rust/src/storage/schema.rs`、`rust/src/api/core.rs`：

| Domain 对象 | 当前字段 | 备注 |
| --- | --- | --- |
| `Character` | `id, name, definition, created_at_ms, updated_at_ms`（prompt.rs L45-52；表 `characters` schema.rs L99-105） | 单一定义字段；无头像绑定 |
| `Persona` | `id, name, content, ...` | |
| `PromptPreset` | `id, name, system_prompt, scenario, example_dialogue: Vec<Turn>, custom_modules, is_default, ...`（表含 `prompt_preset_modules(id,preset_id,name,content,enabled,position)`） | 预设可复用于任意角色 |
| `ExampleDialogueTurn` | `role: User|Assistant, content: String` | 结构化 turns，非文本块 |
| `CustomPromptModule` | `id, name, content, enabled, order/position` | 无 depth/role |
| `PromptConfiguration`（运行时快照） | `system_prompt, character?, persona?, scenario, example_dialogue, custom_modules`（prompt.rs L84-103） | 装配序：System → Character → Persona → Scenario → Custom → ExampleDialogue → history（`PromptSource` 枚举 L107-116，装配实现 L145-216） |
| `Asset`（asset domain） | `id, mime_type, byte_size, width, height, sha256, relative_path, original_file_name`（schema.rs L13-23） | 通用附件域；**无角色/卡绑定，无 sprite/background 语义** |
| Conversation 绑定 | `conversations.character_id/persona_id/prompt_preset_id`（domain.rs L7-16） | 角色↔会话单向引用 |

Kevera 目前**没有**：greetings（首消息/替代/群聊）、World Book/Lorebook、
depth 注入、宏引擎（`{{char}}/{{user}}`）、tags、creator 元数据、卡图/
头像、talkativeness、group chat。

（注：Kevera 工作树在本次研究前已有两处未提交改动
`lib/conversations/backup_restore_dialogs.dart`、
`test/conversation_backup_restore_ui_test.dart`，属既有工作，本报告未触碰。）

---

## 19. CCv3 → Kevera Mapping Matrix

质量分级：Exact / Reasonable / Lossy / No current representation /
Must not auto-map。

| CCv3 字段 | Kevera 候选 | 质量 | 说明 |
| --- | --- | --- | --- |
| `data.name` | `characters.name` | **Exact** | 直接映射；导入时 sanitize |
| `data.description` | `characters.definition` | **Reasonable** | 见 §20-A 权衡 |
| `data.personality` | `characters.definition`（拼接）或新字段 | **Lossy**（若拼接） | §20-A |
| `data.scenario` | ✘ 不进 `PromptPreset.scenario` | **Must not auto-map** | 卡的 scenario 属角色；预设 scenario 跨角色复用。塞预设会污染共享预设 |
| `data.first_mes` | ✘ | **No current representation** | Phase 14 候选新字段；禁止偷放 example_dialogue |
| `data.alternate_greetings` | ✘ | **No current representation** | 同上（伴随 first_mes） |
| `data.group_only_greetings` | ✘ | **No current representation** | ST core 也不消费；仅原样保留 |
| `data.mes_example` | 需解析器（`<START>` 块 → turns） | **Lossy / Reasonable** | 解析成功则 Reasonable；raw 塞入则破坏 Kevera 语义 |
| `data.system_prompt` | ✘ | **Must not auto-map** | override + `{{original}}` 语义与 `PromptPreset.system_prompt`（全局字段）不同构 |
| `data.post_history_instructions` | ✘ | **No current representation** | 将来 injection 位设计 |
| `data.creator_notes(_multilingual)` | ✘ | **No current representation** | 元数据，可选只读展示 |
| `data.tags` | ✘ | **No current representation** | |
| `data.creator` / `data.character_version` | ✘ | **No current representation** | |
| `data.source` | ✘（opaque 保存） | **No current representation** | 规范禁止编辑；round-trip 保留 |
| `creation_date/modification_date` | `created_at_ms/updated_at_ms` | **Reasonable** | 秒→ms 换算；语义近似 |
| `data.extensions` | ✘（opaque 保存） | **No current representation** | depth_prompt 等 known 键将来 typed adapter |
| `data.character_book` | ✘ | **No current representation** | **Deferred / unassigned**，禁止塞 Custom Module |
| `data.assets` | Asset domain（无绑定语义） | **Partial** | 仅头像类可复用 AssetStore；精灵/背景/UI 图标缺消费端（§20-C） |
| `data.nickname` | ✘ | **No current representation** | 不映射；保留 |

---

## 20. Domain Gaps

### A. Character definition 问题

Kevera `Character{name, definition}` vs ST `{description, personality, scenario}`：

| 方案 | 优点 | 缺点 |
| --- | --- | --- |
| 拼接进 `definition`（description + personality 段落拼接） | 零 schema 改动 | **Lossy 且不可逆**：无法区分段落边界、无法分别编辑、导出无法还原 |
| 扩展 Character domain（新增 `description/personality` 或 `profile` 结构） | 语义保真、可编辑、可导出 | schema 迁移、UI 改动 |
| 映射到不同 Prompt blocks（description→Character 块、personality→新块） | 贴近 ST prompt 行为 | 与 1:1 域对象正交，仍需存储 |
| raw preservation（definition 存原文，结构另存） | 与 Strategy B 一致 | 双状态 |

**建议**：Phase 14 若做卡导入，优先"raw 保留 + presentation 层拼接"；
若决定扩展 domain，最小集 = `description + personality`（scenario 归
会话/预设域讨论）。不建议为对齐 ST 而一步加满字段。

### B. Greetings

`first_mes/alternate_greetings/group_only_greetings` 在 Kevera 均为
**No current representation**。推荐 Phase 14 候选：`first_message` +
`alternate_greetings`（新聊天种子），`group_only_greetings` 不实现
（ST core 也不支持，风险白做）。禁止导入时把问候塞进 example_dialogue
——那会把它变成 few-shot 指令，破坏语义与位置。

### C. Assets 与 AssetStore 复用

Kevera `Asset` 域是**消息附件域**（mime/尺寸/sha/path），无角色绑定、
无 sprite/background 分类、无 UI 消费端。CCv3 assets 里：

- 主卡图（头像）：**可以**复用 AssetStore 存文件，但需要新增
  Character↔Asset 关联（当前不存在）；
- background/emotion/user_icon：**没有消费端**（无 VN 模式、无精灵渲染），
  落盘只是死数据；
- **这些 asset 永远不能自动变成 Vision Message**：它们是 UI 装饰资源，
  不是对话内容；vision 输入只应来自用户显式附件。导出时应原样回写。

### D. system_prompt / PHI / scenario / mes_example 与 PromptPreset

四者都有"看起来能塞 PromptPreset"的假象，但：预设是**跨角色复用**的
用户资产，卡字段是**随角色携带**的数据。塞入即污染（用户换角色后预设
仍带着旧角色的 scenario）。正确方向是卡侧存储 + 会话装配时按 ST 语义
（override / 注入）参与，而非预设字段复用。

---

## 21. Round-Trip Preservation Options

用户场景：Import full ST card → edit name → Export。

| | Strategy A：只导出 Kevera 理解的字段 | Strategy B：保存 raw payload，编辑后 merge back |
| --- | --- | --- |
| 数据丢失 | 未知字段全部丢失（extensions、character_book、assets、source…） | 近无损（ST 同款模型） |
| 复杂度 | 低（单状态） | 双状态：domain 字段 + raw JSON；需要"编辑已知字段→写回 raw"的 merge 与冲突策略（用户在 Kevera 内改了 personality、raw 里还有旧值的同步问题） |
| 契合 Kevera 原则 | minimum sufficient | 略重，但 round-trip 是明确需求 |

**建议：Strategy B 的受限版**——raw payload 以 opaque blob（TEXT 列或
文件）随 Character 保存；Kevera 编辑器只改它理解的字段并在导出时
merge（known-field override）；raw 与 domain 冲突时以 domain 为准并提示。
理由：任务场景明确要求 import→edit→export 不丢数据，而 ST 生态卡
普遍携带大量第三方 extensions；A 的数据丢失在用户视角是静默 bug。
B 的双状态复杂度可接受，因为 Phase 14 可编辑面极小（name 等），
冲突面也小。

**两份审计的分歧（显式记录，供 Phase 14 kickoff 裁决）**：交叉审阅的
第二份独立审计推荐 **Strategy A**，理由是 Kevera 为个人自用 app、
遵循 minimum sufficient 原则，丢弃外部扩展元数据可避免双状态同步隐患，
且功能字段（prompt/对话）不受影响。本审计维持 B 的判断依据是：
（a）任务书给定的用户故事本身就是 import→edit→export 全链路；
（b）后续 World Book 实现需要 `character_book` 在 Phase 14 导入期就保留，
否则用户届时须重新导卡；（c）ST 自身即采用 B 模型（整卡 JSON 原样
存储），merge 语义已被生态验证。**若最终选 A，必须**：导入时明确告知
用户未知字段将被丢弃、检测到 `character_book`/大体积 extensions 时
单独提示。

---

## 22. Recommended Phase 14 Scope

### 22.0 两阶段路线总览（2026-09-03 追加，已获项目所有者批准）

> 背景：KeveraNext 的架构终态包含 **marker 排序的 Prompt Manager**
>（ST 式可拖拽 prompt 组装）。当前代码已有种子——`prompt_preset_modules`
> 表的 `position` 列 + `UNIQUE(preset_id, position)`、
> `reorderCustomPromptsInPreset` FRB API、`ReorderableListView` UI
>（prompt_settings_page.dart L348-366、L506）——但 core sources
>（System/Character/Persona/Scenario/ExampleDialogue）仍是固定装配序
>（Phase 13 快照，非终态）。以此为前提，导入互操作按两阶段推进：

| 阶段 | 内容 | 角色卡字段 | 依赖 |
| --- | --- | --- | --- |
| **Phase 14：卡导入导出**（本节范围） | CCv3 JSON/PNG 双向 + raw payload + greeting 域扩展 | 基础字段全量；system_prompt/PHI/depth_prompt **仅 raw 保存** | 无（零依赖 marker 系统） |
| **Phase 15：marker 排序系统** | 域模型 marker 列表 + PromptAssembler 重写 + 预设编辑器 UI 演进；**验收 harness = ST 预设导入**（生态社区预设穷举 marker 用法） | 同阶段点亮卡高级字段（system_prompt override、PHI、depth_prompt——从 raw 提取进入运行时） | 卡先行提供需求牵引 |

**排序理由**（决策记录）：

1. **尺寸不对称**：Phase 14（两个域字段 + tEXt 解析 + raw 存储）远小于
   marker 系统（域模型 + 迁移 + 装配器重写 + UI + wire 适配器）。
2. **marker 系统的设计输入应来自卡，验收语料才是预设**：若由 ST 预设
   格式驱动设计，易被其怪癖塑形（squash、relative/absolute 双坐标系、
   in-chat depth 注入三套耦合机制），违背 "external schema is adapter
   input, not Kevera's internal domain model"。卡内 `depth_prompt`
   （prompt/depth/role 三字段，§10）与 system_prompt override +
   `{{original}}`（§9）恰好构成 Kevera 注入机制的完整需求清单。
3. **raw payload 使该顺序近零代价**：高级字段在 Phase 15 落地前原样
   保存在 raw 中，不丢失、不需补导入。
4. **卡是互操作的生态入口**：无卡则无可聊对象；预设仅调生成参数。
5. 反向风险声明：若 marker 系统已另行拍板为下一阶段，预设导入作为其
   验收 harness 先行亦成立，代价是 RP 闭环多等一个大阶段——已评估，
   维持卡先行。

World Book 在该历史路线中曾被顺延为 “Phase 16”；该编号已被实际的
Liquid Glass UI 里程碑占用。World Book 现保持未编号延期，不再自动顺延。

### 22.1 Phase 14 Must / Should / Defer

**Phase 14 Minimum Viable SillyTavern CCv3 Interop**（仅设计建议）：

- **A. Must**
  - JSON 导入（`chara_card_v2/v3` 信封，容错校验：拒绝无 `data` 的卡，
    其余缺失容忍）
  - PNG 导入（tEXt：`ccv3` 优先、`chara` 回退；base64→UTF-8 JSON）
  - JSON 导出（纯 CCv3 信封 + spec 字段；可带 V1 镜像增强兼容）
  - PNG 导出（双 chunk 写入：`chara` 原样 + `ccv3` 重信封，对齐 ST）
  - Raw payload opaque 保存（Strategy B 受限版）
  - 字段摄取：name（Exact）、description/personality（definition 或
    最小 domain 扩展）、tags/creator/creator_notes/character_version
    （元数据，只读展示可选）、creation_date（换算）
- **B. Should**
  - CHARX 导入（ZIP + card.json + 容器内资产提取，含 SFX 容忍）
  - `first_mes/alternate_greetings` domain 扩展（若 A 的 greeting
    路线被批准）
  - `mes_example` 解析器（`<START>` 块 → `ExampleDialogueTurn`）
- **C. Defer（→ World Book，未编号）**
  - `character_book` 完整支持（含 ST 双向转换语义、`use_regex`、
    position 0/1 与 extensions 溢出字段、decorator 保留）
  - lorebook_v3 独立文件
- **D. Defer（→ Phase 15 marker 系统，见 §22.0）**
  - system_prompt / PHI override 语义（依赖 marker 系统的 override
    机制 + `{{original}}` 等价物；设计输入见 §9）
  - depth_prompt 注入（依赖 marker 系统的 in-chat 深度注入；schema
    见 §10，缺省 depth=4/role=system）
  - ST 预设导入（marker 系统的验收 harness）
  - 宏引擎（`{{char}}/{{user}}` 最小集可先行）
  - BYAF、YAML 导入（非规范，价值低）
  - `assets` 的 UI 消费（无渲染端）
- **E. Never / ST-specific**
  - 自动执行任何 extension 逻辑（preserve inert）
  - `group_only_greetings` 运行时、decorator 解释、`{{hidden_key}}`
  - talkativeness / fav / 群聊语义

**Domain changes（最小建议集，若批准）**——两个候选方案（两份审计
均倾向方案二）：

- **方案一（零 schema 变更）**：greetings 只存 raw payload，运行时由
  adapter 层从 raw 提取。无迁移成本，但"对话种子"成了外部数据，
  Kevera 域模型无法原生表达 RP 起手。
- **方案二（最小扩展，推荐）**：`Character` 增加
  `first_message: Option<String>`、`alternate_greetings: Vec<String>`
  （或以 profile 子结构承载）+ raw payload 存储位。理由：RP 卡的
  first_message/alternate_greetings 是"开始对话"的必要字段（种子
  assistant 消息 + swipe 候选），缺它则导入卡开聊即断环；代价仅一次
  SQLite 迁移。

**不要**把 CCv3 domain 整体照搬进 Kevera——external schema is adapter
input, not Kevera's internal domain model。

---

## 23. Deferred World Book Scope（未编号）

后续 World Book 阶段的输入要点（本报告已备齐资料）：

- 采纳 CCv3 Lorebook schema 为 wire format；内部模型需覆盖 ST 8 种
  position + 概率/sticky/cooldown/递归/预算（ST 条目模板
  world-info.js `newWorldInfoEntryTemplate` L4047）。
- 双向兼容：ST 卡的 `extensions` 溢出字段（position 2-7 等）必须
  原样保留才能 round-trip ST；
- `use_regex` 导入缺省 false、导出按 ST 惯例 true（ST keys 恒 regex）；
- decorator 原文保留、不解释（RisuAI 生态兼容靠 raw）；
- 激活引擎（scan_depth/recursive/token_budget/keys 匹配）是独立设计题，
  不在格式审计范围内。

---

## 24. Final Recommendation

- **A. Current latest SillyTavern card standard**：CCv3
  （`spec: "chara_card_v3"` / `spec_version: "3.0"`，规范冻结于
  character-card-spec-v3@f3a86af）。
- **B. Current SillyTavern actual support**：v1.18.0 导入
  JSON/PNG/YAML/CHARX/BYAF 六格式 + 导出仅 PNG(双 chunk)/JSON(信封+V1
  镜像)，V3 校验仅信封级，`group_only_greetings/nickname/assets 导出/
  18/20 decorator` 未实现——是 CCv3 的**部分实现**。
- **C. Kevera current compatibility**：**partial**——name/时间戳可
  Exact/Reasonable 映射；definition 与三段式字段 Lossy；greetings、
  lorebook、depth 注入、override 语义、tags、creator 元数据、卡图绑定
  全部 missing。
- **D. Recommended Phase 14**：§22 的 Must 集（JSON/PNG 双向 + raw
  payload 保留 + 最小字段摄取 + 可选 greeting domain 扩展），
  CHARX 导入为 Should，其余延后。
- **D+. Historical roadmap（2026-09-03 批准，编号已于 2026-09-04 失效）**：Phase 15 = marker 排序系统
  （设计输入=卡字段需求 §9/§10，验收 harness=ST 预设导入，同阶段点亮
  卡高级字段）；World Book 现为未编号延期项（§23）。
- **E. Deferred until World Book**：`character_book`、lorebook_v3、
  WI 激活引擎、regex key 语义。
- **F. Never auto-execute**：一切 extension 数据（regex 脚本、TavernHelper
  键、Risu 脚本式 payload、远程/data URI 资产自动拉取）。

---

## Appendix A — Complete Field Table

（规范字段全集 + ST 私有字段；required 按 SPEC_V3.md，default 按 ST 源码）

| Field | Type | Required? | Default | Prompt-visible? | ST UI | Runtime semantics | Kevera candidate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `spec` | 'chara_card_v3' | MUST | — | ✘ | ✘ | 信封路由 | adapter 判定 |
| `spec_version` | '3.0' | MUST | — | ✘ | ✘ | 版本比较（float） | adapter 判定 |
| `data.name` | string | MUST | "" | ✔（作者名/宏） | ✔ | `{{char}}`、消息作者 | `characters.name` |
| `data.description` | string | MUST | "" | ✔ main 块 | ✔ | 系统区主描述 | `definition`（拼接）或扩展 |
| `data.personality` | string | MUST | "" | ✔ 独立块 | ✔ | personality_format 包裹 | 同上 |
| `data.scenario` | string | MUST | "" | ✔ 独立块 | ✔ | scenario_format 包裹 | ✘（不进 preset） |
| `data.first_mes` | string | MUST | "" | ✔（历史） | ✔ | 新聊天首条 assistant 消息 | ✘（Phase 14 候选） |
| `data.alternate_greetings` | string[] | MUST | [] | ✔（历史） | ✔ | 替换首消息 | ✘ |
| `data.group_only_greetings` | string[] | MUST | [] | ✘ | ✘ | ST core 不消费 | ✘ |
| `data.mes_example` | string | MUST | "" | ✔ few-shot | ✔ | `<START>` 分块 | 解析器→turns |
| `data.system_prompt` | string | MUST | "" | ✔（可选 override） | ✔ | 替换 main，`{{original}}` | ✘ Must not auto-map |
| `data.post_history_instructions` | string | MUST | "" | ✔（可选 override） | ✔ | 替换 PHI（历史后） | ✘ |
| `data.creator_notes` | string | MUST | "" | ✘ | ✔ | 编辑面板说明 | ✘ 展示可选 |
| `data.creator_notes_multilingual` | Record | opt | — | ✘ | ✘ | 未用 | ✘ |
| `data.tags` | string[] | MUST | [] | ✘ | ✔ | ST 标签系统 | ✘ |
| `data.creator` | string | MUST | "" | ✘ | ✔ | 元数据 | ✘ |
| `data.character_version` | string | MUST | "" | ✘ | ✔ | 元数据 | ✘ |
| `data.source` | string[] | opt | — | ✘ | ✘ | 来源追踪 | opaque 保留 |
| `data.creation_date` | number | opt | — | ✘ | ✘ | ST 不实现 | ms 换算 |
| `data.modification_date` | number | opt | — | ✘ | ✘ | ST 不实现 | opaque |
| `data.character_book` | Lorebook? | opt | — | ✔（激活后） | ✔ | WI before/after 注入 | Deferred / unassigned |
| `data.assets` | Asset[]? | opt | ccdefault icon | ✘ | ✘ | CHARX 导入落盘 | AssetStore（部分） |
| `data.nickname` | string? | opt | — | ✘（spec ✔） | ✘ | ST 不实现 | ✘ |
| `data.extensions` | Record | MUST | {} | 部分 | 部分 | depth_prompt 消费 | opaque 保留 |
| ST `talkativeness` | number | — | 0.5 | ✘ | ✔ | 群聊频率 | ✘ |
| ST `fav` | boolean | — | false | ✘ | ✔ | 收藏 | ✘ |
| ST `avatar`/`chat`/`create_date` | string | — | — | ✘ | ✘ | 内部主键/状态 | ✘（导出剥离） |

## Appendix B — Relevant SillyTavern Source Files

（全部相对 SillyTavern@8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8）

| File | 关键函数 | 职责 |
| --- | --- | --- |
| `src/character-card-parser.js` | `write()` L15, `read()` L54 | PNG tEXt 双 chunk 读写 |
| `src/charx.js` | `findZipStart` L23, `collectCharXAssets` L172, `saveCharXAssets` L355+ | CHARX 容器解析与资产落盘 |
| `src/byaf.js` | `ByafParser.parse()` L438 | BYAF 容器解析 |
| `src/endpoints/characters.js` | `/import` L1558, `/export` L1644, `importFromJson` L883, `importFromPng` L968, `importFromYaml` L731, `importFromCharX` L765, `importFromByaf` L803, `writeCharacterData` L220, `getCharaCardV2` L450, `convertToV2` L469, `readFromV2` L504, `unsetPrivateFields` L498, `charaFormatData` L565, `convertWorldInfoToCharacterBook` L663, `getPreservedName` L1552 | 导入/导出/规范化全管线 |
| `src/endpoints/sprites.js` | `importRisuSprites`, `getSpritesPath` L18 | RisuAI 精灵提取 |
| `src/validator/TavernCardValidator.js` | `validate()` L32, `#validateSpecV3` L143 | 信封级校验 |
| `public/script.js` | `importCharacter` L10470, `importCharactersTags` L10440, 导出 UI L11970-12000, `getCharacterCardFieldsLazy` L3343, examples 解析 L3443, depth_prompt L4420, text-completion sysprompt L4628 | 前端导入导出与字段提取 |
| `public/scripts/openai.js` | `preparePromptsForChatCompletion` L1358, main/PHI override L1486-1497, `personality_format` L112/L429, `parseExampleIntoIndividual` L720 | Chat Completion 装配与示例对话解析 |
| `public/scripts/group-chats.js` | `getFirstCharacterMessage` L577-596 | 群聊首消息随机选取 + `CHARACTER_FIRST_MESSAGE_SELECTED` 事件 |
| `public/scripts/world-info.js` | `getWorldInfoPrompt` L892, `world_info_position` L855, `convertCharacterBook` L5498, `importEmbeddedWorldInfo` L5612, `checkEmbeddedWorld` L5579, L5994, `KNOWN_DECORATORS` L100, `parseDecorators` L4540 | WI/角色书双向转换、decorator 剥离与运行时 |
| `public/scripts/macros/definitions/env-macros.js` | `{{user}}` L16, `{{char}}` L23, `{{greeting}}` L138, `{{original}}` L187 | 卡相关宏 |
| `public/scripts/macros/definitions/core-macros.js` | `reverse` L266, `//`+`comment` L282, `roll` L303, `random` L340, `pick` L363 | CCv3 CBS 宏 |
| `public/scripts/macros/engine/MacroEnvBuilder.js` | `ctx.original` one-shot L143-150 | `{{original}}` 语义 |
| `public/scripts/char-data.js` | typedefs | V2 卡 + ST 私有字段类型说明 |
| `public/index.html` | L6406-6409 | 导出格式 UI（仅 png/json） |

Extension-GroupGreetings（@52e74dd35dd6f1cfe7dbd9ce3b8b6c4a2ac1fba1）：

| File | 关键函数 | 职责 |
| --- | --- | --- |
| `src/index.js` | `CHARACTER_FIRST_MESSAGE_SELECTED` 监听 L11 | 扩展入口 |
| `src/utils/ContextUtil.js` | `getListFromCharacterData` / `getModeFromCharacterData` / `saveActivationMode` | V3 字段优先→legacy 回落、双写、mode 存储 |
| `src/handlers/greetingHandler.js` | `handleFirstMessageSelected` L13 | 随机/弹窗挑选、`_.sample` 兜底 |

## Appendix C — References

- SillyTavern: https://github.com/SillyTavern/SillyTavern — release@8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8 (v1.18.0)
- CCv3 spec: https://github.com/kwaroran/character-card-spec-v3 — main@f3a86af019fbd99f788f7a1155f399655b34ab35, SPEC_V3.md（concepts.md 声明过时）
- SillyTavern Docs: https://github.com/SillyTavern/SillyTavern-Docs — main@70e5e4d3c239253fca4692fe82e3936cb9c4b1b1（`Usage/Characters/index.md`、`Installation/index.md` 分支说明）
- Extension-GroupGreetings（官方扩展，Priority 4）: https://github.com/SillyTavern/Extension-GroupGreetings — main@52e74dd35dd6f1cfe7dbd9ce3b8b6c4a2ac1fba1（2026-04-06）
- CCv2（背景）: https://github.com/malfoyslastname/character-card-spec-v2
- KeveraNext: https://github.com/fffllight/KeveraNext — main@8a67eb2f48d551da99468b801572176378ec483e
- 本报告未引用任何 Reddit / 博客 / Gist / 第三方 parser 资料；所有结论
  均直接来自上述仓库源码与规范文本。
