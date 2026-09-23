# SillyTavern 互操作（当前实现）

本功能将 SillyTavern 角色卡和 Chat Completion 预设作为外部数据格式接入
KeveraNext。Rust Core 负责解析、校验、兼容映射、事务、持久化和最终提示词；
Flutter 只提供导入预览、编辑与导出入口。它不复制 PromptAssembler，也不建立
第二套角色、预设或聊天事实源。

Rust 侧实现最初来自历史提交 `1bec136`，随后已被当前 Tavern Helper 工作在
`c84e00a` 中直接复用并继续演进。本次只把仍缺少的用户入口适配到当前 Ke UI，
没有把历史分支整体 cherry-pick 回来，也没有覆盖当前 Helper 的脚本、正则、
世界书和宏运行时。

## 用户入口与数据边界

- 角色库支持 CCv3/CCv2 JSON 和 PNG 角色卡导入。导入前显示名称、内容数量和
  兼容性说明，确认后创建副本；不会覆盖同名角色。
- 角色编辑器可分别编辑名称、描述、性格、场景、示例对话、system prompt、
  历史后指令、首条消息和备用开场白。保存由 Rust 在同一领域事务中完成。
- 角色有多个开场白时，新建聊天前可以选择具体一条；取消选择不会创建会话。
- 预设库支持 SillyTavern Chat Completion JSON 的导入与导出。导入预览显示
  定义数、编排数、启用数、可应用的采样参数及兼容性说明。
- 预设编辑器可查看未加入活动编排的定义、把定义加入编排、编辑互操作顺序、
  generation types 与 `forbid_overrides`，并开关导入的采样参数。
- 文件选择仍通过 Android SAF。缓存副本保留原始显示文件名供 Rust 判断格式，
  使用结束后由 Flutter 做边界受限的尽力清理。

导入只新增本地实体，不改变已有会话绑定、默认预设、模型、Provider、API 地址
或凭据。导出从保留的原始 JSON 合并当前可编辑字段，并剥离明确的连接凭据字段；
它不是面向任意第三方 JSON 的通用脱敏器。

## 预设语义

| 数据 | 当前行为 |
| --- | --- |
| `prompts` | 保留 identifier、名称、正文、role、marker、扩展元数据及未知字段，包括禁用和未编排定义；名称不会混入模型正文 |
| `prompt_order` | 使用唯一的全局编排；缺失定义、重复引用或无法唯一解析时阻止确认，不按 `prompts` 数组位置猜测 |
| 启停 | 编排启停与定义分开保存；未编排定义可在编辑器中加入，加入时默认禁用 |
| Relative / In-chat | Relative 遵循活动编排；In-chat 使用保留聊天窗口计算 depth，超深度夹到窗口开头 |
| 同深度排序 | 使用原始 `injection_order`，支持有符号 64 位值；不会用 UI 列表位置替代 |
| `injection_trigger` | 保存并匹配 normal、continue、swipe、impersonate；完整回复的 Kevera regenerate 按 swipe 匹配，失败回复的重试按 normal 匹配；ST 原生 regenerate 触发器保留但当前不会触发 |
| runtime slots | 角色描述、性格、场景、Persona 和历史从当前绑定数据读取，避免重复注入定义正文 |
| `forbid_overrides` | 持久化、可编辑、导出，并约束角色卡覆盖 |
| 未知字段 | 原样保留；导出只合并当前已知字段，删除定义时同步删除其编排引用 |

显式空编排保持为空，不偷偷补入默认模块。Kevera 不会隐式创建未加入编排的
来源槽；预览会提示它与 SillyTavern 的差异。继续生成仍遵循 Kevera 的追加
生命周期，不模拟 SillyTavern 的 assistant prefill。

## 角色卡、Helper 与扩展

角色卡未知字段和嵌入元数据会保留。卡片内嵌 `character_book` 不会仅因导入
角色就自动成为已绑定的活动世界书，因此预览会明确提示；当前世界书绑定与扫描
仍由 Rust Core 的 Tavern 世界书路径负责。

导入数据中的 Tavern Helper scripts 与 regex rules 可由当前内置 Helper 的
对应 character/preset scope 读取，并在该 scope 启用且规则受支持时执行。其他
未知扩展保持不透明和停用，不会因为“已保留”就宣称兼容。世界书条目、脚本、
正则和宏遇到当前不支持的行为时应显式失败或产生兼容说明，而不是假 DOM、空实现
或静默降级。

## 采样与安全边界

可选择应用 temperature、top_p、frequency_penalty、presence_penalty 和
openai_max_tokens。默认只导入提示词，不应用采样；启用后仅覆盖绑定该预设的
OpenAI Chat Completions 请求。其他协议会返回本地化错误，不静默忽略。

JSON/PNG 输入上限为 10 MiB；预设最多 4096 个定义，depth 为 0–9999，order
使用有符号 64 位整数。损坏数据、重复 identifier/编排引用、非法 role/depth
或非法 generation trigger 格式会被拒绝。宏展开有 10 MiB 单次及累计额度，
兼容性说明数量也有上限。

静态分析、单元测试和 widget 测试只能证明本地映射与 UI 契约，不能替代真实
SillyTavern 浏览器端、远程模型或 HyperOS 真机验收。

## 2026-09-14 入口恢复验证

- `flutter analyze --no-pub lib test`：通过，无问题。
- 互操作、角色主页、预设编辑、RP 导航、文件桥接、国际化及既有审计回归的
  8 个定向测试文件：46 passed；随后全量 `flutter test --no-pub`：291 passed。
- `cargo test -q interop_`：11 passed、2 ignored；ignored 的真实外部样本用例
  本轮未伪装为通过。
- `cargo test -q prompt::`：33 passed；`cargo fmt --all -- --check` 通过。
- `DocumentPlatformChannelTest`：Gradle `BUILD SUCCESSFUL`，包含 SAF 缓存文件名
  保留与清洗回归；工具链仍报告仓库既有的 AGP/SDK 37 和 NDK API 上限提示。
- `git diff --check`：通过。

本轮未运行真实远程模型、SillyTavern 浏览器端或 HyperOS 真机验收。
