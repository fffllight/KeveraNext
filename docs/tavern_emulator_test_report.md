# 酒馆助手支线：模拟器验收报告（第 4 轮）

> 本文件是**当前轮**的报告；上一轮（第 3 轮）报告原文保留在
> `/home/ss/kevera-tavern-acceptance-evidence/20260911T231517Z-283e36d/final-report.md`，
> 其哈希与本轮文档替换前的 `docs/tavern_emulator_test_report.md` 一致（`23d40e73…`）。
> 仓库侧的 `docs/tavern_emulator_evidence_index.json` 同步换成本轮现场的逐文件哈希索引。

> 本轮以 `37afe55` 工作树与其 APK 为**唯一受测候选**，复用上一轮的专用 AVD 与测试资产。
> 不新增产品兼容功能，不为通过测试重构生成或编辑器。
> 只记录设备上实际执行的内容；宿主/单元测试不计入本报告的通过数。
>
> 执行日期：2026-09-12
> 设备：`emulator-5556` / AVD `codex_tavern_api37_fulltest` / API 37 / x86_64 / 1080×2400 @420dpi
> 本轮运行目录：`/home/ss/kevera-tavern-acceptance-evidence/20260912T063855Z-37afe55/`
> 上一轮（第 3 轮）报告与现场：`/home/ss/kevera-tavern-acceptance-evidence/20260911T231517Z-283e36d/`

## 0. 候选绑定与两处必须一起读的事实

受测候选未变，设备上安装的 APK 已**在本轮重新核对**（`gates/installed-apk-sha256.txt`）：

| | 源码 SHA | APK SHA-256 |
|---|---|---|
| 受测候选 | `37afe558d08338aa9a4adea2ee4a3d5792615868` | `9555f64864071efa727c7c947e545a5d8f43de460b3838f634c237900bdbe271` |

本轮每个用例的 `verdict.json` 都自带 `candidate_sha` / `apk_sha256` / `device`，
`evidence-index.json` 的头部也写了同一组身份，逐文件 SHA-256 覆盖本轮目录的每个产物。

### 分支拓扑仍未收敛（必须继续写明）

```
283e36d  docs(tavern): record the real-Gecko joint acceptance run     ← 计划参考代码
├── f19664f  docs(tavern): archive the API 37 emulator evidence …     ← codex/builtin-tavern-helper 的 HEAD
└── 37afe55  fix(android): satisfy the foreground service start …     ← 本轮受测候选（worktree 分支）
```

`f19664f` 是 **docs-only**：它归档了上一轮的报告与证据，**不包含 DEF-01 的修复**。
也就是说 `codex/builtin-tavern-helper` 当前 HEAD 仍是修复前的代码；本轮受测的 `37afe55`
只存在于 worktree 的 `codex/def01-fgs-start-contract` 上。合并评估前需要把该修复
cherry-pick 或合并到目标分支；本轮没有代做这一步，也没有改动用户那条 docs 提交。

### 统计口径

沿用第 3 轮更正的**子断言粒度**：父用例只有在计划里**全部** `expected` 项都有断言与证据时
才算完整 PASS，否则记 PARTIAL；语义无法判定记 NEEDS_CONTRACT；不可达记 BLOCKED。
`fixture-server/subcases.py` 是唯一事实源，`coverage_report.py` 由它生成 `results.jsonl` / `coverage.json`。

| 指标 | 第 3 轮 | 本轮 |
|---|---|---|
| 父用例总数 | 90 | 90 |
| 已执行父用例 | 17 | 17 |
| 完整 PASS | 13 | **15** |
| PARTIAL | 3 | 2 |
| NEEDS_CONTRACT | 1 | **0** |
| 子断言通过 | 48 / 286 | **51 / 286** |
| 子断言 BLOCKED | — | 1 |
| 冒烟父用例完整 PASS | 9 / 12 | **10 / 12** |

本轮进入完整 PASS 的是 `GEN-05`（原 NEEDS_CONTRACT）、`PRM-08` 与 `PRM-09`（原 PARTIAL）；
`GEN-06` 由完整 PASS 退回 **PARTIAL**，原因是它的第一项 expected 包含「真实取消」与
「受控桥断连」两半，本轮把后者如实记为 BLOCKED（见 §1.2）。

