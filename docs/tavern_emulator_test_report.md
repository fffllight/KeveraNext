# 酒馆助手支线：模拟器验收报告（续跑）

> 本轮从上一轮的结论接续。只记录**设备上实际执行**的内容；宿主单测不计入模拟器通过数。
> 未执行、未取证的用例保持 `NOT_RUN`。
>
> 执行日期：2026-09-12（续跑）
> 分支：`codex/builtin-tavern-helper`
> 设备：`emulator-5556` / AVD `codex_tavern_api37_fulltest` / API 37 / x86_64 / 1080×2400 @420dpi
> 上一轮报告保留在 `final-report-round1.md`。

## 0. 两个候选，结果分开记录

| | 源码 SHA | APK SHA-256 |
|---|---|---|
| 修复前（pre） | `283e36d919fec451047b1bfe66af7b30f63e11ee` | `be93a554f79ac7ec5afaa74c527dfa861a0ee9432a57d48e14e5eca1bf79cdc7` |
| 修复后（post） | `37afe558d08338aa9a4adea2ee4a3d5792615868` | `9555f64864071efa727c7c947e545a5d8f43de460b3838f634c237900bdbe271` |

`283e36d` 与计划参考提交 `60fe813` 的差别只有一条 `docs/tavern_helper.md` 记录（代码相同）。
`37afe55` 在其之上修复 DEF-01，位于 worktree 的分支 `codex/def01-fgs-start-contract`；
**未改动原工作树**（原树里对 `lodash-omitdeep.LICENSE` 的既有改动仍未被触碰），也未推送远端。

`results.jsonl` 每一行都带 `candidate` 字段，任何 PASS 都不会跨候选混用。

## 1. DEF-01：复现、根因、修复、复测

### 1.1 缺陷

`GenerationForegroundService` 通过 `startForegroundService()` 启动，但在若干“无事可做”的路径上
直接 `stopSelf()`，从未调用 `startForeground()`。Android 要求即使立即停止也必须完成提升，
于是系统抛 `ForegroundServiceDidNotStartInTimeException` 并**杀死进程**。
`Caused by` 链两次都指向 `GenerationPlatformChannel.kt:42`（`updatePresentation`）。

### 1.2 触发条件（联合检查 presentation 发送、前台服务启停、过期事件顺序后确定）

不是任意失败都会崩，需要**同一个新服务实例收到它不接受的载荷**：

1. **presentation 发送**：`chat_generation_monitor._present` 对每个事件都调用
   `updatePresentation`，终态也发；快照分支还会在生成已结束但仍是
   `_presentation.generationId` 时**重复下发同一个终态**，且 `_presentation` 从不因终态清空。
2. **前台服务启动/停止**：`shouldAcceptPayload` 对 `activeGenerationId == null` 的终态返回 false，
   于是新实例走到 `stopSelf()` 分支。
3. **过期事件顺序**：连续两次失败会让“已结束代”的终态再次被下发，正好命中上面的组合。

### 1.3 修复

- **Kotlin（主修复，平台契约）**：新增 `stopWithoutForeground()` / `satisfyStartContract()`：
  先用占位通知满足启动契约，再移除并停止。`ACTION_UPDATE` 的载荷解析失败、载荷被拒、提升前台失败，
  以及 `ACTION_STOP`、`ACTION_CANCEL`、空 intent 等“决定不前台”的路径全部改走它。
- **Dart（顺序，根因）**：`_present` 不再重复下发**内容相同**的快照
  （`GenerationPresentation` 有值相等），从源头去掉“已结束代再次唤醒服务”。

两处都小，各修一层：Dart 去掉多余唤醒，Kotlin 保证任何来源的过期终态都不能杀死进程。

### 1.4 受控复现与复测（同一设备、同一 fixture）

| 场景 | 修复前 | 修复后 |
|---|---|---|
| `consec` 连续两次 401 | **REPRODUCED**（第一次失败即崩溃，pid 14437→18482） | **SURVIVED**（pid 20280 稳定，崩溃计数 18→18） |
| `recover` 失败后成功 | PASS | PASS |
| `instant` 立即 500 失败 | **REPRODUCED**（崩溃计数 16→18） | PASS |
| `stale` 旧终态晚到（A 失败后立刻起 B） | 未得出结论 | PASS（B 终态可见，A 的错误只留在正文，进程存活） |

