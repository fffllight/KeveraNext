# 酒馆助手支线：模拟器验收报告（第 5 轮）

本文件是当前权威报告。第 4 轮原文已随既有提交归档；本轮不重跑已经闭环的 `GEN-05` 与 `PRM-08`，只复用它们原有设备证据。

执行日期：2026-09-12 至 2026-09-13

证据目录：`/home/ss/kevera-tavern-acceptance-evidence/20260912T092244Z-6ed7a96/`

证据索引：`docs/tavern_emulator_evidence_index.json`，SHA-256 `43e9775997eecc56b8382bdcf0cf73b0fc7a33913d218adff5712602d4f1e3dd`，248 个文件

设备：AVD `codex_tavern_api37`，API 37，x86_64；运行期间串口先后为 `emulator-5556`、`emulator-5554`

限制：这是 Android API 37 模拟器验收，不等于 HyperOS 4 / Android 17 真机验收。

## 1. 候选身份与范围

| 身份 | 值 |
| --- | --- |
| 修复前候选 | `37afe558d08338aa9a4adea2ee4a3d5792615868` |
| 当前受测候选 | `6ed7a9602be00312363bb5332c3a21d7b87ce2ef` |
| 当前 APK SHA-256 | `9ff7c2b7af903e2e6c81491f06dc94dffd0e8d7bc8e3cfc02e8a2d7b09246548` |
| 候选分支 | `codex/def01-fgs-start-contract` |
| 报告分支当前基线 | `codex/builtin-tavern-helper` / `3caf57165d605ee91821f399dd3e60739198bb46` |

`6ed7a96` 是 `37afe55` 之上的单一产品修复。报告分支当前不包含该 Kotlin 修复；合并候选时必须保留 `6ed7a96`，不能只合并本文档。

本轮按真实依赖推进，不再让 NAT、Gecko、生命周期、原生页面和性能测量共同等待一个特殊断连场景。所有结论只覆盖实际执行的子项；未直接观测的指标明确记为未取证。

## 2. GEN-06 重新定性、根因与修复

### 2.1 `37afe55`：有效故障注入，结论为 FAIL

页面向真实扩展端口发送畸形协议消息后：

- `onPortMessage` 的协议校验分支确实调用了 `source.disconnect()`；
- 页面侧随后收到 `Attempt to postMessage on disconnected port`，证明真实端口已断开；
- 宿主页仍为 `document.readyState=complete`，frame 数不变，应用进程仍存活；
- Web 公开生成调用以 `tavern_disconnected` 失败，Provider 请求为 0。

因此这是有效的故障注入。故障是否由应用外部触发不是验收前提，不再记成“无法触发”的 BLOCKED。

`37afe55` 的真实缺陷是：本地主动 `source.disconnect()` 只关闭 Gecko 端口，却把 `port = null`、挂起 flush 失败和 Flutter `disconnected` 通知全部留给本地 `PortDelegate.onDisconnect`。该回调在锁定 Gecko 版本中不会因应用本地调用 `disconnect()` 再次到达，所以 Flutter 没有调用取消，Core generation 继续保持 `generating`。这不是缺少错误文案的推断，而是 Kotlin 端口路径、Flutter 通知和 SQLite generation 状态三层共同证明的 FAIL。

### 2.2 锁定 Gecko 语义

锁定依赖为 `org.mozilla.geckoview:geckoview:155.0.20260903215306`，AAR SHA-256：

`9bf3719cdf0c23d07a9d8de58446555aabe09c327df5bd5391648e2ff8221565`

对 AAR 字节码的 `javap` 证据表明，`WebExtension.Port.disconnect()` 会派发 `GeckoView:WebExtension:PortDisconnect`，随后执行内部 `disconnected()` 来注销监听器、关闭 dispatcher 并标记端口；它不会回调调用方自己的 `PortDelegate.onDisconnect`。证据：`gates/geckoview-155-port-javap.txt` 与 `gates/geckoview-155-aar-sha256.txt`。

### 2.3 `6ed7a96`：最小修复与复测 PASS

修复把本地主动关闭与远端断连统一到 `invalidatePort(source, disconnect)`：

- 先用 `port !== source` 保留端口身份校验；
- 幂等清空当前端口并失败所有待处理 flush；
- 仅本地主动路径调用 Gecko `disconnect()`；
- 未 dispose 时统一通知 Flutter `disconnected`。