一件必须说明的事：本轮有 42 个子项是**沿用上一轮同一候选上的证据**（注释里都写了 `carried`），
没有在设备上重跑。它们与受测候选绑定关系成立（第 3 轮的 `post` 候选就是 `37afe55`），
但它们的证据在本轮目录之外，索引里以 `../20260911T231517Z-283e36d/` 形式指向上一轮现场。

## 1. 本轮在设备上得到的结论

### 1.1 GEN-05：拆成「就绪门」与「世界书求值阶段」两问，两问都定了

第 3 轮把两件事混在一问里，得到一个「generate 读旧值、/trigger 读新值」的差分并记 NEEDS_CONTRACT。
本轮按两问拆开重做，结论是：**那个差分是夹具缺陷，不是路径差异**。

**A. 就绪门（`GEN-05a`，两条路径都 PASS）**

用真实 `world_info_activated` 监听器闩锁把任务停住，监听器释放时通过公开 API 写变量；
另注册一个 `chat_completion_settings_ready`（契约上的最终提示词阶段，在所有激活监听器之后）
监听器，**在该阶段用公开 API 读变量并写入 marker**，marker 随请求发给 Provider。

| 路径 | 闩锁未释放期间 Provider 调用 | 释放后最终提示词阶段读到的值 | 请求里的 marker | 公开命令 |
|---|---|---|---|---|
| `generate` | 0 | `KVERA_GATE_NEW` | `KVERA_GATE_READ_KVERA_GATE_NEW` | resolved |
| `/trigger await=true` | 0 | `KVERA_GATE_NEW` | `KVERA_GATE_READ_KVERA_GATE_NEW` | resolved |

即计划的 expected[0]（未就绪不提交最终提示词）与 expected[1]（释放后请求读取 initialized、
不是旧值）在两条路径上**都成立**：载体必须放在契约上「在监听器之后」的那个阶段，
而它读到的确实是监听器写入后的值。

**B. 世界书求值阶段（`GEN-05b`，两条路径同值）**

把 A 的变量载体换回世界书条目里的 `{{getvar::gateValue}}`，并**在每条路径开始前把变量重置到同一起点**
（公开 API 写入并回读确认，两条路径的起点都是 `KVERA_GATE_OLD`）：

| 路径 | 起点 | 条目载体读到的值 | 宏是否展开 | 监听器写入 |
|---|---|---|---|---|
| `generate` | `KVERA_GATE_OLD` | **旧值** | 是 | 已确认 |
| `/trigger await=true` | `KVERA_GATE_OLD` | **旧值** | 是 | 已确认 |

两条路径一致，而且这个结果**与锁定上游相符**：条目内容在 scan 内就完成宏替换
（`tavern/upstream/st/worldbook.js:83`，对应上游 `checkWorldInfo` 的
`entry.content = substituteParams(entry.content)`），`world_info_activated` 在之后才发出，
并且此后**不再重算**条目内容。所以世界书条目**不可能**观察到本次监听器的写入，
用它当「就绪门」的载体是选错了载体；第 3 轮看到的 `/trigger` 新值，是因为两条路径共用同一个
chat 变量、第一条路径释放时写下的值没有被重置，第二条路径是从残留值出发的。

代码层面也确认两条路径走的是同一个准备函数（`host.js` 的 generate 与 trigger 都传
`createHistoryPreparation(...)`），没有任何按路径重算世界书的代码。因此本轮不改实现、
不为了凑一致重复组装，只把预期建立在锁定上游上。

### 1.2 GEN-06：真实取消两入口补齐；宿主存活时的真实桥断连留 BLOCKED

**真实取消（本轮重新取证，`GEN-06` PASS）**。两个公开入口分别用真实 Stop 取消：

| 入口 | 取消落点 | 公开命令 | 闩锁未释放期间 Provider 调用 | 释放旧闩锁后泄漏 |
|---|---|---|---|---|
| `generate` | 面板 app-bar 的 Stop（`stopBound`） | rejected `generation_cancelled` | 0 | 0 |
| `/trigger await=true` | 聊天页 composer 的 Stop（面板先关掉才够得到） | rejected `generation_cancelled` | 0 | 0 |

