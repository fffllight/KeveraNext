# 酒馆助手支线：验收汇总与历史现场

历史综合验收结论见第 14 节（2026-09-15），后续正则修复的交付身份见第 15 节；第 15 节未重跑全量设备验收。各节保留其当时的候选身份和结果，不代表当前 main 的验收状态。

本文件汇总这些历史轮次的验收报告。第 4 轮原文已随既有提交归档；后续各节保留前一轮现场并明确覆盖关系，不重写已发生的 FAIL。原轮次已经闭环的 `GEN-05` 与 `PRM-08` 结论保持其原候选范围。

以下执行环境、证据摘要和第 1 节分支状态属于 `6ed7a96` 候选轮次；后续轮次以各节记录及证据索引为准。

执行日期：2026-09-12 至 2026-09-14

证据目录：`/home/ss/kevera-tavern-acceptance-evidence/20260912T092244Z-6ed7a96/`

证据索引：`docs/tavern_emulator_evidence_index.json`，SHA-256 `2ab18aa836bdad798a8b670f553aaf331b7ffffd87e9adad3a6c2c4e4ecc5711`，325 个文件

设备：AVD `codex_tavern_api37`，API 37，x86_64；运行期间串口先后为 `emulator-5556`、`emulator-5554`

限制：这是 Android API 37 模拟器验收，不等于 HyperOS 4 / Android 17 真机验收。

## 1. 候选身份与范围

| 身份 | 值 |
| --- | --- |
| 修复前候选 | `37afe558d08338aa9a4adea2ee4a3d5792615868` |
| 本轮受测候选 | `6ed7a9602be00312363bb5332c3a21d7b87ce2ef` |
| 本轮 APK SHA-256 | `9ff7c2b7af903e2e6c81491f06dc94dffd0e8d7bc8e3cfc02e8a2d7b09246548` |
| 当时候选分支 | `codex/def01-fgs-start-contract` |
| 当时报告分支基线 | `codex/builtin-tavern-helper` / `3caf57165d605ee91821f399dd3e60739198bb46` |

`6ed7a96` 是 `37afe55` 之上的单一产品修复。当时报告分支不包含该 Kotlin 修复，因此该轮合并要求保留 `6ed7a96`，不能只合并本文档；这不是当前分支的待办。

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

## 8. 第七轮：资源边界、文件生命周期与 286 子断言收口（2026-09-14）

本节覆盖第 5、6 轮中已经重新执行的 APP-02/03、SEC-01/03/05/06、PER-01/02 和文件/通知专项结果。最终受测产品源码为 `d68901f1411202f1c53819754d2d06e42582f821`。文件提示、通知、APP-02/03、SEC-01/05 先在同轮中间候选 `b608e625463233d256ed9e86580ea88aeb0b9c37` 上完成；最终候选新增的 Rust 改动只影响 Tavern JSON 大小边界。本节不把中间候选结果写成最终 APK 重跑结果。

### 8.1 最终候选和 APK 身份

| 身份 | 值 |
| --- | --- |
| 分支 | `codex/builtin-tavern-helper` |
| 文件流修复 | `8b75344a697509254cf954bcf82d4a74ea6896fa` |
| 受控慢文档夹具 | `b608e625463233d256ed9e86580ea88aeb0b9c37` |
| Tavern JSON 资源上限修复 / 最终产品源码 | `d68901f1411202f1c53819754d2d06e42582f821` |
| 最终 debug APK | 767433895 bytes |
| 本地与设备 APK SHA-256 | `c43182103ffbfa347b4b4b1c378297aa09b3ef2c6d3e02d275e41cb41b958140` |
| 设备 APK | `/data/app/~~RMGrHcIxyc6wThjX8Ym8Sg==/com.ss.kevera_next-vCVT_6cYO4duFdF8NcV0WA==/base.apk` |
| 设备 | `codex_tavern_api37` / `emulator-5554` / API 37 / x86_64 / 16 KiB page |

`build/app/outputs/flutter-apk/app-debug.apk` 与设备 `base.apk` 的大小和 SHA-256 在最终门禁后再次一致。工作树中用户原有的 `tavern/build.mjs` 修改没有被覆盖、暂存或提交。

### 8.2 `TavernPromptDelegate` 输入流泄漏

根因是 `ContentResolver.openInputStream()` 已经成功后，旧代码先求值 `file.outputStream()`，再进入 `input.use`。因此输出流创建抛错时，输入流从未进入资源保护范围。修复让 copy helper 接收延迟的 `openOutput`，先进入 `input.use`，再创建并保护输出流；没有增加第二套复制实现。

修复前新增回归能稳定证明输入流未关闭；修复后 `TavernPromptDelegateTest` 5/5 通过，覆盖：

- 输出打开失败时输入流关闭；
- 正常复制字节一致且输入/输出均关闭；
- 受控中途取消后两个流均关闭，观察到取消后不再写入。

debug-only `SlowDocumentsProvider` 提供 32 MiB、每 16 KiB 延迟 10 ms 的可控文档流。设备在 DocumentsUI 返回 336 ms 后仍观察到临时文件从 3120 KiB 增长到 3716 KiB；关闭助手面板后 2 秒内没有 change event，部分文件消失，PID 保持 `6369` 且聊天 UI 可继续交互。重新进入后旧结果没有投递到新 prompt，新选择的 1 MiB 文件长度和 SHA-256 精确一致。两文件正常选择也分别得到 1 MiB / 2 MiB 和精确哈希；离开会话释放平台视图后 staging 无文件残留。

这里证明的是 resolver read/write 检查点之间的协作式取消，不声称能同步中断永不返回的第三方 `ContentProvider` 阻塞读取。先前 512 MiB 稀疏文件约 96 ms 即完成，已明确保留为无效慢流夹具，不计入取消验收。

### 8.3 前台通知陈旧终态回归

专项复测检查完整通知内容、flags、service、PID 和日志，而非只比较通知 ID：

- fresh service 收到 stale terminal：payload 被忽略，service、1001、1002 均无残留；
- retained completion 后收到 stale terminal：1001 仍为原完成标题/正文且无前台 flag，1002 为 0；
- 连续 failure A → failure B → success C：旧 A/B 终态均被 active generation identity 拒绝，新任务保持运行并按各自终态结束；
- PID 全程不变，无 `ForegroundServiceDidNotStartInTimeException`、app fatal 或 ANR。最终已清除测试通知和 service。

### 8.4 APP 与安全负向结果