`dumpsys dropbox` 中前台服务契约类崩溃累计 **18 条**，修复后四个场景跑完仍是 **18 条**，没有新增。
证据：`defects/def01-before-fix/`、`defects/def01-after-fix/`。

`NAT-03` 的**单次**错误可见性结果保留为 PASS（错误可见、无假成功、composer 可用、随后请求成功）；
“连续失败导致进程死亡”作为独立缺陷记录：修复前 FAIL，修复后四个场景复测通过。

## 2. 助手凭据：按应用现有流程解决（未新增注入通道）

上一轮把 GEN/DAT/PRM/GEO 整组卡在 `activate_model` 报
`Base URL, API key, and model are required.`。本轮先按要求**不改代码**排查：

- 先把合成 fixture 数据库装进 `files/kevera.sqlite3`，确认库里
  `provider_models.id = 5c903fc2-…`，`business_settings.active_provider_profile_id` 指向它。
- 用真实 UI（Settings → Model Provider → Edit provider）为对应 Provider 保存非空假密钥，
  然后**重新打开同一个表单**复核。

关键证据：写入后重新打开，密钥字段仍有值（`key_round_tripped: true`，写入前为空）。
`readApiKey` 在存储的 `target` 与当前 `kind + base_url` 不匹配时会返回 null，
所以字段能回填就证明 **provider id、协议/地址 target 与安全存储记录三者一致**。

结论：**不是 target/ID 不匹配，而是该设备上从来没有为这个 Provider 存过凭据**——
纯 Rust seed 写不进 Android 安全存储。按正常流程保存一次即可，随后 `Select Model` 激活成功
（应用日志中没有 `KeveraCore_activate_model` 错误），助手 `generate()` 立刻返回
`ok:KEVERA_TEST_OK`，原生生成也恢复。证据在 `provider-credential/`。

## 3. 冒烟 12 项：全部完成

| 用例 | 候选 | 结果 | 关键证据 |
|---|---|---|---|
| ENV-02 构建与安装包一致 | post | PASS | 宿主门禁 10/10；APK 内容核对；安装冷启 |
| ENV-03 全新安装无 Provider | pre | PASS | `pm clear` + 离线冷启动；无 Provider 发送得到可见错误；fixture 请求数 0 |
| ENV-04 首轮纵向冒烟 | post | PASS | 发送→落库→force-stop（PID 31798→空）→重启（PID 13665）→磁盘回读一致 |
| NAT-01 Chat Completions | post | PASS | 一次请求即一次生成；`[system, user]`；流式渲染；终态唯一 |
| NAT-03 网络错误 | post | PASS | 401 结构化错误、无假成功、随后请求成功 |
| NAT-08 原生生成离开页面 | post | PASS | Home 后继续，返回不重发，进程未变 |
| GEN-05 历史就绪门正向顺序 | post | PASS | 真实监听器闩锁：未释放 0 次调用，释放后恰好 1 次 |
| GEN-06 激活挂起时取消 | post | PASS | 真实 Stop → 公开 `generate()` 立即 `generation_cancelled`；释放旧闩锁未发模型请求；其后新请求正常 |
| DAT-10 面板隐藏后再启用 | post | PASS | 十轮隐藏/重开：未永久 closing，实例始终 1，每轮点击恰好 +1 |
| GEO-03 choice 分组与禁用项 | post | PASS | 真实点击 `<select>` 弹出原生选择；DOM 值与选择一致；disabled 项未被提供 |
| PRM-08 世界书 CRUD | post | PASS | 面板重开后仍在；条目含标记；删除成功（草稿相关子项见 §6） |
| LIF-01 确认后强停恢复 | post | PASS | PID 变更；count 与消息内 data 从磁盘恢复一致 |

## 4. 其它本轮取得的用例

| 用例 | 候选 | 结果 | 说明 |
|---|---|---|---|
| ENV-01 固定候选与隔离设备 | pre | PASS | worktree / 专用 AVD / serial 全程绑定 |
| GEN-01 真实按钮生成闭环 | post | PASS | 真实触摸：一次点击→一次请求，count +1 恰好一次，按钮复位 |
| DAT-09 脚本启停与事件清理 | post | PASS | 停用卸载并记录 `scriptUnloaded`；启用后恰好一份实例；一次点击 +1 |
| PRM-09 世界书实际激活 | post | PASS | 绑定条目以 `system` 槽位进入真实请求（index=1） |

## 5. 覆盖率