两次取消之后新生成恰好一次请求，进程身份不变。这里同时修正了上一轮的一个夹具问题：
`gate_cases` 的闩锁是一次性的（promise 只 resolve 一次，之后 `await` 直接穿过），
第二条路径因此没有真正停住；本轮改用每路径重新 arm 的闩锁，两条路径才都真的停在门上。

**受控桥断连（`GEN-06d` BLOCKED）**。用户要求优先用现有调试能力断开**实际消息端口**，
并且不得用「主动退出会话销毁宿主」替代。本轮把可达的手段都试了：

1. **调试面卸载桥扩展**（`GEN-06e`）：RDP 调试套接字可以拿到 **Gecko 父进程**的 chrome 权限 console
   （`root.listProcesses` → 父进程描述符 → `getTarget` → `consoleActor`），在那里
   `WebExtensionPolicy.getByID('tavern-bridge@kevera.local').active = false` 确实把策略卸载了
   （回读从 `active=true` 变成查不到）。**但在线端口仍然可用**：页面侧经端口的往返依旧 `resolved`（n=10）。
   卸载扩展不是可用的断连手段，而且扩展要重启进程才会重新注册。这是负面结果，已按负面结果记录。
2. **杀 Gecko 内容进程**（继承上一轮）：`google_apis_playstore` 生产镜像 `adb root` 被拒，
   shell UID 不能向应用 UID 的内容进程发信号；而且杀内容进程会连同页面一起销毁，
   与「宿主存活」这一前提互斥。
3. **畸形的协议消息**：从页面 realm 向真实端口投一条畸形 `kevera-request`，触发产品自己的端口校验分支
   （native 的 envelope 解析失败 → `source.disconnect()`）。结果：

   | 观察项 | 结果 |
   |---|---|
   | 端口是否真的断了 | 是（页面侧往返由 resolved 变 rejected：`Attempt to postMessage on disconnected port`） |
   | 宿主是否还在 | 是（`document.readyState=complete`、frame 数不变、进程存活） |
   | 模型请求 | 0 |
   | Web 侧 | 公开 `generate()` rejected `tavern_disconnected`，挂起任务被 Web 侧释放 |
   | 应用侧 | **没有**收到 `disconnected`（面板没有出现 `tavernEngineFailed` 文案），挂起任务未由应用释放 |

   这条路径确实拆掉了真实端口，也**没有伪造 disconnected 事件**（事件是产品自己在端口真的断开后产生的），
   但它是由页面发出的畸形消息触发的、属于产品自身的防御分支，不是「应用外部的连接丢失」；
   而且应用侧观察不到，因此不足以作为该子断言 PASS 的依据。

**结论**：本轮可达的所有手段都无法在**宿主存活**时让应用观察到一次真实的桥断连，
所以 `GEN-06` 的 expected[0] 记 **BLOCKED**（真实取消那一半已通过，写在注释里），
父用例退回 PARTIAL。**没有伪造**任何断连事件。

**主动退出会话销毁宿主单列**：`GEN-06c`（第 3 轮）作为一个独立观察保留在 `extras` 里——
Web 依赖阶段离开会话后主进程存活、未发模型请求、没有卡死的 Core 等待、重新进入后新生成正常。
它销毁宿主本身，因此**不构成**「受控桥断连」的证据，本轮明确不再拿它顶替。

附带记录一件应用侧行为（`GEN-06d` 现场）：端口死掉后应用再想 flush 时会失败，
面板进入「未保存」屏障——`_close()` 只有在 `checkpoint()` 成功后才关闭，
所以此时面板自己的 Back 关不掉，只能走显式的「放弃修改并关闭」。这是数据保护设计，
不是缺陷，但它决定了压测脚本必须先清理这个屏障（`r4.prepare_app()` 就是为它写的）。

### 1.3 PRM-08：定位问题解决，四项子断言全部通过