| 用例 | 状态 | 本轮实际结果 |
| --- | --- | --- |
| APP-02 | PASS | Persona 绑定删除后明确回退为无 Persona；Preset 绑定删除后明确回绑默认 preset；UI、SQLite 外键与 `foreign_key_check` 一致 |
| APP-03 | PASS | 1257 字符长代码真实 Copy/Paste 长度和哈希一致；折叠展开不丢原文；关闭 Markdown 后 raw fenced text 与数据库哈希一致；重启只清临时草稿 |
| APP-04 | PARTIAL | 导入图片与来源哈希一致；系统保存终态与取消/拒绝未取证 |
| APP-05 | PARTIAL | 手工 Moment 的正文/图片/UI/SQLite 一致；角色生成失败不重复、角色生成边界和递归上限未完成 |
| APP-06 | NOT_RUN | 本轮未执行模型辅助任务与上下文摘要专项 |
| APP-07 | PARTIAL | 遍历主要页面，但没有按完整页面清单逐项建立专用断言 |
| APP-08 | PARTIAL | 日志查看、导出和隐私扫描通过；只在 Clear 二次确认页取消，未执行“清理后继续记录”，因此纠正第 5 轮过宽的父级 PASS |
| SEC-01 | PASS | unsupported API、slash 命令和超预算生成均明确拒绝；Provider 0、数据库无半写、PID 稳定 |
| SEC-03 | PARTIAL | 真实 HTTP 跨源 frame 读取 parent/ST 均为 `SecurityError`，伪造 bridge 消息无响应，顶层 HTTP 导航被拒绝，合法同宿主调用正常；原生 `onConnect` 的 session/扩展 ID 拒绝只有源码核对，未做第二扩展故障注入 |
| SEC-04 | NOT_RUN | 文件 prompt 与通知的 stale identity 不能替代 Core epoch/revision 与重复终态故障注入 |
| SEC-05 | PASS | 私有和 Downloads canary 均不可 fetch，ST 投影无 key/header sentinel；只使用假密钥，网络生成仍走原生 Provider |
| SEC-06 | PASS | 10 MiB 精确 JSON 边界通过，+1 byte 以 `prompt_expansion_limit` 拒绝；变量和消息两入口均无半事务，丢弃提示后可重进，SQLite 完整且 PID 稳定 |
| SEC-07 | PARTIAL | 断流/错误后同一宿主可恢复；未知社区样本隔离没有独立设备证据 |
| SEC-08 | PARTIAL | 最终 debug 候选的公开故障注入仍过安全/事务检查；第 6 轮 release 隔离没有在 `d68901f` 后重建，不能沿用为最终 release 结论 |

SEC-06 的根因是公共 `replace_tavern_variables` 与 `apply_tavern_messages` 在 JSON parse 前没有使用仓库已有的 `MAX_PRESET_BYTES` 上限，10 MiB + 1 的变量对象会被完整解析并落库。最终修复在两个 Rust API 边界解析前统一拒绝超限 JSON，并增加无写入回归；没有改变消息重复数字索引的锁定 JSSR 合并语义，也没有引入新配置或依赖。

### 8.5 F08 队列与取消测量

公开 `generate()` 分别用 100 / 1000 / 10000 个语义 delta 生成完全相同的 40960 个 `K`，SHA-256 均为 `19b792e07e813571ce55dd74df883444554fef15868d873213413b6bfda55027`。运行时间分别为 528 ms、3106 ms、26570 ms；Web output 工作峰值分别为 100、1000、10000，原生 output in-flight 峰值均为 1。累计 output request JSON 为 219892 / 719392 / 5714392 bytes，观测到的 Rust event JSON 为 131369 / 189075 / 775081 bytes；10k 场景 RSS 峰值 550748160 bytes，未触发 1200 MiB 安全阈值。

为测 Rust→Dart backlog，先停在 Provider 首 delta，暂停 Dart isolate 后释放 Provider：1002 次线级写入在 51 ms 内完成，Web 仍只消费一条；恢复时构造出 1000 个排队应用事件（999 delta + `output_finished`），序列化 JSON 下界 144941 bytes。暂停期间公开 stop 恰好请求一次；恢复后排队增量被送达，但 Web stopped guard 抑制 `finish`，公开 Promise 为 `generation_cancelled`，数据库在 VM 恢复时间点后 36 ms 持久化 cancelled。人为保持 Dart 暂停的 38.34 秒只用于诊断，不是产品取消延迟。

因此 PER-01 三个子断言均 PASS。PER-02 保持 PARTIAL：事件层、线级写入和取消后队列已在设备上分开测量，但逐增量副作用次数仍只有锁定的 Node 测试，没有伪装成最终设备计数。

### 8.6 90 / 286 权威台账

`cases/resume-20260914/subassertions.jsonl` 按原计划逐条列出全部 90 个父用例和 286 个子断言；`coverage.json` 只在一个父用例的所有子断言均 PASS 时给父级 PASS。当前结果：

| 粒度 | PASS | PARTIAL | FAIL | NOT_RUN | BLOCKED |
| --- | ---: | ---: | ---: | ---: | ---: |
| 父用例（90） | 30 | 10 | 1 | 49 | 0 |
| 子断言（286） | 112 | 10 | 3 | 161 | 0 |

286 个子断言的证据来源为：最终 APK 设备证据 18，中间候选设备证据 14，复用设备证据 85，单测 1，静态检查 1，报告边界 4，未充分取证 163。状态与来源是两个独立维度；例如单测可以解释局部语义，但不会因此冒充最终设备验收。

唯一父级 FAIL 仍是 GEO-05。部分覆盖为 `GEN-07`、`APP-04/05/07/08`、`SEC-03/07/08`、`PER-02/07`；`APP-06`、`SEC-04` 与另外 47 个父用例保持 NOT_RUN。完整逐项清单和证据候选身份以 JSONL 台账为准。

### 8.7 最终门禁与清理

- Rust：`cargo fmt --check`、`cargo clippy --lib --all-targets -- -D warnings` 通过；`cargo test --lib` 为 584 passed / 0 failed / 8 ignored（592 total）。
- Android：目标 `TavernPromptDelegateTest` 为 5 passed / 0 failed；最终 debug APK 已构建、安装并再次核对设备哈希。
- Tavern Web：`node --test test/tavern_input_test.mjs` 为 10 passed / 0 failed。
- Flutter：`flutter analyze --no-pub` 无问题。
- 差异：提交前执行 `git diff --check`；只暂存本任务文件，保留无关 `tavern/build.mjs`。
- 清理：host 临时大文件和 SEC-06 目录已移入回收站；设备 canary、GEO-06/大文件夹具、1001/1002 通知、前台 service、本轮 6000/33067 forward、19081 reverse 与 fixture server 均已清理；原有 6089 Gecko 调试 forward 保留。

剩余真实阻塞/边界没有变化：GEO-05 需要 GeckoView 提供 actor 销毁时的 prompt dismiss 信号、升级后复核，或在 HyperOS 真机上出现可复现产品路径后再处理；HyperOS 4 / Android 17 真机验收仍未执行。本报告中的 API 37 x86_64 结果不能替代该真机结论。

## 9. 第八轮：数据安全、恢复与应用剩余项（2026-09-14）

本轮按 SEC-04 → APP-06 → 相册、Moments、日志的顺序推进。输入流、通知、就绪门和草稿代码没有变化，因此没有从头回放这些已关闭用例。设备证据继续使用已安装的 `d68901f` / `c4318210` 最终 debug APK；新增的 Rust/Flutter 变更只增加回归断言，不改变产品代码，工作树基线为 `ec9b2cb7886377493a7ae494447e508607c63453`。既有无关 `tavern/build.mjs` 修改仍未触碰。

### 9.1 SEC-04：Core 身份与终态

先沿实际调用链核对了 Core 已有机制：变量版本绑定 scope、owner、revision 与 Core epoch；restore 即使恢复出相同数字 revision 也会旋转 epoch；身份校验与写入处于同一事务；prompt/output 回执在结算前校验 session/request identity。没有发现需要修改产品代码的缺陷。

以下四个定向 Rust 回归各精确选中 1 个测试并通过：