协议校验没有删除，也没有新增 debug 关闭入口或自动重连架构。

复用同一畸形消息后，两次设备复测均为 PASS：

| 证据 | 结果 |
| --- | --- |
| Kotlin 端口身份/关闭路径 | 当前端口被一次性失效；非当前端口仍被身份校验挡住 |
| Web/Flutter | 公开调用 rejected `tavern_disconnected`；Flutter 显示断连状态并发起取消 |
| Core | generation 在路由销毁前由 `generating` 转为 `cancelled`，错误为 `generation_cancelled` |
| Provider / 进程 | 0 次 Provider 请求；PID 保持不变，宿主页仍在 |
| 保存屏障 | checkpoint 失败后显示明确的“放弃未保存修改”路径，不伪造保存成功 |
| 重新进入 | 同一 PID 重新进入后建立新端口，新生成恰好 1 次请求并成功 |

证据分别位于 `cases/GEN-06g/attempt-1/` 与 `attempt-2/`。正常 Stop 取消的 `generate`、`/trigger await=true` 两入口也在 `cases/GEN-06/attempt-1/` 保持 PASS。

## 3. GEN-07 证据口径

GEN-07 的阶段阻断、取消回执和回执后副作用抑制结论保持不变。调用 trace 可以证明取消后没有进入下一提示词阶段、没有向 Core 提交 `completePrompt`，并记录了 `stopGeneration`。

但裸 helper 用例没有制造脏变量，`flush()` 是否在本地被调用没有直接证据。该项单列为**未取证**；不能用“0 次跨桥 flush 请求”替代本地调用证据。报告不再保留重复的“补 trace”待办。

## 4. 本轮推进结果

### 4.1 Native、Gecko 与生命周期

| 用例 | 状态 | 结论 |
| --- | --- | --- |
| NAT-02 | PASS | OpenAI Chat Completions、Responses 与 Gemini 兼容协议均经本地 Provider 配置、连通与真实聊天路径验证 |
| NAT-08 | PASS | 应用内返回、点击通知返回、通知 Cancel 均作用于真实生成；进程未重启，取消后 Core 为 `cancelled` |
| GEO-02 | PASS | `alert`、`confirm`、文本 `prompt` 各结算一次且返回值正确 |
| GEO-04 | PASS | 打开的 select 在 option 更新后重建原生列表，旧项消失，新项只结算一次 |
| GEO-05 | **FAIL** | iframe 销毁后 Gecko actor 已中止且旧 JS 返回，但锁定 Gecko 没有发 `Prompt:Dismiss`；旧原生对话框残留并阻塞新 prompt |
| GEO-06 | **FAIL** | DocumentsUI 返回真实文件后，锁定 Gecko 将 document URI 解析为应用 UID 无权读取的 `/storage/emulated/0` 路径，文件 input 仍为空；取消、旧结果隔离与 Flutter picker 独立性子项通过 |
| LIF-08 | PASS | 从主线构建覆盖到候选后，稳定表哈希不变，持久化 marker 可重新打开 |
| LIF-09 | PASS | 从 `c84e00a` 覆盖到候选后，预期的运行时资产更新，数据库与脚本状态保持，重启重进正常 |
| LIF-10 | PASS | 有效备份恢复、损坏备份拒绝、生成中恢复屏障、取消后恢复及迟到旧流隔离均通过；三阶段 7 表逻辑哈希一致 |

GEO-05 与 GEO-06 是当前实际缺陷/平台限制结果，不降级为 BLOCKED。它们尚未在 HyperOS 真机上复核。

### 4.2 应用页面与数据