第 3 轮卡住的真实原因是**两层折叠**：行编辑器是折叠的 `<details>`，而它所在的 **Worldbooks 分区本身也是折叠的**。
Gecko 对折叠分区里的内容仍然返回盒子，但那里没有画出任何东西，命中测试命中的是覆盖其上的消息 iframe
（上一轮记录到的 `IFRAME#TH-message--0--0` 就是这么来的）。所以「按 CSS 盒子算坐标」在这条路径上必错。

本轮的定位手法（`PRM-08c`）：

1. 真实触摸展开 Worldbooks 分区（回读 `section.open === true`）；
2. 展开目标行、`scrollIntoView`、**等待布局稳定后重新取坐标**；
3. 命中自检：`document.elementFromPoint(中心)` 必须就是那个 textarea；
4. 触摸后**回读** `document.activeElement` 是不是该控件，且必须观测到 `input` 事件；
5. 设备侧坐标改用**无障碍树（uiautomator）给出的矩形**，不再用 CSS→屏幕的线性标定——
   分区展开、错误横幅、键盘都会让标定漂移，本轮就撞到过一次标定漂移导致的连续空触摸。

四项子断言（计划里 PRM-08 只有 4 项 expected）：

| expected | 结果 | 证据要点 |
|---|---|---|
| [0] 未编辑跟随存储 | PASS | 外部写入方改条目后，未编辑的行显示新值 |
| [1] 真草稿不丢 | PASS | 真实 IME 输入建立草稿（`input` 事件已观测，`activeElement` 是该 textarea）；随后外部更新没有覆盖草稿，存储确实是写入方的值 |
| [2] 旧回执不清新草稿 | PASS | 由真实 `worldbook` 请求/响应配对量出的保存窗口 **666ms** 内落入了真实 `input` 事件；保存只清掉它捕获的那一版，更新的草稿仍在编辑器里，且保存提交的是它捕获的版本 |
| [3] 删除不留下可误存的旧条目 | PASS | 删除回读 `deleted_entries=1`，本轮取值范围内没有残留的可保存行 |

为了让「保存中继续编辑」在设备上**可复现而不是靠运气**，夹具做了两件明确记录的事：
触碰 Save 会把焦点移走，所以之后要用页面 `focus()` 把编辑器重新聚焦（随后敲进去的仍是真实 IME 输入，
这是草稿契约真正关心的）；并用一条体积很大的世界书条目把保存往返从 6ms 撑到 ~670ms，
使「继续编辑」落进窗口内成为可观测事实，而不是概率事件。窗口大小与窗口内的输入事件数都在 `steps.jsonl` 里。

**本轮顺带更正了上一轮的两处错误**（都记在 `extras/PRM-08-corrections`）：

- **账本错位**：上一轮把 PRM-08 记成 5 个子项（索引 0..4），其中索引 0 写的是 CRUD/持久化
  （那属于计划的 `steps`，不是 `expected`），于是 `expected[0]` 被记到索引 1，整条右移一位。
  本轮按计划的 4 项重新对位。
- **夹具缺陷**：`delete_entry` 传的是 uid 数组，而 `deleteWorldbookEntries(name, predicate)` 的谓词
  是**按条目**调用的（lodash `_.remove`）——传数组会静默什么都不删、且仍然 resolve。
  上一轮从未执行到这一步，所以没暴露。本轮改为谓词并回读删除条数。

### 1.4 PRM-09：预算与缺依赖（本轮由 `PRM-09b` 推进）

第 3 轮 PRM-09 的 expected[2]（预算/缺依赖失败明确）没做，且当时被世界书编辑器坐标挡住。
本轮按用户要求**完全不依赖编辑器坐标**：条目与绑定只用公开 API 准备，
预算只通过**正常模型预算配置**来改（设置 → Model Provider → 供应商 → 激活模型 →
Context Budget 两个数字框 → Save，两个框无无障碍标签，按位置并与数据库列序核对确认）。
四个阶段都在设备上跑通，`PRM-09b` 判 **PASS**（`cases/PRM-09b/attempt-3/`，
另有一次也 PASS 的 attempt-2 与一次因脚本自身缺陷 BLOCKED 的 attempt-1，都保留）：