- restore 后旧 epoch 被拒绝，即使数据库 revision 数值相同；
- stale/foreign revision 写入被拒绝且不改当前 owner；
- prompt 取消后复用 request id 的迟到回执被拒绝，并重新执行预算校验；
- output 终态等待回执并在取消/重开后保持清理结果。

最后一项新增了重复终态断言：完成后再次发送 `finish` 与 `fail` 均得到 `tavern_conflict`，`stop` 返回无活动任务，重开数据库后同一会话仍只有一条 generation。SEC-04 两个子断言因此均为 PASS，证据类型明确为 unit test，不冒充设备故障注入。详情见 `cases/resume-20260914/security/sec04-result.md`。

### 9.2 APP-04/05/06/08

| 用例 | 当前状态 | 本轮证据 |
| --- | --- | --- |
| APP-04 | PASS | 聊天生成图进入角色 Gallery；保存后 MediaStore 实际创建 68-byte PNG，Core 资产与系统文件 SHA-256 同为 `431ced69…5460`；取消/拒绝不伪报成功由 Flutter 回归覆盖 |
| APP-05 | PASS | 角色生成正文和图片提示词后只调用所选 MCP 图片工具；UI、SQLite answered step、附件与文件哈希一致；失败重启不重放及 20 评论递归上限由 Core 回归覆盖 |
| APP-06 | PASS | 助手/工具流程后真实聊天仍触发 suggestions 后台任务，UI 与 SQLite 为 ready；摘要重组不重复宏副作用、两个会话逆序完成不串状态由 Rust/Flutter 回归覆盖 |
| APP-08 | PASS | 163 条旧 Request 日志确认清空后界面为空；新聊天与 suggestions 随后重建 4 条有效 JSONL，刷新页可见，进程保持存活 |

APP-05 角色生成的前两次尝试因外部 fixture 尚未识别 JSON 中转义的中文 Moment 合同而返回 `KEVERA_TEST_OK`，只产生无图的 `picture_no_prompt` 结果；它们保留为无效夹具尝试，不计入验收。修正 fixture 后的有效尝试返回 `Generated Moment fixture` / `blue fixture pixel`，只调用 `ImageFixture.generate_image`，附件 SHA-256 为 `431ced69…5460`。

设备和单测证据分别位于：

- `cases/resume-20260914/app04/`
- `cases/resume-20260914/app05/`
- `cases/resume-20260914/app06/`
- `cases/resume-20260914/app08/`

### 9.3 台账与验证

更新后的 90 / 286 台账仍只在一个父用例的全部 canonical 子断言均 PASS 时给父级 PASS：

| 粒度 | PASS | PARTIAL | FAIL | NOT_RUN | BLOCKED |
| --- | ---: | ---: | ---: | ---: | ---: |
| 父用例（90） | 35 | 7 | 1 | 47 | 0 |
| 子断言（286） | 123 | 9 | 3 | 151 | 0 |

证据来源为：最终 APK 设备 22，中间候选设备 14，复用设备 84，单测 8，静态检查 1，报告边界 4，未充分取证 153。唯一父级 FAIL 仍为 GEO-05；当前 PARTIAL 为 `GEN-07`、`APP-07`、`SEC-03/07/08`、`PER-02/07`。

本轮验证结果：

- Rust：`cargo fmt --all -- --check` 通过；严格 Clippy `--lib --all-targets -- -D warnings` 通过；10 个 SEC-04、APP-06、Moments 定向回归各为 1 passed / 0 failed。
- Flutter：`chat_model_tasks_test.dart` 与 `album_photo_viewer_test.dart` 合计 11 passed / 0 failed；`flutter analyze --no-pub` 无问题。
- 设备：APP-04/05/06/08 均保留 UI hierarchy、截图、Provider/MCP ledger 或 SQLite/JSONL 证据；API 37 x86_64 仍不等于 HyperOS 4 / Android 17 真机验收。

本轮没有产品缺陷修复需要生成新 APK。未修改的已关闭输入流、通知、就绪门和草稿路径没有重复执行；它们仍沿用第七轮同候选链证据。

## 10. 第九轮：剩余 PARTIAL 与最终候选收口（2026-09-14）

本轮只补齐第八轮明确列出的 `GEN-07`、`APP-07`、`SEC-03/07/08`、`PER-02/07` 缺口。`APP-04/05/08` 已在第八轮闭合，且从其受测产品源码 `d68901f` 到当前 `12bac55` 只有文档、Dart/Rust 回归、`tavern/build.mjs` 变化；Rust 新增内容均位于测试模块，已打包的 `android/app/src/main/assets/tavern-host/runtime.js` 未变化。因此这些用例保留原源码、APK 与 provenance，不冒充本轮 APK 重跑。

### 10.1 最终候选身份

| 身份 | 值 |
| --- | --- |
| 分支 / HEAD | `codex/builtin-tavern-helper` / `12bac553b5abf40966627879a3c9d6e584dcdd2f` |
| 当前 debug APK | 793119592 bytes / `a0277c5c1b8e48dd2af2038a6c83ce631891dc836befb3cae48ff3230fb9b074` |
| 设备 APK | 与本地 debug APK 大小、SHA-256 完全一致 |
| debug 测试夹具 | `android/app/src/debug` 下的 SEC-03 Receiver、替代扩展资产及 manifest 项；它们直接构造回调参数，只能作为合成 native 合同证据，组合身份记录在 `candidate-map.json` |
| 最新 arm64 release | 243872393 bytes / `19534f356204df88a60f24c7764801d0110fb604905fd290ef49c3fd87988100` |
| 设备边界 | `emulator-5554` / API 37 / x86_64 / 16 KiB page；不是 HyperOS 真机验收 |

三个 debug 夹具在验收时以 `12bac55` 之上的工作树内容存在，并随本报告一并提交；Receiver 通过反射构造 `MessageSender` / `Port` 后直接调用生产 `MessageDelegate.onConnect`，没有让错误 session 或第二扩展经 Gecko 路由到该回调。因此它只证明 Kotlin 拒绝分支合同，不能称为真实设备身份故障注入。最终账本逐条保留 `source_sha`、`apk_sha256` 与 `provenance`：只有本轮受影响或新闭合断言指向当前 debug/release 产物，旧证据不被重标为当前 APK 执行。第十轮已删除这组非代表性 debug 夹具，并将 SEC-03 拆成综合验证和设备覆盖两个结论。

### 10.2 缺口闭合结果