| 用例 | 状态 | 结论或缺口 |
| --- | --- | --- |
| APP-01 | PASS | 公开正文可搜索并跳转；工具错误与 `native_reasoning` 私有正文不可搜索，SQLite 证明 reasoning 与公开 text 分开持久化 |
| APP-02 | PARTIAL | 角色详情、Persona、Prompt Preset 与会话绑定保存通过，外键检查为空；删除仍被会话引用实体的规则未取证 |
| APP-03 | PARTIAL | 长按出现 Copy、Share、Select All；未直接证明剪贴板内容，也未覆盖 Markdown/代码块动作 |
| APP-04 | PARTIAL | Photo Picker 导入资产与源文件 SHA-256 相同；缺少合格聊天生成图片，角色 Gallery 与保存到系统路径未取证 |
| APP-05 | PARTIAL | 手工 Moment、图片、Like 与评论取消通过；角色生成 Moment 的失败不重复和递归上限未执行 |
| APP-06 | NOT_RUN | 本轮未执行 |
| APP-07 | PARTIAL | 已遍历聊天、角色、Moments、设置、Provider、备份、日志及系统选择页；未按完整页面清单逐项建断言 |
| APP-08 | PASS | 日志刷新/导出通过；131 条均为有效 JSONL，测试密钥、Bearer、Authorization、API-key 字段及私有 reasoning 均为 0 命中；Clear 二次确认后取消，未删日志 |

## 5. F08：输出完整，但分片成本不是线性

F08 使用公开 `generate()` 与真实 Web→native `output` trace，比对相同 32 KiB 输出的 8 分片和 256 分片。夹具最初只生成 4097 字节，已把该次保留在 `attempt-invalid-fixture/`，修正夹具后才采纳测量结果。`attempt-4-postprocess/` 只修正 RDP 1000 字符 longString 截断导致的后处理，没有重跑生成。

| 指标 | 8 分片 | 256 分片 |
| --- | ---: | ---: |
| 最终长度 | 32768 | 32768 |
| 最终 SHA-256 | `a5cd59b9d4804318c3dd856e8f35ebea3552e738b09b4e82e4187cee3c4b9c9a` | 同左 |
| `output prepare` | 9 | 257 |
| `output finish` | 1 | 1 |
| 累计 `text` 字符 | 180224 | 4243456 |
| 增量 `delta` 总字符 | 32768 | 32768 |
| Provider 线级写入 | 10 次 / 34406 字节 | 258 次 / 80038 字节 |

256 分片的累计 `text` 搬运量是 8 分片的约 23.5 倍。原因是 runtime 每次 delta 都累积完整 `entry.text`，`tavern/input.js` 每次 prepare 又同时发送累计 `text` 与增量 `delta`；变量操作还通过串行 Promise 链排队。故 F08 测量用例本身为 PASS，但它揭示了明确的 O(N²) 累计 payload 风险。

以下仍是未取证，不得从上述数字外推：

- Rust→Flutter 队列峰值；
- Provider 写入次数对应的跨桥队列长度；
- 堆积队列中的取消延迟与释放结果。

因此更大的 PER-01/PER-02 性能验收仍为 PARTIAL / NOT_EVIDENCED。

## 6. 统计更正与剩余项

第 4 轮写成“17 / 90 已执行”时，未执行数应是 **73**，不是 72。由于本轮新增的 NAT、GEO、LIF、APP、F08 证据尚未重新映射到原 `subcases.py` 的 286 个 canonical 子断言，本报告不编造新的全局通过数，也不重写旧账本总计。

当前真实未闭环项：

- GEO-05 的失效 prompt 原生对话框清理；
- GEO-06 的 document URI 可读文件交付；
- GEN-07 的本地 `flush()` 调用直接证据；
- APP-02/03/04/05/07 上表列出的剩余子项，以及 APP-06；
- F08 的 Rust→Flutter 队列峰值与积压取消测量；
- HyperOS 4 / Android 17 真机复核。

GEN-05 与 PRM-08 本轮没有重跑，继续采用此前同候选链上的已闭环证据。所有尝试，包括夹具错误、后处理受阻和最终 FAIL，均保留在证据目录；没有用后一次结果覆盖前一次现场。

## 7. 第六轮交付收敛（2026-09-13）

本节追加在第五轮之后，覆盖其中已经修复并重新执行的结果；第五轮原始记录不改写。受测源码为 `604aaad`，并已包含前序的前台服务启动契约修复与 `6ed7a96` 端口失效修复。最终 x86_64 debug APK SHA-256 为 `ef3dc6b4ca798c080bddaf1afb35f7100f47d91fa9a6d9f36db31ceb8489adb7`，安装于 `codex_tavern_api37`（API 37 / x86_64 / 16 KB 页镜像）。本轮仍不是 HyperOS 真机证据。

### 7.1 已关闭的缺陷