| 阶段 | 写入 | 回读确认 | 真实发送的结果 |
|---|---|---|---|
| 1 基线 | 不动（32768 / 128） | 表单与 DB 均为 32768 / 128 | 成功：1 次请求，落库 complete + `KEVERA_TEST_OK` |
| 2 缺预算 | 两个框清空 → Save | 表单两框为空、DB 为 NULL | 被拒：渲染缺预算文案、该消息落库 `worldbook_context_unknown`、**0 次请求**、无假成功、composer 仍在；第二次尝试同样失败而不是卡死 |
| 3 预算不足 | 200 / 100 → Save | 表单与 DB 均为 200 / 100 | 被拒：渲染超出预算文案、落库 `prompt_budget_exceeded`、**0 次请求** |
| 4 还原 | 32768 / 128 → Save | 表单与 DB 均回到 32768 / 128 | 恢复成功：1 次请求、complete + `KEVERA_TEST_OK` |

即计划的 expected[2]「预算/缺依赖失败明确」成立：两种失败都是**显式**的（有确定文案、
有稳定 code 落库、没有假成功、没有卡死），而且都不是靠只验证编辑器保存得到的。
应用日志还给出了量化原因：`Context window 200 < mandatory 63 + tools 489 + reserve 100`。

一条如实记录的观察（不作为缺陷判定）：无预算时**原生 composer 路径**给出稳定的
`worldbook_context_unknown`，而**面板公开 JS** 的 `generate()` 只 rejected 笼统的
`tavernUnsupported`（"This Tavern Helper capability is not supported yet."）。
两者都是显式失败、都 0 次请求，所以不改实现，只记录「具体 code 只在原生路径可见」。

## 2. 分类总表（按父用例）

| 父用例 | 候选 | 父状态 | 子项 |
|---|---|---|---|
| ENV-01 / ENV-02 / ENV-03 / ENV-04 | post | PASS | 全通过（沿用第 3 轮） |
| NAT-01 / NAT-03 | post | PASS | 全通过（沿用第 3 轮） |
| DAT-09 / DAT-10 / GEO-03 / LIF-01 | post | PASS | 全通过（沿用第 3 轮） |
| GEN-01 | post | PASS | 全通过（沿用第 3 轮） |
| **GEN-07** | post | PASS | 两阶段分别取消 + 未取消对照；本轮补了协议调用 trace 索引 |
| **GEN-05** | post | **PASS** | 就绪门两路径通过；求值阶段差分定性为夹具缺陷并引用锁定上游 |
| **PRM-08** | post | **PASS** | 四项全部通过（本轮新取证） |
| **GEN-06** | post | PARTIAL | 真实取消两入口通过；受控桥断连 BLOCKED（宿主存活时应用侧无法观察到） |
| **PRM-09** | post | **PASS** | 四项全部通过；[2] 由 `PRM-09b` 在本轮补齐 |
| NAT-08 | post | PARTIAL | Home 路径通过；应用内返回/通知返回/通知取消未测 |
| 其余 72 项 | — | NOT_RUN | 未执行 |

## 3. 本轮明确没有做的事

- 未新增任何产品兼容功能；未为了让用例通过而修改产品源码，源码 SHA 与 APK 哈希保持
  `37afe55` / `9555f648…` 不变。
- **NAT-08 的通知三条路径、GEO-02/04/05/06、持久化/升级/备份、其它 Provider、原生页面、
  F08 测量**：本轮没有做。设备时间是串行的（单个 AVD），本轮的设备预算用在了
  GEN-05 拆分重做、GEN-06 两入口取消与断连探查、PRM-08 定位重做与 PRM-09 预算上。
  这些项的状态与第 3 轮相同，没有假装推进。
- GEN-07 的 trace 索引已补（`GEN-07b` PASS），但过程中发现按原口径写的断言**本来会是空断言**：
  裸 `generate()` 不写变量，helper 的 `flush()` 没有脏数据要提交，因此 flush 根本不跨桥——
  原始 trace 里 flush 请求与完成都是 0 次，对照里也是 0 次。本轮改用真实调用索引：
  对照里恰好一次 `completePrompt`（这条是索引有效的非空证明），两个取消场景取消后
  `completePrompt` 均为 0 次，取消路径上出现的是 `stopGeneration`。flush 计数仍然记录，但不用作判据。