| 用例 | 状态 | 本轮直接证据 |
| --- | --- | --- |
| GEN-07 | PASS | 在设备实际 `runtime.js:21080:12` 的 `await flush();` 设置 ThreadActor 断点：未取消对照命中 1 次，第一阶段和第二阶段取消各命中 0 次；第二阶段确实已进入，公开 Promise 为 `generation_cancelled`，`completePrompt` 与模型请求均为 0 |
| APP-07 | PASS | 33/33 个命名 `*Page` 类全部有清单结论；45/45 条操作与结果断言通过，其中 44 条为设备可达，10 条覆盖非 Page 控件/对话框/sheet；每条均记录入口、可见结果、返回层级与布局，高风险页面有截图，未发现 RenderFlex overflow。仅 `PromptSettingsPage` 在生产 `lib/` 无构造入口，明确标为 static-only |
| SEC-03 | 综合验证 PASS / API 37 设备 PARTIAL | debug-only Receiver 直接调用生产 `TavernPlatformView.messages.onConnect`，证明错误 session/扩展 ID 的拒绝分支合同；真实 Gecko 设备路径只直接证明跨源隔离、伪造 `postMessage` 无桥响应、顶层导航拒绝与合法宿主继续可用，未让错误 session 或第二扩展经 Gecko 到达 `onConnect` |
| SEC-07 | PASS | 使用真实社区样本“渐变带 · 自由回路” 1.7.1（上游 commit `796e706`）的 681857-byte 脚本和 96730-byte 前端卡，经生产 `createScriptDocument` / `bindTavernFrame` 与 fenced-HTML 路径运行；两个 realm 的凭据和任意 MCP accessor 均明确 `tavern_unsupported`，Provider/MCP 调用均为 0，同 PID 宿主继续可用并恢复原状态。此证据不声称覆盖脚本编辑器持久化 |
| SEC-08 | PASS | 在最新 debug DocumentsProvider、SEC-03 Receiver 和替代扩展均存在于源码后重新构建 release；编译 manifest 不可调试，包内 9 个 debug 类/authority/资源/资产标识零命中，仅含 arm64-v8a，SDK/target 37、16 KiB zipalign 与 APK 签名验证通过 |
| PER-02 | PASS | 设备上临时全局 AI_OUTPUT 正则把 `/KEVERA/g` 替换为 `{{incvar::per02_count}}`：完整流事件观察到计数 `[1,2]`，对应单增量清理一次与最终完整清理一次；Web→native 为 2 次 `prepare` + 1 次 `finish`，Provider 仅 1 个请求。原始公开结果仍为 `KEVERA_TEST_OK`，临时正则和会话变量已恢复 |
| PER-07 | PASS | 固定 HEAD、debug 夹具组合哈希、设备 APK 与 release APK；当前受影响的 GEN-07/APP-07/SEC-03/SEC-07/PER-02 均在当前 debug APK 上执行，SEC-08 对当前 release 执行；其余复用结果保留原候选身份，最终台账与候选映射可追溯 |

SEC-08 的 APK 虽然签名校验成功，但证书 DN 为 `C=US, O=Android, CN=Android Debug`。因此该用例只证明 release source-set 隔离、包结构与对齐，不把它描述为已具备分发签名，也不把未能安装到 x86_64 模拟器的 arm64 包描述为设备运行验收。

### 10.3 最终台账与门禁

第八轮 `cases/resume-20260914/subassertions.jsonl` 保留不变；本轮新台账位于 `cases/final-20260914/subassertions.jsonl`，只覆盖有新证据的 canonical 子断言：

| 粒度 | PASS | PARTIAL | FAIL | NOT_RUN | BLOCKED |
| --- | ---: | ---: | ---: | ---: | ---: |
| 父用例（90） | 42 | 0 | 1 | 47 | 0 |
| 子断言（286） | 132 | 0 | 3 | 151 | 0 |

最终门禁：`git diff --check`、`:app:compileDebugKotlin`、`flutter analyze --no-pub` 均通过；Tavern Node 回归 10 passed / 0 failed；APP-04/06 相关 Flutter 定向回归 11 passed / 0 failed；Rust `cargo test --lib` 为 588 passed / 0 failed / 8 ignored；arm64 release 构建成功。

本轮列出的七个 PARTIAL 已全部闭合，但完整 90 用例计划并非全绿：唯一父级 FAIL 仍为 GEO-05 的外部销毁同步 prompt 残留；另有 47 个父用例 / 151 个子断言未执行。API 37 x86_64 模拟器结果、arm64 包静态审计和单测均不能替代 HyperOS 4 / Android 17 真机验收。

## 11. 第十轮：SEC-03 前提修正与剩余 47 项双轴验收（2026-09-14）

本轮将“综合验证”和“设备覆盖”拆成独立状态。综合验证允许可靠的 Rust Core、Tavern Web、Flutter、包静态或设备证据共同闭合用例；它不暗示某台设备已执行。API 37 模拟器和 HyperOS 4 / Android 17 真机只记录对应设备上实际跑过的路径，Core/Node/Flutter 单测不会被提升为设备证据。这样既保留纯 Core 合同单测的价值，也不会用一个总 PASS 抹掉设备空白。

### 11.1 候选与 SEC-03 修正

| 身份 | 值 |
| --- | --- |
| 分支 / HEAD | `codex/builtin-tavern-helper` / `ddeb973df3d109b3c4c7d0432b99fe16649951e2` |
| 工作树产品差异 | 只删除三项 debug-only 合成 SEC-03 探针；`android/app/src/main`、Rust、Flutter 和 Tavern runtime 未改 |
| 当前 debug APK | 767433499 bytes / `00053ffad430ade944930f6e0797fd00a07188084c10a381a58aa67f45cd16c4` |
| 设备 APK | 与本地 debug APK SHA-256 完全一致；包内 `TavernSecurityProbe` / `tavern-bridge-probe` 零命中 |
| 设备边界 | `emulator-5554` / `codex_tavern_api37` / API 37 / x86_64 / 16 KiB page；未连接 HyperOS 真机 |

SEC-03 的 Receiver 用反射构造并注入了 Gecko 类型对象，但调用路径是测试代码直接执行生产回调，不是 Gecko 自己创建、校验、路由的连接。这仍是有价值的 Kotlin 分支合同证据，不能丢弃；但它不是设备身份路径证据。结合此前真实 Gecko 跨源 iframe、伪造 parent 消息、顶层导航拒绝、合法宿主正向对照和生产源码检查，SEC-03 的**综合验证保持 PASS**；API 37 **设备覆盖改为 PARTIAL**，明确缺口是错误 `GeckoSession` / 第二 `WebExtension` 没有经 Gecko 到达 `onConnect`；HyperOS 真机为 **NOT_RUN**。非代表性的 Receiver、替代扩展资产和 manifest 项已从工作树删除，并在移除后重新构建、安装和检查 APK。

### 11.2 原 47 个 NOT_RUN 的综合验证结果

没有为标签新造 runner 或测试框架。本轮先跑现有完整 owner-level 套件，再把每个 canonical 断言映射到可靠既有测试、历史设备证据或当前设备补测；无法闭合的部分保留原缺口。

| 状态 | 数量 | 用例 |
| --- | ---: | --- |
| PASS | 29 | `NAT-04/05/06/07/09/10`、`DAT-01..08`、`GEN-02/03/04/08/09/10/11/12`、`PRM-01/02/03/04/06/10`、`GEO-01` |
| PARTIAL | 9 | `PRM-07`：缺 Gecko 显示线程病理正则观测；`GEO-09`：缺计划中的连续替换/外部加载/同消息返回 trace；`GEO-11`：缺主题/对话框矩阵；`LIF-02`：缺未确认写入窗口杀进程；`LIF-03`：只有十轮且缺 meminfo；`LIF-04`：缺设备动作×阶段矩阵；`LIF-05`：缺 bootstrap 前断桥和 Gecko 子进程退出；`LIF-06`：缺独立 Activity 重建与任务/输入矩阵；`LIF-07`：只证明 App 进程恢复，缺模拟器 no-snapshot 冷启 provenance |
| NEEDS_CONTRACT | 2 | `PRM-05`：原生字段顺序兼容目标未定；`SEC-02`：未实现世界书/预设语义仍未定义 |
| NOT_RUN | 6 | `GEO-07/08/10`、`PER-03/04/05`，都需要实际 Android 交互、媒体或资源/性能观测 |
| BLOCKED | 1 | `PER-06`：有真实社区前端样本，但缺用户预设样本；不以合成 fixture 替代 |