| 项目 | 当前结果 | 真实行为证据 |
| --- | --- | --- |
| 提示词阶段取消持久化 | PASS | `generate_after_data` 与 `chat_completion_settings_ready` 两个阶段分别用真实 Stop 取消；公开 Promise 均以 `generation_cancelled` 拒绝、Provider 请求均为 0，SQLite 最新两条 `tavern` generation 均为 `cancelled / Cancelled / generation_cancelled`，不再出现 UI 为 cancelled、重启后为 failed 的分裂状态 |
| GEO-06 | PASS | DocumentsUI 选择真实 `GEO06.txt`；应用 UID 直接读取 `/storage/emulated/0/Download/GEO06.txt` 仍为 `Permission denied`，但 Gecko 文件对象得到 17 字节 `GEO06_PAYLOAD_v1\n`、FNV-1a `c21dd92b` 与 `fileCount=1`；取消不制造文件，旧 iframe 结果不投递给新 iframe，Flutter 备份 picker 不受影响，退出助手后私有临时文件无残留 |
| F08 累计 payload | PASS | 8/256 分片都返回 32768 个 `K`，SHA-256 均为 `a5cd59b9d4804318c3dd856e8f35ebea3552e738b09b4e82e4187cee3c4b9c9a`；prepare 仍为 9/257 次，但两组累计 `text` 都只有 32768 字符，`delta` 总量也均为 32768。第五轮的 180224/4243456 字符 O(N²) 搬运已消除 |

GEO-06 的修复不依赖 Gecko 对外部 document URI 的不完整解析：Android 先通过 `ContentResolver` 把用户选中的文档复制到当前助手视图独占的应用私有缓存，再把可读的 file URI 交给 Gecko；视图释放时只删除自己的缓存目录。F08 仅在 final prepare 携带累计全文，增量 prepare 只携带 delta；公开 full/incremental/end 事件与最终返回文本保持原语义。

### 7.2 GEO-05 的最终边界

GEO-05 仍为锁定 GeckoView 155 的外部调试销毁限制。真实复测中，嵌套 iframe 正在执行同步 `confirm()` 时由 DevTools RDP 从页面外部移除：Gecko actor 报 `AbortError` 并被销毁，但没有发送 `Prompt:Dismiss`，原生对话框残留。此时页面 JS 事件循环被同步模态框阻塞，MutationObserver、`window.postMessage` 和宿主请求均不能在对话框结束前运行；因此 Web 侧预清理、观察器或桥调用不能修复该外部销毁顺序。试验代码已移除，没有把无效机制留进候选。

正常产品生命周期仍由既有路径覆盖：页面自身不能在同步提示框未返回时继续执行销毁代码，整个助手视图退出时 `TavernPromptDelegate.release()` 会 dismiss 当前提示并释放一次性结果。本轮没有找到 GeckoView 公开 API 可在任意子 frame actor 销毁时得到原生回调，故不引入固定超时、轮询或私有 API。该限制不改写为 PASS；需要升级 Gecko 或 HyperOS 真机出现可复现的实际用户路径后再处理。

### 7.3 交付门禁

- Rust：`cargo fmt --check`、严格 Clippy 通过；`cargo test --lib` 为 583 passed / 0 failed / 8 ignored。
- Tavern Web：bundle 重建、`node --check` 通过；75 passed / 0 failed。
- Flutter：`flutter analyze --no-pub` 无问题；284 tests passed。
- Android：`:app:compileDebugKotlin` 与 `:app:testDebugUnitTest` 通过；最终 APK 安装成功，应用进程与 Chats/Characters/Discover/Settings 主导航可见。
- arm64 release：`app-arm64-v8a-release.apk` 为 243741265 bytes，SHA-256 `e4e696ae174bdd201c521c61c460c05b185345faa3dea8de8621999171a95640`；只含 arm64-v8a 的 17 个原生库，全部 ELF LOAD 至少 16 KB，`zipalign -c -P 16 4` 通过，Tavern/ST/QuickJS 许可证仍随包携带。该包沿用本机 debug 签名且未在 HyperOS 真机安装。
- 差异：`git diff --check` 通过；没有升级依赖或修改业务本地化文案。

第五轮 APP-02/03/04/05/07 的未取证子项、APP-06、PER-01/PER-02 的更大队列指标，以及 HyperOS 4 / Android 17 真机复核仍保持原验收边界；它们不是本轮三个已证实缺陷的回归结果，也没有被静态或模拟器检查冒充为已通过。