- 没有为了「过测试」重试到绿后覆盖：每个用例的每一次尝试（含空断言、脚本错误、
  被自己判定的无效尝试）都留在 `cases/<id>/attempt-*/`，报告只引用最终那次。

## 4. 下一轮建议顺序

1. **GEN-07 补 trace 索引**：把 `host_trace` 接进 `prompt_phase_cases`，为三个阶段各出一份
   「flush / 模型请求 / 阶段进入」索引，把「未执行 flush」从计数断言升级成可核对的调用序列。
2. **NAT-08 三条通知路径**：应用内返回主菜单、从通知返回、通知取消。通知栏可用 uiautomator 直接操作，
   成本可控；注意通知取消走的是 `GenerationPlatformChannel` 的 `cancelGeneration`。
3. **GEO-02/04/05**：把 alert/confirm/prompt 与「打开中更新选项」加进 fixture 页面，
   复用 GEO-03 已打通的原生对话框链路；GEO-04 回调未触发时要单列引擎/应用边界。
4. **GEN-06 的桥断连**：若要推进，需要一条**应用外部**的连接丢失手段。
   本机镜像上内容进程不可杀；可行的方向是让宿主路由/会话被销毁之外的通道断开
   （例如给测试留一个 debug-only 的端口关闭入口，属于产品改动，需要先决定是否接受）。
5. 其余：持久化/升级/备份、其它 Provider、原生页面、安全、F08 测量（F08 需先搭测量通道）。

## 5. 归档

- 运行目录：`/home/ss/kevera-tavern-acceptance-evidence/20260912T063855Z-37afe55/`
  （与上一轮并列，上一轮目录原样保留未改动）
- 逐文件 SHA-256：本轮目录的 `evidence-index.json`（由 `fixture-server/evidence_index.py` 生成，
  头部含本轮候选身份、目标分支说明与**上一轮索引的 SHA-256**，便于回溯对照）；
  仓库侧同一份索引在 `docs/tavern_emulator_evidence_index.json`
- ledger 中的凭据写入时即替换为 `<redacted>`；未使用真实凭据；会话内容全部为合成数据
- 本轮新增可复用资产：`host_trace.py`（Web↔native 协议调用 trace）、
  `rdp_priv.py`（Gecko 父进程 chrome 权限求值）、`rdp_raw.py`（原始 RDP 探测）、
  `r4.py`（本轮用例记录器）、`gen05_cases.py`、`gen06_cases.py`、`prm08b_cases.py`、
  `evidence_index.py`、`coverage_report.py`、`subcases.py`
- 本轮对共享夹具的修正：`rdp.py`（longString grip / null 完成值不再打断驱动）、
  `panel.py`（超长表达式改走 `@file`）、`prm08_cases.py`（快照截断、删除谓词）

## 6. 结论

- 统计口径仍是子断言粒度：**15 个父用例完整通过、2 个 PARTIAL、0 个 NEEDS_CONTRACT**，
  子断言 51/286（其中 42 项沿用同一候选的上一轮证据）。
- 本轮真正解决的是三件事：**GEN-05 的语义问题**（差分是夹具缺陷，预期改由锁定上游决定）、
  **PRM-08 的定位问题**（两层折叠导致坐标必错）与 **PRM-09 的预算/缺依赖**（两种失败都显式，
  而且全程不碰世界书编辑器坐标）。GEN-06 的两个公开入口取消、GEN-07 的调用 trace 索引也补齐了。
- 一个如实保留的 BLOCKED：**宿主存活时的真实桥断连**，本轮所有可达手段都无法让应用观察到，
  相关探查（含一条负面结果）都留了证据。
- 合并门槛仍未满足：72 项 NOT_RUN，F08 无测量，`creator_notes` 顺序等契约项未动，
  且**目标分支尚未包含 `37afe55`**。