29 个综合 PASS 中，Core/合同为主的项目保留其通过结论，但设备列仍为 NOT_RUN。新增或复用的 API 37 直接证据包括：

- `GEO-01`：飞行模式下内置宿主、脚本面板和消息 iframe 正常加载；Provider 网络失败可见，宿主进程存活。
- `GEO-09`（PARTIAL）：复用带原候选身份的真实社区完整 fenced-HTML 前端设备证据；计划中的连续消息替换、外部资源加载中替换和同消息返回 trace 未执行，也不声称支持半截 token 流式重建 HTML。
- `LIF-03`（PARTIAL）：复用带原候选身份的十轮隐藏/重进无实例累计证据；原计划要求二十轮及每五轮 meminfo，未满足。
- `LIF-05`（PARTIAL）：复用真实 Gecko Port 断连、Core 取消、显式放弃和同 PID 重进证据；不是 Dart 状态位注入，但未测 bootstrap 前断桥与真实 Gecko 子进程退出。
- `LIF-07`（PARTIAL）：当前 APK force-stop 后 PID 变化，SQLite 从磁盘恢复且 App 重启前后主库 SHA 一致；随后只发出一个 Provider 请求，脱敏账本存在 `Authorization` 头，返回 `KEVERA_TEST_OK` 并将 count 持久化为 2，数据库 `integrity_check=ok` 且非终结 generation 为 0。它没有证明模拟器以 `no-snapshot-load/no-snapshot-save` 冷启同一 userdata。

`GEO-11` 与 `LIF-06` 同样只取得 API 37 PARTIAL：前者验证 1.30 字号、横屏、Surface 无观察到黑屏及恢复，但没有主题/对话框矩阵；后者验证 Home、锁屏/解锁保持同 PID 和宿主状态，但没有把 Activity-only 重建冒充进程死亡。其余 40 项没有 case-specific API 37 执行，继续记 NOT_RUN。47 项在 HyperOS 4 / Android 17 真机上全部 NOT_RUN。

### 11.3 双轴汇总与验证

| 范围 / 口径 | PASS | PARTIAL | FAIL | NEEDS_CONTRACT | NOT_RUN | BLOCKED |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 本轮原 47 项：综合验证 | 29 | 9 | 0 | 2 | 6 | 1 |
| 本轮原 47 项：API 37 设备覆盖 | 1 | 6 | 0 | 0 | 40 | 0 |
| 本轮原 47 项：HyperOS 真机覆盖 | 0 | 0 | 0 | 0 | 47 | 0 |
| 全部 90 项：综合验证 | 71 | 9 | 1 | 2 | 6 | 1 |

全 90 项唯一 FAIL 仍为 `GEO-05`；本轮没有用综合 PASS 覆盖其设备缺陷，也没有把 `NEEDS_CONTRACT` 或缺样本改写成成功。逐项双轴台账为 `20260914T041927Z-ddeb973/cases/round-10/remaining-47-results.jsonl`，口径与汇总为 `coverage-v2.json`，SEC-03 修正为 `sec03-correction.json`。

验证结果：Rust `cargo test --lib` 为 588 passed / 0 failed / 8 ignored；Tavern Node 为 75 passed / 0 failed；Flutter 为 293 passed / all tests passed；`flutter analyze --no-pub` 无问题；移除 debug 探针后 x86_64 debug APK 构建、安装、设备 SHA 对照及包内探针标识检查通过。上述结果仍不替代 HyperOS 4 / Android 17 真机验收。

## 12. 第十一轮：并发交互、资源长会话与生命周期补齐（2026-09-14）

本轮只继续验收，不修改产品代码。受测分支/HEAD 为 `codex/builtin-tavern-helper` / `0f79795d42e279b71eb8596bcd9bba2ca1201238`，debug APK SHA-256 为 `00053ffad430ade944930f6e0797fd00a07188084c10a381a58aa67f45cd16c4`，设备仍为 `emulator-5554` / `codex_tavern_api37` / API 37 / x86_64。模拟器以 `-no-snapshot-load -no-snapshot-save` 启动；这些结果不等于 HyperOS 4 / Android 17 真机验收。

### 12.1 优先组结果

| 用例 | 综合状态 | API 37 直接结论或缺口 |
| --- | --- | --- |
| GEO-07 | PASS | 两个 iframe 交错提示：A 接受、B 重复点击/取消均只结算一次；并发文件点击只出现一个系统 picker，取消后 B 可独立选中真实文件，A 保持为空；Flutter Restore picker 与 Gecko 通道互不串线 |
| GEO-08 | PARTIAL | 中文文本经真实复制粘贴保持，ASCII 经 IME 输入，Gecko→Flutter→Gecko 焦点、嵌套滚动、键盘遮挡和文本保持通过；AVD 的 Gboard 没有中文 subtype，未执行直接中文组合输入 |
| GEO-10 | PARTIAL | 本地 WAV 的 `currentTime` 前进，缺失网络 URL 返回 `MediaError.code=4`，随后本地重播恢复且宿主存活；模拟器以 `-no-audio` 启动，未做可听输出验收 |
| PER-03 | PASS | 20 次同会话隐藏/重开加 10 次双会话交替，共 30 轮；主进程和宿主实例有界，PSS/RSS 采样在预热后下降且没有单调爬升 |
| PER-04 | PASS | 明确标注的 120 消息/128 世界书条目合成长会话完成搜索、滚动、1,000,000-byte/2,000-part 输出、critical memory factor 下取消、force-stop 恢复和一次正常生成；20 MB 探针只作为现有 10 MiB 边界观察，不计入通过路径 |
| PER-05 | PASS | held stream 期间 Gecko 输入、嵌套滚动、切面板与真实 Stop 均可用；约 2 秒得到 `generation_cancelled`，Provider 恰好一次，数据库完整；录屏和 Surface 清单单独保存，未把 Flutter `gfxinfo` 冒充 Gecko 帧指标 |
| LIF-02 | PASS | 单消息 6 MiB 与双消息各 4 MiB 的真实 `setMessages` 未确认窗口内杀进程；重启只恢复旧值，没有半写入、假成功或非终结 generation |
| LIF-03 | PASS | 隐藏面板有 checkpoint 请求/回执，离开聊天有且仅有一次 page flush，重进恢复三 frame；30 轮资源数据同时闭合反复重进要求 |
| LIF-04 | PASS | 五个关键配对区分了 output-hook、native generation、silence、面板隐藏、离开路由和 Home：页持有的输出在页面销毁时取消，原生 generation 可继续，隐藏/Home 可继续完成；每条 Provider 均为一次请求且最终 Core 无悬挂 |
| LIF-05 | PARTIAL | 真实 Gecko tab 子进程退出已验证主进程存活、活动输出取消、显式丢弃、新 tab 重建和一次恢复生成；三次更早断桥尝试仍进入“已启动 runtime”的保存失败路径，设备上没有直接命中 `lostBeforeStart` |
| LIF-06 | PASS | Home、锁屏/解锁保持同 PID/Activity 与临时 Gecko 输入；Developer Options 实际销毁 MainActivity 而进程存活，重建后持久数据恢复、临时 DOM 不恢复；另一次后台进程 kill 以新 PID 恢复聊天列表 |
| LIF-07 | PASS | 同一 userdata 的 no-snapshot 冷启动恢复磁盘与 keystore 凭据；一次脱敏 Provider 请求成功，live SQLite main/WAL/SHM 完整，`integrity_check=ok` 且非终结 generation 为 0 |
| PER-06 | BLOCKED | 仍缺用户提供的真实预设样本；本轮 PER-04 合成长会话和已有社区前端都不能替代该样本 |