- 执行覆盖率：**16/90（17.8%）**（有有效结论的适用用例 / 适用用例）
- 已支持功能通过率：**16/16**
- 冒烟 12 项：**全部有有效结论**（全部 PASS）
- 候选分布：pre 2 项、post 14 项

`coverage.json` 同时给出按候选分组的计数与 DEF-01 的修复前后矩阵。

## 6. 未执行与仍然阻塞（精确原因）

| 用例/组 | 状态 | 精确原因与下一步 |
|---|---|---|
| PRM-08 的「有草稿时外部更新」「保存中继续编辑」「外部删条目」 | 未取证 | 需要**第二个写入方**同时改同一本书；本轮只有单客户端。可用第二个 Gecko 会话或并发调用公开 API 补齐 |
| GEN-07/08/11（两阶段取消、取消时间窗、迟到回执复用 ID） | 未执行 | 需要 fixture 支持“按阶段闩锁 + 可编排终态时序”；本轮只有单一 activation 闩锁 |
| GEO-02/04/05（alert/confirm/prompt、选择框打开时更新、页面使提示失效） | 未执行 | 需要把这些元素加入 fixture 页面并驱动原生对话框；GEO-03 已打通同一套校准与真实点击链路，可直接复用 |
| GEO-06（系统文件选择） | 未执行 | 需要专用 Download 目录样本与 DocumentsUI 交互 |
| LIF-02/03/05/06/07 | 未执行 | 需要可控延迟写入注入、桥断连手段与冷启动流程；LIF-01 已覆盖强停恢复 |
| LIF-08/09/10（两条覆盖升级、备份回滚） | 未执行 | 需要额外的基线 AVD 与旧提交 APK，本轮未搭 |
| NAT-02/04/05/06/07/09/10 | 未执行 | 需要第二、第三个协议的 Provider、图片选择器与 MCP 前置 |
| APP 全组、SEC 除观察项外 | 未执行 | 未搭对应用例 |
| PER 全组（含 F08） | 未执行 | 本轮未做测量通道；F08 仍无测量数据 |

上一轮整组受阻的 GEN/DAT/PRM/GEO 已按真实前置拆开：能跑的都跑了（见 §3、§4），
剩下的按上表逐项给出原因，**没有整组笼统标 BLOCKED**。

## 7. 观察（不构成用例结论）

1. 无 Provider 时错误文案是通用的 `The provided information is invalid.`，未提示需要配置 Provider。
2. API 37 上局域网 Provider 需要 `ACCESS_LOCAL_NETWORK`；拒绝时应用 UID 连接被静默丢弃，
   但错误可见、无假成功、无崩溃。本轮为继续测试用 `pm grant` 授予，已记入环境偏差。
3. `rebindChatWorldbook` 明确拒绝：`tavern_unsupported: worldbook noncurrent binding`（正确拒绝）。
4. `replaceVariables` 会整体替换该作用域：脚本把 chat 变量当计数器、又用同一作用域写别的键时
   会互相清空。这是 fixture 脚本自身的写法问题（已改为读脚本作用域计数），**不是产品缺陷**。

## 8. 归档与可复现性

- 运行目录：`build/tavern_acceptance/20260911T231517Z-283e36d/`
- 已归档（build 之外）：`/home/ss/kevera-tavern-acceptance-evidence/20260911T231517Z-283e36d/`，
  逐文件 SHA-256 见 `evidence-index.json`；ledger 中的凭据在写入时即替换为 `<redacted>`。
- 生产代码改动仅 3 个文件（1 个 Dart、2 个 Kotlin），全部在 worktree 的修复提交 `37afe55` 内；
  原工作树未被修改，也未推送远端。
- 新增可复用资产：`fixture-server/`（`def01.py` 受控复现、`smoke.py` 冒烟、`scripts_cases.py`、
  `gate_cases.py`、`gecko_cases.py`、`set_provider_key.py`、`panel.py`、`runner.py`），
  用法与踩过的坑见 `fixture-server/README.md`。

## 9. 结论

- DEF-01 已复现、已定位、已修复，并在四个受控场景复测通过；修复前后结果分开记录。
- 助手凭据问题按应用正常流程解决，未新增任何凭据注入通道。
- 12 项冒烟全部完成且通过；生成受阻时改为推进不依赖模型的脚本生命周期、世界书与 Gecko 控件用例。
- 计划 §9 的合并门槛仍未完全满足：90 项里 74 项 `NOT_RUN`，F08 仍无测量，
  `creator_notes` 顺序等契约项未动。本报告不声称整体通过。