LIF-04 的 `leave-during-web-preparation.json` 不计入通过证据：页面 gate 虽报告 reached，但离开后仍产生 Provider 请求并完成了一条 native generation，说明夹具没有真正阻断 dispatch。LIF-05 同样不以单测拔高设备结论：`test/tavern_bridge_barrier_test.dart` 证明 `lostBeforeStart` 状态合同，但三次设备尝试都没有观测到 Back 直接关闭，故父用例维持 PARTIAL。

LIF-06 期间删除一个原本不存在的 `development_settings_enabled` setting 后 adb 离线，但 QEMU 仍存活；现场随后通过优雅停止模拟器并以同一 userdata、no-snapshot 参数重启恢复，最终 `always_finish_activities=0`、`development_settings_enabled=0`。该环境事件保留在 verdict 中，不作为产品缺陷，也没有被隐藏。

### 12.2 台账与边界

逐项覆盖台账为 `/home/ss/kevera-tavern-acceptance-evidence/20260914T050139Z-0f79795/cases/round-11/remaining-47-results.jsonl`，汇总为同目录 `coverage-v3.json`。本轮证据索引共 126 个文件，位于 `/home/ss/kevera-tavern-acceptance-evidence/20260914T050139Z-0f79795/evidence-index.json`，SHA-256 为 `c613d23aea15b55740eede8c32d2bf9c1a634750fc561850941610cedc12f0ac`：

| 范围 / 口径 | PASS | PARTIAL | FAIL | NEEDS_CONTRACT | NOT_RUN | BLOCKED |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 本轮优先 13 项：综合验证 | 9 | 3 | 0 | 0 | 0 | 1 |
| 原 47 项：综合验证 | 38 | 6 | 0 | 2 | 0 | 1 |
| 原 47 项：API 37 设备覆盖 | 10 | 5 | 0 | 0 | 32 | 0 |
| 原 47 项：HyperOS 真机覆盖 | 0 | 0 | 0 | 0 | 47 | 0 |
| 全部 90 项：综合验证 | 80 | 6 | 1 | 2 | 0 | 1 |

全 90 项当前唯一 FAIL 仍是 `GEO-05`。六个 PARTIAL 为 `PRM-07`、`GEO-08/09/10/11`、`LIF-05`；两个 NEEDS_CONTRACT 为 `PRM-05`、`SEC-02`；唯一 BLOCKED 为 `PER-06`。综合口径已经没有 NOT_RUN，但大量 Core/合同通过项在 API 37 或 HyperOS 设备轴仍未执行，不能据此声称全设备矩阵通过。

本轮验证：`flutter test --no-pub test/tavern_bridge_barrier_test.dart` 为 1 passed / 0 failed；`flutter analyze --no-pub` 无问题。产品源码未修改，最终 `git diff --check` 和证据索引校验见本轮索引。

## 13. 第十二轮：中文组合输入、Web 准备退出与 1000 条历史资源边界（2026-09-14）

本轮只补用户指定的高真实使用风险空白，并继续既有连续 HTML 替换、主题／提示框和病理正则清单；没有增加产品兼容功能。受测分支/HEAD 为 `codex/builtin-tavern-helper` / `516341633b570da9552f81c39ea8897878f71021`，该 HEAD 相对产品源 `0f79795d42e279b71eb8596bcd9bba2ca1201238` 只有验收文档变化。设备仍安装 Round 11 已逐字节核对的 debug APK：767433499 bytes / `00053ffad430ade944930f6e0797fd00a07188084c10a381a58aa67f45cd16c4`。产品源码未修改，也没有安装本轮非确定性重建产物。

### 13.1 本轮结果

| 用例 | 综合状态 | API 37 直接结论或缺口 |
| --- | --- | --- |
| PRM-07 | FAIL | 在真实 Gecko 宿主执行 display 目标的 `/^PRM07(?:A\|AA)+$/`：34/36/38 个 `A` 分别耗时 330/826/2199 ms；38 时预先排入的 `setTimeout(0)` 同步延迟 2199 ms，直接证明显示事件循环被阻塞。无匹配输出保持、宿主存活、临时规则已删除，但按既有 oracle 必须判 FAIL |
| GEO-08 | PASS | 经 Gboard UI 选用简体中文拼音，真实触控输入 `nihao`；预编辑候选可见时 textarea DOM 值仍为空，点选后精确提交 `你好`，选择区为 2/2。闭合 API 37 中文组合输入，不替代 HyperOS 真机 IME 验收 |
| GEO-09 | PASS | 同一消息连续 `v1 → v2 → v3 → v1-return`；v1 外部慢图仍 pending 时替换成功，旧 frame 断连并触发 pagehide，返回 v1 后真实触控按钮得到 `clicked-touch`，原消息逐字恢复。不声称支持半截 token 的 HTML 流式重建 |
| GEO-11 | PASS | App 明／暗主题下，confirm 取消均为 `false`、prompt 取消均为 `null`、select 取消均保留 `keep`；宿主恢复 ready 且无黑面残留。暗色 App 下 Web `prefers-color-scheme` 仍为 light 只记录观察，不新增主题兼容要求 |
| LIF-04 | PASS | 在 Core 已创建 generation、Provider 尚未 dispatch 时，用真实 `world_info_activated` 异步 listener 阻塞 Web prompt receipt；隐藏面板保持 pending 且 Provider 为 0，离开聊天后 Core 变为 `cancelled/Cancelled/generation_cancelled`，非终结 generation 为 0、数据库完整、无迟到 Provider 请求 |
| LIF-05 | PARTIAL | 1000 条／约 4.1 MB 历史下多次真实杀 Gecko tab 进程，所有有效尝试都已进入 runtime-started-lost 分支；约 42–69 ms 的定时杀进程也未可靠命中 Port 已连接而首个 bootstrap request 尚未发出的窗口，因此仍不声称命中 `lostBeforeStart`，单测不拔高为设备证据 |
| PER-04 | PARTIAL | 通过公开 Helper API 建立精确 1000 条／约 4.1 MB 历史；受支持的 4 GiB／2核对照可反复打开，宿主 count=1000，App TOTAL PSS/RSS 为 446521/612916 KiB。QEMU 强制真 2 GiB 后 guest 为 2014376 KiB／2核，但 API 37 Play image 的 4 GiB 最低要求被绕过后出现全系统 LMK 风暴，Kevera 前台主进程多次 LOW_MEMORY，69.647 s 内未进入 shell；这是实测失败现象，但不能归因为 Kevera 的有效性能基准，故组合轴不判 PASS |

`PRM-07` 的 FAIL 没有通过兼容 fallback 或产品修复掩盖。`LIF-04` 的新证据替代 Round 11 被明确排除的 `GENERATION_AFTER_COMMANDS` 假 gate：这次阻塞点确实位于 Core generation 已创建、Web 历史／世界书准备未完成、Provider 请求尚未发出之间。

### 13.2 当前台账与未闭合项

| 范围 / 口径 | PASS | PARTIAL | FAIL | NEEDS_CONTRACT | NOT_RUN | BLOCKED |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 全部 90 项：综合验证 | 82 | 3 | 2 | 2 | 0 | 1 |

三个 PARTIAL 为 `GEO-10`（模拟器无可听输出验收）、`LIF-05`（设备路径仍未直接命中 `lostBeforeStart`）和 `PER-04`（缺可作为有效 API 37 运行环境的真 2 GiB／2核／1000 条组合结果）。两个 FAIL 为既有 `GEO-05` 与本轮实测 `PRM-07`；两个 NEEDS_CONTRACT 仍为 `PRM-05`、`SEC-02`；`PER-06` 继续因缺用户真实预设样本而 BLOCKED。HyperOS 4 / Android 17 物理设备轴没有新增证据，不能用 API 37 模拟器结果替代。

### 13.3 证据与环境恢复

本轮证据位于 `/home/ss/kevera-tavern-acceptance-evidence/20260914T080938Z-5163416/`，索引共 98 个文件；`evidence-index.json` SHA-256 为 `78df8ece20b5f58dc1a893f5857b8516bee6e6047c13d190d3c148eff12d4f73`，上轮索引 SHA-256 为 `c613d23aea15b55740eede8c32d2bf9c1a634750fc561850941610cedc12f0ac`。所有 verdict JSON 均通过 `jq empty`，索引内容与哈希重新核对。

2 GiB 观测期间临时禁用的八个非必要 Google package 均已重新启用，模拟器已移除 QEMU 内存覆盖并按原配置重启。专用验收 AVD 保留明确标注的 1000 条合成消息，未混入真实用户内容。本轮没有修改产品源码、没有新增依赖，也没有引入新的产品兼容路径。

## 14. 连续验收收尾汇总（2026-09-15）

本次以 `c09717e` 冻结原 90 个用例、286 个子断言，范围记录在新证据目录的 `scope-freeze.md`。产品修复提交为 `4484617e55cdb439f0f870a54512cc967b180052`；工作在独立的 `krrrrrr-tavern-acceptance` worktree，主工作树的 main 保持 `0f7246f`，未合并主线。最终证据目录：`/home/ss/kevera-tavern-acceptance-evidence/20260914T093423Z-c09717e-final/`。

### 14.1 实际修复和复测

- PRM-07：共享正则执行入口在求值前拒绝嵌套重复、重复的字面量前缀歧义分支；公开启用/保存入口在改变投影或持久化之前做同一校验。渲染先求值再清空当前 panel。已触发的 Gecko 2199 ms 阻塞仍保留为历史 FAIL。最终 APK 上危险规则在 1 ms 内明确拒绝，定时器延迟 1 ms，原 3 个 iframe 身份保持连接，规则未保存，随后正常格式化和生成成功。该检查针对已确认的危险形状，不保证任意 JS 正则都有执行时间上限；Core 仍保留独立的 QuickJS 中断预算。
- SEC-03：通过生产 `invalidatePort` 清空真实已连接端口，再分别以其他字段合法的错误 session、错误扩展 ID 和合法身份调用生产 `onConnect`。两项负向均 disconnect 且 port 为空，合法对照安装 delegate。生产保护条件未改。原探针仅保留“第二连接拒绝”的结论。参数为调试夹具构造的 Gecko 对象，综合身份合同通过；错误身份经 Gecko 自身路由的设备覆盖仍为 PARTIAL。临时 Receiver/扩展在最终候选前已删除。首次夹具 NPE 和断连 runtime 误复用均保留。
- LIF-04：复核 Round 12 数据库和闩锁现场，固化顺序为 Core generating → `world_info_activated` 未释放 → Provider 0 → 隐藏面板仍 0 → 离开聊天 → Core cancelled → Provider 仍 0。Round 11 的准备阶段尝试只说明未证明闩锁控制了 dispatch，不能仅凭迟到请求判断夹具错误；该尝试不作为通过依据。
- GEO-10：原计划的本地播放状态、时间推进和媒体失败后恢复均已有直接证据，综合改为 PASS；可听输出保留单独 NOT_RUN。
- PER-04：保留原 120 条负载，并核实精确 1000 条历史的真实 2 GiB/2 核尝试。guest 为 2014376 KiB、CPU 0–1，发生全系统 LMK，69.647 秒未进入可用 shell。锁定 API 37 Play 镜像最低要求为 4 GiB，故该组合未通过。最终 APK 在支持的 4 GiB/2 核对照重新打开 1000 条历史，宿主正常，TOTAL PSS/RSS 为 446229/652100 KiB。

### 14.2 最终验证与候选身份

产品修改完成后执行一次门禁：Rust fmt、严格 Clippy、588 passed / 0 failed / 8 ignored；Tavern Web 75/75；Flutter analyze 无问题、293 tests passed（含本地化硬编码合同）；gen-l10n 无生成差异；Android debug 编译及单测通过。release 的 17 个 ELF 库 LOAD 对齐均至少 16 KiB，ZIP 对齐和签名验证通过，包内 runtime/host 与源码一致，debug 类、authority 和替代扩展标识零命中。

最终 API 37 端到端冒烟通过真实触控现有 Generate and save：一次真实 HTTP Provider 请求返回 `KEVERA_TEST_OK`，计数 0→1；强停重启后计数仍为 1、1000 条历史恢复、宿主无错误。Provider 为确定性本地夹具。

| 产物 | 字节数 | SHA-256 |
| --- | ---: | --- |
| debug / 设备 base.apk | 788296939 | `7e9d120218378891e13bd6bf39efce919d25af468a3e71e386f18065902401d2` |
| arm64 release | 243873285 | `a5a86f14e80f1252eff95718378a6a5fc155f6451e7f544f90f8da1da958fd31` |

APK 路径为该 worktree 的 `build/app/outputs/flutter-apk/`。release 沿用 Android Debug 证书，尚未在 arm64/HyperOS 真机安装。旧候选证据保留原 source/APK 身份，未重标为最终 APK 重跑。

### 14.3 全量结论与剩余边界

统一 `subassertions.jsonl` 保留原 90/286 清单和历史记录，综合口径为 **83 PASS / 3 PARTIAL / 1 FAIL / 2 NEEDS_CONTRACT / 1 BLOCKED**。子断言为 277 PASS / 2 PARTIAL / 3 FAIL / 3 NEEDS_CONTRACT / 1 BLOCKED。继承的 Core/Node/Flutter 合同证据仍只算综合验证，API 37 未逐项执行的项目保持设备轴 NOT_RUN；全 90 项均没有 HyperOS 真机证据。

| 未闭合项 | 结论及影响 |
| --- | --- |
| GEO-05 | FAIL：调试器销毁同步 confirm 的 iframe 时，GeckoView 155 未发 Prompt:Dismiss，旧原生提示残留；正常视图退出的 release 路径另有通过证据。 |
| LIF-05 | PARTIAL：真实已启动 Gecko 子进程死亡、取消、显式放弃和恢复通过；14 次早期尝试仍未直接命中 lostBeforeStart 窗口，保持缺口。 |
| PER-04 | PARTIAL：2 GiB/2 核/1000 条组合未通过；4 GiB 对照不能替代。 |
| PRM-05、SEC-02 | NEEDS_CONTRACT：字段顺序和未支持世界书/预设语义缺权威兼容契约。 |
| PER-06 | BLOCKED：缺用户真实预设；真实社区前端与合成夹具分别保留。 |
| PER-07 | PARTIAL：候选归档 PASS，全量验收 NOT_MET；哈希齐全不能关闭以上缺口。 |

结论：**可在已验证边界内自用试运行，原全量验收要求尚未满足。** 用户真实预设、HyperOS 真机、未定契约、低内存组合和 GEO-05 限制均已具体记录；不会以通过的单测、静态包检查或 API 37 冒烟替代这些结果。

## 15. 正则量词漏判修复与交付冻结（2026-09-15）

本轮只修正 `tavern/upstream/st/regex.js` 的开放上界量词漏判并冻结交付，未开启新的验收轮次，因此没有新增模拟器证据，`tavern_emulator_evidence_index.json` 未改动（该索引按模拟器验收轮次记录，本轮无对应 run）。

### 15.1 根因与修复

`repeatedAt()` 原用 `/^\{(\d+)(?:,(\d*)?)?\}/` 解析量词上界。内层的可选包裹 `(\d*)?` 让捕获组以“未参与”的方式匹配成功，`{1,}`／`{0,}` 的 `match[2]` 因此为 `undefined`，函数退化为按 `Number(match[1])` 的固定次数处理：`{1,}` 得到 1、`{0,}` 得到 0，均不满足 `> 1`，于是返回 false。

影响不是少识别一个形状，而是防护在这类形状上整体失效：`assertWebRegexSafe` 的嵌套重复与前缀歧义分支只在 `repeatedAt()` 为真时才求值，所以 `(a+){1,}`、`(a+){0,}`、`(a*){1,}`、`(a*){0,}`、`(?:A|AA){1,}`、`(?:A|AA){0,}` 在修复前全部放行。

修复为 `/^\{(\d+)(?:,(\d*))?\}/`，去掉内层可选包裹，使 `{1,}`／`{0,}` 的 `match[2]` 为空串并走既有 `Infinity` 分支。防护结构、拒绝范围、错误码与调用点均未改动，未引入新的正则安全框架或执行预算机制。

### 15.2 针对性回归

`test/tavern_regex_test.mjs` 新增 3 个用例（该文件共 6 个）：

- 开放上界与 `+`／`*` 一致：6 个危险形状全部拒绝；`(a+)+`、`(a+)*`、`(a*)+`、`(?:A|AA)+`、`(?:A|AA)*` 作为既有对照；`a{2}`、`a{1,3}`、`a{1,}`、`(ab){2}`、`(ab){1,}`、`(?:cat|dog){2}`、`(?:cat|dog){1,3}`、`(?:cat|dog){1,}`、`a{,3}`、`^(?:A|AA)$` 保持可用。
- 执行前检查：公开显示入口对 6 个形状抛 `tavern_unsafe_regex`。输入使用短串（`aaa`、`catdog`），未构造长病理字符串；防护在求值前抛错，此处不抛即等于防护未生效。
- 公开保存/启用入口：`replaceTavernRegexes` 拒绝 6 个形状后，写入数为 0、投影仍为 `/a/g`、显示入口仍返回安全结果，同入口随后仍接受并持久化 `a{1,}`；`setRuleEnabled`／`setEnabled` 对已存危险规则拒绝重新启用，`writes` 与 store 均不变，降级（禁用）保持为允许路径。

双向确认过该回归不是恒真断言：把源码临时改回旧模式后，两个源码级用例失败而两个打包件用例通过；在重建 `runtime.js` 之前则相反，两个打包件用例失败而源码级用例通过。

### 15.3 产物一致性与验证

- `tavern/build.mjs` 连续两次重建 `runtime.js` 得到相同 SHA-256，产出可复现；`tavern-host` 资源中只有 `runtime.js` 变动，源码与打包件的差异就是这一行模式替换（esbuild 会剥离行注释，因此注释不出现在打包件中）。
- APK 内 `assets/tavern-host/runtime.js` 与源码构建产物逐字节一致；`tavern-host` 全部 24 个资源均与源码匹配。
- 直接从 APK 解出的 `runtime.js` 复跑入口验证：6/6 拒绝、持久化写入 0、投影保持 `/a/g`、安全规则仍正常格式化。

只运行正则相关及直接加载该产物的 Tavern 回归（`test/tavern_regex_test.mjs`、`tavern_runtime_test.mjs`、`tavern_macros_test.mjs`、`tavern_input_test.mjs`、`tavern_worldbook_test.mjs`）：**76 passed / 0 failed**。未重跑 90 项验收、Rust 全套与 Flutter 全套。

### 15.4 交付身份

构建沿用既有配置 `flutter build apk --release --target-platform android-arm64 --split-per-abi`；签名仍为本机 Android Debug 证书（V2，`CN=Android Debug`，证书 SHA-256 `1e840e79164a3b2603818e39df7cb01f9c1066b99d04ca0fc9b68f9f6290e608`），未更改签名配置，未升级依赖（`pubspec.lock`、`pubspec.yaml`、`tavern/package-lock.json`、`tavern/package.json`、`android/app/build.gradle` 均无差异）。

| 产物 | 路径 | 字节数 | SHA-256 |
| --- | --- | ---: | --- |
| arm64 release | `build/app/outputs/flutter-apk/app-arm64-v8a-release.apk` | 243873285 | `4b04ecf31a83d48ce4a3b9487b5def8f942885828a251db28ed2d1c9087d5689` |
| 包内 runtime.js | `assets/tavern-host/runtime.js` | 1190977 | `02d3bce8df5fb779d3efb19814dfc29f28c4b24a67ca76ccefad6150ce78bae3` |

本节产物身份用于本次交付，替代 14.2 的候选身份；14.2 的验收结论及其旧候选哈希保留为历史记录，未重标重跑。

### 15.5 保持不变的范围与已知限制

原有未闭合项与设备轴状态不变：`GEO-05` FAIL、`LIF-05` PARTIAL、`PER-04` PARTIAL、`PRM-05`／`SEC-02` NEEDS_CONTRACT、`PER-06` BLOCKED、`PER-07` PARTIAL；HyperOS 4 / Android 17 真机仍无证据，本 arm64 release 仍未在真机安装验证。

本轮未关闭的相邻限制（与本次修复无关，也未扩展）：`literalAlternatives` 只检查被量化组自身的字面分支，更深一层的歧义分支（例如 `(?:(?:A|AA))+`）在 `+`、`*`、`{n,}`、`{n}` 下仍一律放行。该行为在修复前后完全一致；要拦住它需要扩展防护结构，而不是修正量词解析，因此本次未纳入拒绝范围。

结论：**本次只修正量词漏判并冻结候选，不改变第 14 节的全量验收结论。** 后续转入有备份的自用试运行，由真实使用问题驱动修复。
