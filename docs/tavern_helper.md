# 内置酒馆助手：源码核对、实施方案与兼容清单

## 基线与当前状态

核对日期：2026-09-08。KeveraNext 起点 `355ed6fb984ab76fc047b4a8867abde5770945cb`，起点工作树干净；实现分支 `codex/builtin-tavern-helper`。本文区分计划与已验证实现，不把 API 名称存在或静态检查通过当作脚本兼容。

上游 [JS-Slash-Runner](https://github.com/N0VI028/JS-Slash-Runner/tree/8e0f4324e7d051025a333831411f03bd3145fac8) 为 **4.9.5**，文档仓库 revision `4daefdb9ffe396084ca27f31e2f6c23ba9e90820`。本地只读源码位于 `/home/ss/.cache/kevera-tavern-upstream/js-slash-runner`。复用代码须记录上游 revision、保留其 `LICENSE`（AFPL v9），并标明修改文件、日期和用途；不把它误标为 MIT。APK 分发时须包含依赖许可及对应源码获取方式。

当前已完成源码依赖核对、内置 Gecko、同步变量、脚本树、MVU 宿主设置持久化和真实面板挂载入口、已有 swipe 变量初始化、消息读取/更新/末尾创建、独立生成、显示正则、共享输入宏/正则、默认 raw 字段、历史槽位和深度备注、助手纯文本生成前钩子，以及命名世界书的读写、绑定、raw/Kevera 原生预设常驻/选择激活、depth/role 注入子集，和**原生（非助手）生成的世界书激活**（before/after 与 depth 组，含导入预设自己的 `worldInfoBefore/After` 槽位）。Android API 37 模拟器中，合成前端已完成读取变量→按钮生成→更新原消息/变量→强停重启恢复；用户预设内未改写播放器已验证渲染和控件。未修改的公开社区卡“诸天红线管理局”已实际导入、渲染并用原生触摸完成生成剧本、写聊天变量、重启恢复的子路径；该操作本身不写聊天消息。该卡的两轮故事流式生成、停止和重启恢复也已验证，其绑定世界书（63 条启用）的原生生成已在模拟器上以确定性 fixture 与真实 Provider 各跑通一次；完整预设/其他宿主 API 仍未完成，不能视为完整移植。HyperOS 4 / Android 17 真机验收未进行。

## 用户样本的真实身份

普通聊天在当前绑定存在已启用的消息显示正则时，使用会话已有的 Gecko 页面显示消息；顶栏和输入区仍由 Flutter 提供，Helper 菜单切换同一实例的管理面板。显示结果复用原有 global → preset → character 正则执行，随后将 Markdown、裸 HTML/CSS 片段和围栏中的完整 HTML 文档按原顺序渲染；完整文档不依赖围栏的语言标记。显示投影不写回 Rust 消息，不改变后续上下文或将正文草稿重分类为 TaggedDraft。原始消息、附件、原生 reasoning、swipe 和消息操作通过消息详情中的原生组件访问。生成中的 HTML 等终态再渲染，避免执行不完整模板；期间仍可在消息详情查看原生流式输出。角色/预设正则作用域仍需在 Helper 面板显式启用。依赖 ST 输入框 DOM 的前端按钮不因 HTML 显示接通而自动获得输入能力。

追加阶段已补齐 `createChatMessages` 默认末尾追加路径，消息及显式楼层变量在同一 Rust 事务中写入现有 transcript，Web 只合并新增 UUID 的投影。支持 user/assistant/system 纯文本和 data；自定义 name/extra、隐藏及中间插入尚未实现时明确拒绝。创建不启动生成、不创建另一套聊天记录。并发写入、事务回滚、关闭重开和 APK 合成按钮闭环已验证，详见文末；仍未替代真实卡的消息闭环验收。

用户提供 `/home/ss/下载/双人成行v10.0—青云上 (1).json`，1,266,453 bytes，SHA-256 `fe944fb4bd860e01f333a94c1d38d91e92a5891b6ce0fa434cfddfad726fb856`。

它是 **Chat Completion 预设包，不是 CCv2/v3 角色卡**：没有 `spec/data/first_mes/character_book`；包含 250 个 prompts、character_id=100001 的 250 项 prompt_order、41 条 `extensions.regex_scripts`、`extensions.tavern_helper.scripts/variables`，以及 `SPreset.ChatSquash/RegexBinding/MacroNest/ToolBindings`。用户文件只读、不复制进 Git，不执行其中的指令文本。

已启用脚本“双人成行悬浮窗”（id `2b03e75e-3986-4a49-ae1e-61a3ea0261b0`）约 222 KB，使用全局变量保存位置和配置，但核心控制依赖 `parent.document` 中真实的 `#completion_prompt_manager_list`、`#regex_container`、`#tavern_helper`、`.prompt-manager-toggle-action`，通过 DOM 点击修改 ST 设置。这不是只调用助手公开 API 的前端卡，不能声称在 Flutter 上原样运行。

正则包含 JS lookbehind（包括变长 lookbehind），不能直接改用 Rust `regex` 冒充 ECMAScript 行为。启用的选项栏含 slash 调用；启用的播放器含真实 HTML/JS。禁用的“对话-渲染 v7.1”访问 `SillyTavern.getContext`、原始 chat、事件和其他宿主接口，导入时保持禁用，不能因移植自动启用。提示词还依赖 `setvar/getvar/addvar/random/trim/lastusermessage/user/personality/scenario` 和嵌套宏；助手对象变量与 ST 宏变量不能未经核对混为一张表。

此包用于真实预设、正则、脚本导入与 DOM 限制验收；它自身不包含“getVariables → generate → setChatMessages”的完整卡闭环。闭环需另外使用可追溯的真实前端卡，并以小型定向用例验证并发/重启，不以自制示例替代真实卡验收。

## 上游真实宿主依赖

源码扫描发现 **78 个源文件直接导入 25 个 ST 模块路径**（不含传递依赖）。`@sillytavern/script` 被 56 个文件导入，utils 23、openai 12、extensions 10、world-info 8、power-user 7、char-data 5。其余涉及 PromptManager、authors-note、personas、preset-manager、popup、macros、i18n、regex/engine、slash parser/types、sse-stream、tokenizers、user、RossAscends-mods。

关键调用链与必须替换的位置：

| 上游源码 | 实际行为与 Kevera 缺口 |
| --- | --- |
| `src/function/variables.ts` | getVariables 同步深拷贝；replaceVariables 同步更新父 realm，ST 保存为 debounced；message 变量属于 swipe。getAllVariables 有明确覆盖顺序。不能全部改成 Promise。 |
| `src/function/generate/index.ts` | generate 使用当前/指定预设，generateRaw 使用 order；user_input 是一次性输入，不自动插入 chat；独立 generation_id、AbortController、should_silence。 |
| `src/function/generate/{dataProcessor,generate,generateRaw,inputProcessor,responseGenerator}.ts` | 依赖 ST 提示词组装、世界书、正则、宏、预算、HTTP/SSE、工具结果。替换为 Rust 请求准备和 Provider，不搬 ST 网络层。 |
| `src/function/chat_message.ts` | 同步查询、异步修改、数字楼层/负索引/范围、swipe/data/extra/is_hidden；修改不等于 Kevera 现有“编辑用户消息并截断后续”。 |
| `src/function/event.ts` | 父 realm 事件源、监听器顺序、once/first/last、iframe pagehide 清理；部分事件携带可变参数。不能用无序 broadcast 冒充。 |
| `src/{type/scripts,store/settings/*,panel/script/*}` | Script/Folder 数据结构、全局/预设/角色脚本、按钮、启停、导入导出、编辑器可复用；保存、目标查找、UI 挂载改接适配层。 |
| `src/{panel/render/*,iframe/*}` | 真实 iframe，父级共享 lodash/TavernHelper/z/YAML 等；高度/viewport、srcdoc/blob、pagehide 生命周期；只给窗口内消息挂 iframe，其余保留高度占位，测量与跟随滚动按帧合并。默认资源引用 ST 路径/CDN，内置基础资源必须重打包。 |
| `src/function/{worldbook,lorebook,lorebook_entry,tavern_regex,macro_like,inject}.ts` | 数据 CRUD 不是全部语义；激活、深度、预算、递归、prompt/display 分流须进入实际生成和渲染流程。 |
| `src/function/extension.ts`, `panel/info/update.ts`, `panel/info/Update.vue` | 通用插件安装/更新/重装/卸载和助手在线更新：从产品构建及导出 API 中移除。 |
| `src/tauritavern_chat_surface.ts` | 上游已有托管渲染接入，但依赖 TauriTavern chatSurface 且拒绝 streaming render；不能直接作为 Kevera 适配，也不能复制 TauriTavern 宿主。 |

Kevera **起点主线**能力：`rust/src/card/*`、`storage/prompt_library.rs` 已保留角色卡原始 JSON；`prompt/mod.rs` 已有纯 Rust PromptAssembler、布局/深度/角色/预算；`generation.rs`、`generation/session.rs` 已拥有 Provider、取消、工具循环、终态持久化；`storage/message.rs` 有 canonical transcript 和真实 swipe variants；FRB 是现有薄桥。起点**没有 ST 预设导入、助手脚本运行环境、助手变量域、可执行世界书、ST 宏解释器或 ST 正则流水线**。Flutter 的 `KeMarkdown` 是原生 Markdown widget，无法运行 HTML/JS。

核对发现已有本地提交 `1bec1366130d96248ad7dc70843fd13373163a2d` 实现预设互操作，但不是本次起点 HEAD 的祖先。本阶段复用其 Rust 源码差异（未 cherry-pick 或创建提交），补入 `preset/*`、`api/interop.rs`、`prompt/interop_runtime.rs` 及相关 owner 调用点；FRB 从合并后的源码重新生成。它提供原始预设 JSON 保留、prompt_order、marker、trigger、采样选择和基础宏，**不提供 setvar/getvar/addvar 或可执行扩展**；未支持宏仍保留字面量并在导入预览警告，助手生成前还需执行严格兼容检查。

用户样本的实际 Rust 导入→关闭 Storage→重新打开→导出已运行：250 条提示词原有字段、prompt_order、整个 extensions（含脚本/正则/SPreset）保留；导出可能补充缺省字段，因此不宣称 byte-for-byte JSON 等同。样本测试从环境变量 `KEVERA_TAVERN_PRESET` 读取本地文件，不在仓库放置用户内容，断言失败只报告字段路径。

## APK 自带浏览器内核

采用 Mozilla 官方 stable **`org.mozilla.geckoview:geckoview:155.0.20260903215306`**，固定版本而非 `+`。2026-09-08 直接读取[官方 Maven metadata](https://maven.mozilla.org/maven2/org/mozilla/geckoview/geckoview/maven-metadata.xml) 得到 release/latest 均为该版本，lastUpdated `20260904135215`；[对应 POM](https://maven.mozilla.org/maven2/org/mozilla/geckoview/geckoview/155.0.20260903215306/geckoview-155.0.20260903215306.pom) 标明 MPL-2.0、Mozilla release 源码 revision `5fdfd0092780e85643e2cddc0e1b590c8b9ef860`。需要实测项目 Gradle/Kotlin 依赖解析，不能把 POM 可下载当成构建成功。

实际下载 AAR 为 241,244,587 bytes，SHA-256 `9bf3719cdf0c23d07a9d8de58446555aabe09c327df5bd5391648e2ff8221565`；已检查 `jni/arm64-v8a/libxul.so` 等 13 个 native libraries。`./gradlew :app:dependencies --configuration debugRuntimeClasspath` 已成功解析该固定版本。最终 APK 与运行验证另记。

GeckoView AAR 在 APK 内携带 Gecko 原生库，Kotlin 使用一个进程级 GeckoRuntime；基础资源与固定的内部消息桥随 APK 分发，不需要用户安装 Firefox。Mozilla [嵌入指南](https://firefox-source-docs.mozilla.org/mobile/android/geckoview/consumer/geckoview-quick-start.html)与[消息桥指南](https://firefox-source-docs.mozilla.org/mobile/android/geckoview/consumer/web-extensions.html)提供官方 API。内部 WebExtension 仅是固定桥接资源，无安装管理 UI、任意扩展载入或更新入口。注意 [`resource://` 不属于 content-script match pattern 支持的 scheme](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Match_patterns)：固定桥从 APK 注册，Web 宿主资源复制到应用私有专用目录，以 `file://` 加载；只为确切顶层 URL/session 接受 native messaging。该路径已在 API 37 模拟器验证双向桥接，仍需 HyperOS 真机验证。

Gecko 155 的实际额外限制：`extensions.webextensions.fileSchemeAccess.requireOptIn` 默认为 true，即使 content-script 匹配且具备 file host permission，仍不注入。实际调试读取的 policy 为 `fileSchemeAllowed=false`；155 AAR 的 GeckoView 公共 API 无对应 grant 方法。固定 APK 配置 `tavern-gecko.yaml` 通过官方 `GeckoRuntimeSettings.Builder.configFilePath` 将此 pref 设为 false，使用仍须声明 file host permission 的既有授权模型。这是一项明确的嵌入端配置差异，**不是 Gecko 默认配置即可直接运行**。该 runtime 只安装唯一固定 APK 桥，content-script 匹配限制到宿主页，native 再校验精确 URL、session、top-level 和 extension id；不得增加任意扩展安装入口。后续 GeckoView 提供按扩展 file grant 时应替换此配置。参见 [Mozilla file scheme 授权实现](https://github.com/mozilla-firefox/firefox/blob/main/toolkit/components/extensions/WebExtensionPolicy.cpp) 和 [GeckoRuntimeSettings 配置 API](https://mozilla.github.io/geckoview/javadoc/mozilla-central/org/mozilla/geckoview/GeckoRuntimeSettings.Builder.html)。桥资源改变时递增 manifest version；`ensureBuiltIn` 不重装相同版本。

系统 `android.webkit.WebView` 从设备 WebView provider 加载引擎，参见 [Chromium 架构](https://chromium.googlesource.com/chromium/src/+/HEAD/android_webview/docs/architecture.md)，不满足“APK 自带内核”；换一个 Flutter WebView 插件也不满足。自行维护 Chromium Android 嵌入构建增加不必要成本，不作为首选。

验收须检查最终 arm64 APK 的 Gecko native libraries、merged manifest 子进程配置，验证离线基础资源、真实 JS/iframe/native messaging、键盘/返回/resize/生命周期。Gecko 多进程是浏览器自身隔离机制，不是业务 sidecar。网络与聊天数据仍通过 Rust Core，无 localhost HTTP/WS backend。

## 最小实施方案

1. **持久化与会话投影**：在现有 Rust Storage 添加助手变量/脚本所需元数据；使用现有 message UUID/swipe，不建立第二张聊天表。数字楼层只是当前投影，命令携带固定 conversation/message 身份和 revision。原子批次避免消息文本更新成功、同批变量失败。重启重新读取 SQLite。
2. **一个 Web 宿主、真实 iframe**：同一 GeckoSession 内运行助手面板、脚本与当前卡 iframe，共享一个父 realm。Flutter 保留列表/导航/输入；首个版本以消息内入口打开真实助手面板，后续按设备证据决定内联平台视图布局。不能为每个气泡创建独立变量镜像。
3. **集中 Kevera 适配层**：上游纯 JS 工具、脚本树、iframe 包装、Vue 编辑面板按依赖选取复用；所有 ST 业务与 DOM 依赖集中改接适配层。未实现 API/选项显式报 `tavern_unsupported`，并列出具体能力；不返回空对象、假成功或自动转普通发送。
4. **助手独立生成**：Rust generation 模块创建明确助手任务，复用当前 Provider 配置、canonical request、预算和取消原语；生成结果不自动追加消息。由脚本显式调用消息 API 落到原有 transcript。保持指定预设/raw order、临时输入、覆盖、事件及停止语义，先实现闭环真实使用的参数；其余参数拒绝并记录清单。
5. **按真实输入补齐依赖**：先补同步变量、消息更新、事件、脚本树、真实样本使用的正则/宏，再补激活世界书；不是创建通用扩展系统。JS 正则执行应使用真正 ECMAScript 引擎，Rust 决定规则、顺序、来源和目的；若需浏览器提供纯正则计算，结果必须绑定输入 revision，Rust 校验后继续 PromptAssembler，不能让 Web 自行组装 Provider 请求。

### 同步与持久化契约

同步变量 API 使用 Rust 初始化的单一 Web 会话投影：同一 JS turn 中写后读立即可见，其他同源 iframe 读取同一对象，get 返回深拷贝。投影不拥有 SQLite、Provider 或 canonical message。它不是 Flutter 的第二套业务状态。

同步 setter 返回并不承诺已经 fsync——上游本来使用 debounced 保存。修改按序排队交给 Rust，后续生成/消息操作/正常关闭等待前序提交，数据库确认后才发对应持久化完成事件；失败可见并阻止后续依赖操作。顶层宿主页面由原生路由持有，脚本触发的顶层跳转/重载明确阻止并显示不支持，不能绕过 flush 丢弃队列；iframe 内部重载不重建父变量投影。正常关闭等待 flush；异常进程被杀只保证已确认的事务恢复，不能承诺恢复尚未送达 native 的 JS 内存。恢复旧备份、切会话、切 swipe 后失效旧 runtime epoch，拒绝迟到写入。

无界任务、每个 iframe 独立异步变量缓存、先发成功事件再写库都不采用。异步 updater 依上游调用完成顺序处理，不能把它误宣称为跨 await 的原子 increment。

### 生成、停止和事件契约

`generate()` 使用预设；`generateRaw()` 按 raw order；两者只返回模型输出，不能调用普通 `sendMessage`。generation_id 标识一次任务，重复活动 id 拒绝。准备阶段不修改已绑定角色/预设；输入正则、宏、世界书和注入在 Rust 管理的请求准备阶段完成。

上游 `GENERATION_AFTER_COMMANDS` → `GENERATE_AFTER_DATA` → `js_generation_started` → full/incremental 流事件 → `js_generation_before_end` → `js_generation_ended` 的发出位置须逐项核对。核对上游后，必须保留实际 dispatch 时序：ST `emit` 逐个 await 监听器，但助手在触发 before_end 时没有 await；非流式只有第一个同步监听器的即时修改能影响返回值，不能承诺等待所有异步监听器。上游流式路径用临时 `{message}` 发事件且没有读回该对象，行为不同。取消后不发成功终态、不隐式创建消息；流结束缺少终态报协议错误。should_silence 决定停止按钮绑定，不决定是否保存消息。

事件参数中的 ST wire request 可变对象与 Rust canonical request 有真实边界差异；不伪造完整 OpenAI DTO。此类底层 hooks 在具备明确映射前报告不支持。API 事件回调与 Promise resolve 的先后顺序用小型确定性测试验证，Gecko 真正运行再验证 iframe teardown。

## API 兼容清单（初始目标，不是已实现声明）

| API 家族 | 首批目标 / 边界 |
| --- | --- |
| variables | global/preset/character/chat/message(script data 随脚本树)；同步 clone、replace、merge、schema、getAll 覆盖顺序；message 按真实 variant；extension scope 不开放任意宿主配置。 |
| chat_message | get 范围/负索引/过滤/swipes；set/create/delete/rotate 逐项接现有消息域，保留附件/结构化 parts；不使用编辑用户消息的截断路径替代 set。 |
| generate / generateRaw / stop | 独立 Core lifecycle；不隐式发消息；流、停止、原始顺序、临时 overrides 与工具结果按实际调用分阶段实现。custom_api 不能暴露保存的凭据。生成前钩子自 2026-09-11 起投影 Core 解析出的 `tools`；`generate({tools})` 选项族与工具结果本身仍未实现。 |
| event / global | 注册顺序、once/first/last、移除、初始化等待、pagehide 清理；已实现事件列白名单，未知宿主事件不假定可用。 |
| script | 原 Script/Folder schema、global/preset/character 作用域、启停、按钮、导入导出；保存由 Rust 所有。 |
| character / persona / preset / import_raw | 复用已存在导入/导出及 CRUD；ST 特有字段有明确映射或不支持。用户提供的预设扩展必须保留且不自动执行。 |
| worldbook / lorebook aliases | worldbook 命名库 CRUD/当前绑定已接 Core；raw 与 Kevera 原生预设的常驻/选择扫描、角色定义前后及 depth/role 位置、WORLD_INFO 正则和预算已接请求。已接全局扫描配置与递归，以及当前绑定/设置/条目读取的旧 lorebook 别名；非 100 概率、计时、其他旧写入 API 和非当前角色查询仍未完成。扫描可观察事件：`world_info_activated` 自 2026-09-11 起按真实激活集合投影，`worldinfo_entries_loaded` 只支持监听器删除条目，`worldinfo_scan_done` 有意不实现。 |
| tavern_regex / macro_like / substitudeMacros / inject | 真 JS 正则；prompt/display/source/depth/disabled 独立；保留拼写 substitudeMacros；补 ST 宏求值与临时注入作用域。 |
| displayed_message | 真实 Web 面板内 DOM 可查；Flutter 消息无 JQuery DOM。retrieveDisplayedMessage 不返回假 .mes_text；须单列不支持。 |
| slash | 已实现单条 `/trigger`、await 布尔值及 triggerSlashWithResult；复用原生生成，使用共享历史正则与世界书准备。`/send`、其他命令、管道和群组参数明确拒绝。 |
| audio / builtin / browser globals | 真浏览器能力与可复用媒体 UI；缺播放器、第三方运行库时明确说明，不定义空 Mvu/EjsTemplate。 |
| extension / updater / admin | **明确移除**通用扩展安装、更新、重装、卸载和管理能力；调用报不支持，无网络安装入口。 |
| SillyTavern 宿主设置 | 已实现 extensionSettings 的 mvu_settings 命名空间、saveSettingsDebounced、会话 ID 和语言；Core CAS/epoch、共享保存屏障和重启恢复已验证。非空自定义密钥和其他命名空间拒绝。助手版本带 kevera 移植后缀。 |
| raw SillyTavern.getContext / ST DOM | chat 读取及所有 swipe 的 variables/saveChat 子集已接现有变量投影与 Core 事务，其余仅暴露有真实实现的公开适配项，不复制整个 ST context，不提供含密钥的 settings；DOM 依赖单独列出。 |

## 必须改变的渲染方式与 DOM 限制

- 普通聊天继续由 Flutter 绘制。脚本和前端卡在 Gecko 的真实 HTML/iframe 内渲染；不能把 HTML 交给原生 Markdown 后声称支持 JS。
- 卡内部 DOM/CSS/Canvas、同源 parent 共享 API 可以保持；`parent.document` 只代表真实 Web 面板，不能访问 Flutter 的聊天列表、输入框或设置页面。
- 面板全屏/悬浮区域限于实际平台视图，不等价于 ST 全页 overlay。操作 Flutter 设置必须通过明确 API。用户样本中的悬浮窗需要改用这些接口；默认不偷偷改用户脚本。
- 只给可视窗口（含半屏缓冲）内的消息挂真实内容 iframe，窗口外消息保留已测量或估算的高度占位；流式半截 HTML 的逐 token 执行单列未支持，不反复销毁重建冒充增量渲染。
- `retrieveDisplayedMessage`、`#send_textarea`/`#send_but` 点击、ST 菜单 DOM、任意插件 UI、TauriTavern 私有 chatSurface 不属于可原样兼容范围。明确报错/报告，不创建隐藏假节点。
- iframe 使用受限宿主 origin，消息桥核对 session/source/epoch；任意 URL 导航不能继承 Core 能力。外部 CDN/网络资源保留真实失败，不用本地空库代替。

## 分阶段验收记录

| 阶段 | 验收内容 | 状态 |
| --- | --- | --- |
| A 源码核对 | pin revision、现有能力、官方稳定内核、样本依赖、DOM 限制 | 已核对；官方 AAR 原生库及 debug APK 已检查 |
| B 变量/消息持久化 | 同步 API 所需 Core primitive、UUID/variant、原子提交、拒绝迟到写、drop/reopen | 五种变量 scope、导入初始值与导出回写、文本/变量原子批次、末尾创建已实现并验证重启；指定位置插入、删除、隐藏等仍待实现 |
| C Gecko 与 Web 适配 | APK 内核与基础资源、真实 iframe、脚本启停、顺序消息桥 | 固定桥、真实 iframe、变量投影和基础脚本编辑/启停/按钮已在模拟器运行；聊天页内常驻与原生消息刷新已实现；完整脚本面板、导入导出及跨聊天页生命周期待实现 |
| D 生成闭环 | 真实前端卡读取变量→按钮 generate→显式更新消息/变量→进程重启恢复；停止与失败 | 独立 Core generation、并行取消与终态持久化已通过定向测试；合成前端已在 APK 完成完整闭环，真实卡仍待验收 |
| E 样本依赖 | 真实预设导入、启用正则、嵌套宏、世界书；逐项兼容清单与渲染差异 | 公开经典变量宏、Core/显示正则、世界书扫描子集已实现；MVU 与完整 ST 宿主依赖仍未完成 |
| F 设备验收 | HyperOS 4 / Android 17：键盘、滚动、后台、重启、离线资源 | API 37 模拟器仅完成下述局部验证；真机未验证 |

每阶段只跑相关 Rust/JS/Kotlin/Flutter 验证，最终运行项目必要 gate。自制定向测试与真实卡结果分开记录。没有真实闭环与设备证据前，不标记整个移植完成。

### 2026-09-08：Gecko 纵向基础实际验证

- debug x86_64 APK 编译安装成功；解包确认携带 `libxul.so` 等 Gecko 原生库。此 debug APK 含所有 Gecko ABI，约 648 MB，不能把它当最终 arm64 分包体积。
- 自建 API 37 模拟器只读 overlay，固定桥经 Kotlin → Flutter → Rust 加载当前会话；离线宿主页显示 Core 的真实返回，未启动 HTTP 服务。
- 在本次新建空会话中通过实际 Gecko `srcdoc` iframe 按钮执行公开变量 API：`37 → 38`，同 turn 父 realm 读取 `38`；正常退出等待 flush，force-stop 应用并重新启动后再次进入同一会话，Rust 重新读取 `38`。这是自制定向用例，**不是真实前端卡的生成闭环**。
- GeckoView 在 Flutter 提供的 display context 下曾抛 window-insets Activity 空引用；工厂改用实际 Activity context 后重新运行未再出现该错误。键盘/滚动完整验收仍待进行。
- JS 变量队列 Node 定向测试 2 项通过；Rust `cargo test --lib` 520 passed / 6 ignored；用户预设本地单独启用的往返测试通过（不将用户文件提交）。Flutter analyze 通过；上述状态需在后续改动后按影响范围复验。
- 浏览器诊断仅 debug 构建开启远程调试，生产不启用；诊断 console/raw-payload 输出已移除。

### 独立生成与事件的当前实施范围

`generation/tavern.rs` 为显式助手 session，复用 Core provider snapshot、PromptAssembler、规范请求、请求日志和 CancellationToken。任务仅写已有 `generations` 表的 `kind=tavern` 行，不插入 user/assistant message。成功事件在终态事务后发出；持久化失败使 Core 进入已有 storage-degraded 保护。最多同时 8 个助手任务（超限明确报 busy），generation_id 不得重复；停止按会话/ID 校验，正在生成的会话不可删除。Flutter 导航只分离呈现。

当前 `generate` 仅接受 `generation_id/user_input/should_silence/should_stream:false`。基础角色卡和原生提示配置可以生成；未实现宏、启用的角色世界书、prompt/source 正则及未实现的预设扩展仍由依赖预检明确拒绝；仅 display 的正则不阻止生成。`generateRaw` 的显式消息序列现已实现，范围见下节；其默认内置槽位、流式清理、tools、overrides、injects、custom_api 等尚未完成，调用不会退回普通发送。内部 Provider 流和公开 should_stream 是不同层次；尚未复现上游增量文本清理前拒绝 `should_stream:true`。

事件 API 直接选取 `tavern/upstream/event.ts`（上游 pin 不变），替换宿主 imports，并修正 stop handle 传入 wrapper 而非原 listener 的身份错误；Kevera 的事件源实现集中于 `tavern/host.ts`。保留同步/异步 emit 区别、iframe-scoped listener、once/first/last/remove/clear 的调用方式。尚未实现的已知 ST 事件在注册时明确拒绝，自定义脚本事件仍可使用；before_end 时序用实际打包产物验证，不用类型名称证明行为。`npm ci --prefix tavern && npm run build --prefix tavern` 生成 APK 内固定 bundle，并携带完整上游 LICENSE；此构建不包含 extension installer/updater。

本阶段验证：Rust 新增 3 项 session 用例通过（临时输入不落消息、并行单独取消/跨会话停止拒绝、写库失败不发成功）；实际 Web bundle 的 Node 用例与变量用例合计 6 项通过，包含消息批次与较新乐观变量写入的交错顺序。仍不等于真实前端卡或 HyperOS 真机验收。

### 消息批次与导入变量

`getChatMessages` 从同一 canonical transcript 初始化同步投影，包含真实 variant 文本与变量。`setChatMessages` 当前支持 `message_id/message/data` 与 `refresh:none/affected/all`；其他字段显式拒绝。消息文本更新保留非 Text parts 和后续楼层，并更新全文检索与失效相关派生结果。整个批次在一个 SQLite 事务里校验 transcript fingerprint、epoch、变量 revision，然后写消息和变量；任一冲突全部回滚。正常返回 Flutter 聊天页会重新加载 canonical 消息。

角色卡 `data.extensions.tavern_helper.variables` 与预设 `extensions.tavern_helper.variables` 在首次读取时初始化到同一变量 owner；后续修改和重启只使用版本化存储，导出覆盖 variables 字段并保留其他扩展数据。旧格式变量或非对象值当前明确拒绝，未冒充迁移成功。

### 2026-09-08：独立 APK 合成前端闭环

在新建、仅含合成数据的 `codex_tavern_api37`（API 37 / x86_64 / 16 KB page image）中安装 debug APK；通过实际 Core 导入接口创建 `test/fixtures/tavern_frontend.html` 角色和开场白。测试端点是主机确定性 HTTP Provider，仅用于验收，不打包入应用，不承担任何业务存储或本地后台服务职责。

1. 打开原生会话的 Tavern Helper 面板，真实 iframe 同步读取消息变量，显示 `Saved count: 0`。
2. 点击 HTML `Generate and save`，调用公开 `generate`；HTTP 端点收到 `/v1/chat/completions`、指定 model 与临时 user_input。Provider 内部流开启，tools 关闭。
3. 模型返回 `KEVERA_TEST_OK`；脚本调用 `setChatMessages` 一次原子回写消息文本及 data，页面显示 count `1` 与返回文本。
4. 未走正常退出，直接 `am force-stop` 后重新启动；原生消息文本保留结果，重新打开助手仍显示 count `1`。
5. 检查该独立测试应用的 SQLite 副本：只有原来 `1` 条 message 与 `1` 个 part；变量为 `{count:1,reply:"KEVERA_TEST_OK"}`；唯一 generation 为 `kind=tavern/status=completed`，user_message_id 和 assistant_message_id 均为空。

这证明当前合成场景的实际 APK 调用与持久化链路，**不替代真实社区卡片、复杂预设或 HyperOS 真机验收**。复现夹具通过 ignored Rust 用例 `write_tavern_android_fixture` 输出到必须不存在的新目录；不读写用户聊天或真实凭据。

本轮后续源码验证：Rust `cargo test --lib` 为 525 passed / 7 ignored；Node 6 passed；`flutter analyze --no-pub`、`flutter gen-l10n`、debug x86_64 APK 构建通过。严格 Clippy 在当前 Rust 1.98 工具链报告已有 `moments/queue.rs` 的 `collapsible_match`（该文件与 HEAD 相同）；本次助手代码的 Clippy 问题已修正，未更改无关 Moments 代码。未宣称完整 gate 全绿。

### 2026-09-08：脚本树与实际脚本运行

选取上游 `function/script.ts`、`type/scripts.ts` 和 `panel/script/iframe.ts`，分别保留公开脚本 API、Zod schema 和模块 iframe 包装；ST store、UUID、主题色、predefine 和远程诊断依赖改接集中 `script_host.ts` / 固定 APK bootstrap。Web 面板目前提供作用域/文件夹/脚本开关、新建、源码编辑及实际按钮区；没有导入上游完整 Vue 管理面板，也不宣称已完成其全部交互。

Rust `tavern_scripts` 是脚本树及 `data` 的唯一持久化 owner，以 global/preset/character 绑定并使用 epoch/revision 校验。角色/预设 scope 初始关闭，保留导入脚本自身的 enabled；文件夹和子脚本均须启用。跨当前作用域重名 ID 明确拒绝，不将同一个按钮或变量绑定到任意首项。导出时遵守 `export_with.data/button`，只清理导出副本，运行数据仍保留。

脚本 `getVariables({type:'script'})` 绑定实际 script ID，和脚本按钮/信息更新共用脚本树事务队列；生成和关闭等待同一提交屏障。脚本使用父 jQuery realm，前端消息 iframe 使用自身 jQuery。Zod、Vue 3.5.42 / Vue Router 5.3.1 均是本地真实库；其他尚缺全局库继续显式报错，不伪造 `Mvu/EjsTemplate`。

独立 API 37 APK 实测：合成脚本导入后无按钮；打开角色 scope 后出现 `Increment script counter`，点击后脚本 data.count 为 1。关闭 scope 后 iframe/按钮消失，真实 `pagehide` 回调写入聊天变量。强停重启仍为停用状态；再次启用、点击一次后 count 为 2，没有重复事件监听。正常返回原生聊天前，宿主先移除 iframe、等待真实 pagehide，再等待最后的写入队列；随后强停检查数据库，scope 仍启用、count=2、卸载回调的聊天变量已保存。

此阶段最初只在打开助手面板期间运行；后续已扩展为下述聊天页内常驻。“全局”仍表示脚本数据 scope，不表示在所有 Flutter 页面常驻执行。完整导入/导出及文件夹操作界面、其他依赖 API 仍未完成。用户提供预设的真实脚本树已通过 Core 加载检查且保持 scope 停用，未执行其依赖 ST DOM 的悬浮窗。

本阶段定向验证：Rust 6 passed / 2 ignored（另显式运行用户预设审计及合成 APK 夹具通过），Node 7 passed，Flutter analyze 与 APK 构建通过；Clippy 仍仅报告上述未修改的 Moments 既有项。

### 2026-09-08：聊天页内常驻与投影刷新

Android ChatPage 进入已绑定会话时即挂载唯一 Gecko 平台视图，关闭助手面板只隐藏视图并等待 checkpoint，不卸载脚本。离开聊天页才移除真实 iframe、等待 pagehide 写入并 flush；失败显示错误且保留明确的放弃退出入口。打开面板时屏蔽其下 Flutter 控件的无障碍语义。跨聊天页与应用启动阶段的全局脚本运行仍未实现。

原生生成、消息编辑、swipe、删除和配置变化后，从 Rust 重新读取 canonical snapshot。刷新先等待已有写入；请求期间或 iframe pagehide 新增写入会使这次快照作废并重新读取，最多 8 次后明确报 busy。未变化的脚本保留同一 Window，变量/按钮更新不会重启脚本；角色/预设 owner、源码或名称改变时才重建。原生操作前执行 checkpoint，避免已经排队的脚本写入落后于该操作。

原生消息在提交完成且更新投影后可触发 USER_MESSAGE_RENDERED / CHARACTER_MESSAGE_RENDERED；生成中的占位消息不发完成渲染事件。此处不宣称完整 ST 事件链：MESSAGE_SENT/RECEIVED、生成前可变 hooks、逐 token 原生投影等仍未接入。原生刷新不等待任意用户异步监听器阻塞导航控制屏障；公开 setChatMessages 的刷新仍保持等待监听器语义。

实际 API 37 合成验收：未打开助手面板时脚本已运行；显示/隐藏助手和进入 Provider 设置后 iframe Window 身份保持不变。通过原生 Flutter 输入框发送合成标记，初次因测试模型关闭工具能力而由 Core 明确拒绝；在实际模型设置启用工具后原生 Retry 成功，测试 Provider 收到请求，原生聊天显示 KEVERA_TEST_OK。同一脚本读取到已保存结果，CHARACTER_MESSAGE_RENDERED 仅记录最终楼层 2 的结果。该用例仍不是社区卡片或 HyperOS 证明。

### 2026-09-08：补齐变量读取与全局初始化契约

getAllVariables 按上游 shallow assign 顺序读取 global → character →（脚本 data）→ chat →（消息 iframe 当前楼层及之前各楼层 data），不混入 preset，不读取当前 iframe 之后的楼层，返回深拷贝。insertVariables 保留已有数组整体，deleteVariable 返回 {variables, delete_occurred}。脚本变量参数仍绑定调用 iframe 的实际 script ID。registerVariableSchema 及对应编辑器尚未实现，调用不会静默成功。

复用上游 function/global.ts，initializeGlobal / waitGlobalInitialized 共享真实注册对象并为等待 iframe 建立可更新 getter；读取 MVU stat_data 改接已有消息变量投影。保留上游 async-wait-until 2.0.31 的 50 ms / 5 s 有界保险等待及其明确忽略超时的行为；没有初始化 Mvu 时继续等待真正注册事件，不自动构造 Mvu。新依赖仅用于复用这段上游等待实现，随 bundle 携带 MIT 许可。修正事件 stop handle 身份和 once 包装监听器清理，使移除 iframe 后的等待器不再保留在事件源中；仍保留 ST once 回调不返回 Promise 的派发时序，参见 [ST EventEmitter](https://raw.githubusercontent.com/SillyTavern/SillyTavern/release/public/lib/eventemitter.js)。

该阶段 Node 定向测试 10 passed，覆盖真实打包 API 的变量合并、全局等待、事件移除及原生消息刷新后的写入版本；Flutter analyze、debug APK 构建与 31 项受影响的 Flutter 导航/消息修改/生成生命周期测试通过。实际 Gecko 中脚本向消息 iframe 注册真实函数对象，waitGlobalInitialized 完成后可调用；隐藏面板后同一脚本 Window 保持，计数增加至 3。离开聊天触发卸载变量写入，强停重启后 count=3 与 scriptUnloaded 均由 Core 恢复。

### 2026-09-08：generateRaw 显式消息序列

公开 generateRaw 现在接受 generation_id/user_input/should_silence/should_stream:false 和显式 ordered_prompts。序列项支持 {role:'system'|'user'|'assistant',content:string} 及 user_input；临时输入没有槽位时追加在末尾，空字符串按上游省略，纯空白内容保留。不隐式附加当前历史、角色说明或预设正文。Rust 的 prompt/tavern_raw.rs 负责组装和预算校验，复用预设采样选择及同一助手 generation session、取消和终态持久化。相邻 system 消息按当前预设 squash_system_messages 合并。预算使用 Core 现有估算器，而不是移植 ST tokenizer；不得静默截断显式消息以满足预算。

未传 ordered_prompts（上游默认槽位序列）、其他内置槽位、图片、overrides、injects、工具、流式参数目前仍明确拒绝。现有宏/正则/世界书依赖预检继续适用，因此这是显式纯文本序列的可用范围，尚非 generateRaw 全部契约。调用后修改原 options 不改变已开始任务的输入与顺序。源码依据为上游 function/generate/generateRaw.ts 及 ST MessageCollection/ChatCompletion；没有将 raw 调用映射为普通 send。

定向验证：Rust 11 passed / 2 ignored；Node 11 passed。新增用例检查真正到达 Provider 的 canonical 顺序和角色、现有两条历史不进入 raw 请求且不被修改、预算失败不调用 Provider、空白与相邻 system 合并，以及 Web 写入屏障等待期间的参数快照。

### 固定桥混合数组与 arm64 APK 验证

raw 的实际 APK 调用首先暴露 GeckoBundle 不接受字符串/对象混合数组的问题：原生通道记录 Invalid event data property ordered_prompts，请求未到达 Core 并超时。固定桥改为双向 {json: JSON.stringify(payload)} 外层对象，原生只解析内部 JSON 文本；混合数组及脚本 data 中的嵌套数组不再经过 GeckoBundle 的数组转换。原生 Port.postMessage 要求 JSONObject，不能直接用顶层字符串替代。桥 manifest 升至 1.4，保留现有精确 source/session/origin 校验，不改变公开 API 的数组结构。

修复后，实际 Gecko generateRaw 的 system → user_input → assistant 序列到达确定性 HTTP Provider，返回 KEVERA_TEST_OK，调用前后当前聊天均为 3 条；没有隐式新增消息。该检查使用合成输入，仍不替代真实社区卡或真实模型服务验收。随后通过真实脚本 API 写入 rawReply 和 [1,"two",null,{nested:[false,3]}]，离开聊天并强停重启后，从 Core bootstrap 重新读取到相同混合数组、rawReply、count=3 和卸载变量，宿主未报错。Node 新增固定桥混合数组双向传输用例，共 12 passed。

上阶段 arm64 release 分包构建通过（沿用仓库现有 debug 签名配置，未发布；不含后续宏 API）：241,682,763 bytes；SHA-256 c67a2b2026dbd0c578337e018d12ca8e6f4b1e35e350f8759e441c3dbf1e188c。仅含 arm64-v8a，共 17 个原生库，包括 Gecko libxul.so（152,310,752 bytes）、Flutter 和 Rust Core。所有 ELF LOAD 段对齐至少 16 KB，zipalign -c -P 16 4 通过；merged manifest 包含 Gecko 子进程服务，min/target SDK 均为 37，release 未启用 debuggable。该 arm64 包尚未在 HyperOS 真机安装验证。

最终相关源码检查：Rust 全部 528 passed / 7 ignored；cargo clippy --all-targets -- -D warnings 本次通过（先前记录的 Moments 文件未修改）；Flutter analyze、gen-l10n、15 项本地化/既有审计回归检查通过。上述 31 项 Flutter 导航/生命周期测试也已通过。

### 2026-09-08：公开宏 API 与正则执行方案

核对 ST release 8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8 的 variables.js 后确认：经典宏使用 chat_metadata.variables / extension_settings.variables.global，助手变量 API 使用相同对象。不得新建第二套宏变量存储。经典宏按种类依次替换（set → add → inc → dec → get），不是源文本从左到右；新 MacroEngine 受 experimental_macro_engine 开关控制，不能将其语义默认为旧脚本的行为。SPreset MacroNest 仍是额外依赖。

公开 substitudeMacros 已接入经典变量宏与已有上下文宏：从 Rust bootstrap 的同一次数据库读取获取角色/用户及卡片字段，消息和变量读取现有实时投影；成功求值后立即更新同步投影，再进入原来的写入队列，生成/退出的 flush 屏障保持有效。已知未实现宏及嵌套宏显式拒绝；未注册表达式按 ST 保留为字面量，不破坏 Vue 等前端模板。该阶段尚不解除生成侧对未实现宏的依赖预检。

支持 set/add/inc/dec/get 的 var/globalvar；charPrompt/charInstruction/charJailbreak、description/personality/scenario/persona/mesExamplesRaw、user/char/group/charIfNotGroup/groupNotMuted/notChar；lastMessage/lastMessageId/lastUserMessage/lastCharMessage、1-based currentSwipeId/lastSwipeId、allChatRange、newline/trim/noop/reverse/注释与旧式 `<USER>/<BOT>/<CHAR>/<GROUP>/<CHARIFNOTGROUP>`。卡片字段先于角色名展开，避免 Rust JSON 排序改变上游替换顺序。群组别名当前来自唯一绑定角色，不新增群聊模式。

random/pick/时间、输入框 DOM、模型状态、世界书 outlet、消息格式化示例、MacroNest/实验宏等已知未实现依赖仍显式拒绝。数值溢出也明确拒绝，避免 JSON 将 Infinity 悄悄保存为 null。失败求值不提交部分变量更改；存储冲突会阻止后续同步读取和生成屏障。ST 经典变量/宏源码按 AGPL-3.0 保留许可与修改来源，随 APK 携带 sillytavern.LICENSE。

正则执行方案已经完成隔离原型验证：rquickjs 0.12.2 的 QuickJS-NG 能解析提供样本的全部 41 条正则，保留变长 lookbehind、UTF-16 与 v 标志，并能用中断处理器终止灾难性回溯；arm64 Android NDK 28.2 交叉编译通过。它只拟用于 Rust 所拥有的有界纯文本计算，不执行用户助手脚本，不提供 DOM/文件/网络；Gecko 155 仍是唯一渲染内核。NDK bindgen 需要显式 sysroot、Clang resource-dir 与 llvm-ar。当前不增加无消费者的产品依赖，待接入 Core 正则/提示词时加入；预算试算不得重复提交变量宏副作用，预览不得持久化。

宏阶段验证：Node 15 passed，覆盖实际 bundle、经典替换顺序、字段内名字展开、数组/数值转换、同步读后写、连续提交版本、未知/嵌套宏拒绝和存储失败屏障；Rust 定向 6 passed，完整 528 passed / 7 ignored；Clippy 严格检查及 Flutter analyze 通过。debug APK 已重新构建并安装到独立 API 37 测试 AVD。实际消息 iframe 中临时加入的验收按钮通过公开 API 执行 incvar → generateRaw → setChatMessages，返回 KEVERA_TEST_OK，聊天保持 3 条。直接强停并重开后 getvar 返回 1，最后一条 canonical 消息 data.macroAcceptance 为 1。此处是合成按钮 + 确定性 HTTP Provider 的真实 Gecko/SQLite 闭环，不是社区角色卡、真实模型或 HyperOS 真机的验收。

### 2026-09-08：正则存储、公开格式化与前端渲染

接入 global → preset → character 的规则顺序、独立作用域启用状态、公开 get/replace/updateTavernRegexes 与 formatAsTavernRegexedString，并将 display 结果送入现有前端 iframe 渲染。规则由 Rust 单一版本化存储负责；导入原始 regex_scripts 只作为初值，导出覆盖为当前规则且保留其他扩展字段。global 默认启用，角色与预设作用域需在内置面板显式启用；不复用脚本开关冒充正则开关。

本阶段先用实际 Gecko RegExp 执行前端同步格式化；复用 ST 的 destination/placement/depth/runOnEdit、捕获替换和 trimStrings 算法。未实现的宏仍报错；源消息不因 display 变换被改写。Core 请求准备尚未应用正则前，启用的 prompt/source 规则仍阻止助手生成；仅 display 的规则已进入实际前端渲染，可与生成配合，不能用显示效果代替模型输入处理。Rust 有界 JS 执行器的原型结果供下一步同源执行使用。

公开 regex API 支持当前 global/preset/character 绑定与旧 scope/all/enable_state 形式；按名称访问其他角色或预设仍明确拒绝。replace/update 使用同一写入队列与批量 SQLite 事务，随后按上游 1 秒 debounce 刷新消息并发出 CHAT_CHANGED（参数为 Kevera conversation ID）；不是 ST 文件名。脚本域仍仅随当前聊天页存在，尚非应用级全局脚本生命周期。

复用助手 macro_like 的 JSON/YAML 变量展开与 register/unregisterMacroLike，保留深层 $ 字段过滤、按 depth 选择消息、pagehide 注销，并区分未初始化的消息变量与已写入的空对象。新增 yaml 2.9.0（ISC）、lodash-omitdeep 1.10.1（MIT），及同版 Lodash 4.18.1；APK 携带许可，iframe 的 YAML 是实际库。正则本身使用 ST 的旧式 slash/flag 解析器和捕获替换规则（包括 {{match}}/$0/命名捕获、trimStrings）；不是把 replaceString 当作原生 String.replace 的替换模板。编译错误显式报告。

实际 APK 验收发现旧渲染逻辑错误地等待外部 iframe 资源：1 秒正则刷新替换加载中的 iframe 后，setChatMessages 误报 load timeout。按上游 refreshOneMessage 与 Iframe.vue 分离语义修复：消息更新等待 MESSAGE_RENDERED 监听器，iframe 的真实 load 单独触发 MESSAGE_IFRAME_RENDER_ENDED，加载中的 frame 可正常被后续刷新替换；不再为此启动假超时。

从提供预设中提取启用的“播放器-简约美化-YO（夜间主题）”到独立测试作用域，findRegex 与替换 HTML 均未改写（HTML SHA-256 e07a4d5944aeb4925bd6155e237fb25ed5accd6b305e1cf18828193dc863bc12），未将用户素材加入仓库。实际 Gecko 显示播放器，真实外部 Music.SearchMusic 已加载，audio readyState=4；音量控件可将真实 audio.volume 从 0.7 改为 0.3，保持暂停，未验证听觉播放。该真实前端只证明该播放器的渲染/控件，不代表整套预设、其 ST DOM 面板、slash 选项或世界书均已支持。

独立合成正则把 canonical 消息 REGEX_FRONTEND 渲染为真实按钮，按钮通过 generateRaw 返回 KEVERA_TEST_OK，再原子写入消息 REGEX_FRONTEND:1 与 data.regexCount=1 / data.regexReply。全程只有原有 3 条消息。Flutter 正文保留原始消息，HTML 在同一会话的内置助手 Web 面板显示。

强停重启后两条 global 显示规则仍启用，canonical 消息 REGEX_FRONTEND:1、regexCount=1 与 regexReply=KEVERA_TEST_OK 均从 Core 恢复，重新创建的 iframe 显示相同结果，无宿主错误。Node 共 17 项通过；Rust 定向 12 passed / 2 ignored，完整 529 passed / 7 ignored；严格 Clippy、Flutter analyze、gen-l10n 与 15 项本地化/审计回归检查通过。

本阶段 arm64 release 分包已构建（仍沿用现有 debug 签名，未发布）：241,923,900 bytes，SHA-256 c9960780c7c4409e7dd3f7eea0bd7c77659558418ddd741b60d2647bc34c774a。仅含 arm64-v8a 的 17 个原生库，包括 Gecko；全部 ELF LOAD 对齐至少 16 KB，zipalign -c -P 16 4 通过；新增库许可随包携带。该包包含本阶段宏/正则实现，但未在 HyperOS 真机安装。

事件优先级检查在实际 Gecko 复现旧顺序 iframe_started → eventMakeFirst → setChatMessages resolved。渲染现已作为 USER/CHARACTER_MESSAGE_RENDERED 的真实默认监听器注册，前置监听器可以先修改变量再进入渲染；MESSAGE_IFRAME_RENDER_STARTED 在真实节点挂载后触发。实际 Gecko 验证顺序为 eventMakeFirst → iframe_started（节点 isConnected=true）→ setChatMessages resolved，保留事件优先级。

### 2026-09-08：Core raw 输入的纯文本求值

先接入 generateRaw 显式消息子集的 user_input：宏替换 → send_if_empty（输入为空时）→ USER_INPUT、isPrompt=true、depth=0 的正则 → 原有预算检查。按上游，显式 ordered_prompts 内容保持原样，非流式返回不执行 cleanUpMessage/输出正则。规则与宏使用同一份移植源码；Rust 内使用 rquickjs 0.12.2/QuickJS-NG，仅处理文本，不提供文件、网络或 DOM。每次计算设置内存、栈与时间上限，取消可中断。

此步只开放只读宏；检测到变量写入即整体拒绝，不提交任何变量更改。普通 generate 的历史正则、原始消息 source 变换、状态宏原子提交及预算多次试算仍随后接入。不能把 raw 输入支持扩展解释为整个生成管线已支持。

Core raw 输入现已接入只读经典宏与 prompt 正则，使用同源 JS 模块而不是 Rust regex 的近似语法；输入快照剔除脚本源码、消息变量和非当前 swipe 文本。上限为输入/输出 10 MiB、运行堆 64 MiB、JS 栈 512 KiB、250 ms；取消 token 可中断。异常只返回结构化 Core 错误与固定诊断，不泄露正则或私密文本。已验证变长 lookbehind、UTF-16、作用域顺序、变量读及写入拒绝。

构建新增 rquickjs/QuickJS-NG（MIT），许可随 APK 携带。FRB Native Assets 的 NDK sysroot 配置不足以为 bindgen 找到 stdbool.h；hook 从 Flutter 实际 Clang 查询 resource-dir 并补入相应目标参数，既不硬编码开发机路径，也不要求发布时手动设置环境。code_assets 1.2.1 从现有间接依赖改为直接构建依赖，未升级版本。一次 rustc 1.93.1 LLVM 崩溃后重新编译；不带临时 RUST_MIN_STACK 的标准构建也已通过，尚无需要固化该参数的证据。

真实 API 37 APK 中，通过消息 iframe 的合成按钮发送 user_input={{getvar::coreInputValue}}。确定性 HTTP Provider 确认收到 aaCORE_INPUT_OK:1，显式 system 内容 {{char}} 未被改写；按钮将 KEVERA_TEST_OK 写入当前消息 data.coreInputReply，聊天保持 3 条。强停并重新启动（期间测试 AVD 也进行了冷启动）后，coreInputValue=aab、3 条 global 规则及消息结果均恢复。此证据覆盖实际 Gecko → Kotlin → Flutter → Rust → HTTP → SQLite，不代表真实模型或整张社区角色卡已验收。

该验收还发现 FRB 生命周期错误：StreamSink 最后一个 owner 释放时先关闭流，函数的 Result 错误走另一条 Future，前端错误地报告响应不完整；直接 add_error 也不可用，因为生成的 StreamSink<String> 没有错误解码器。修复为在同一条流关闭前发送 failed(code, kind)，Flutter 根据既有 CoreError 本地化。收到 started 后提前断流也会终止 Promise。最终实际 APK 验证：预处理拒绝返回 tavern_unsupported 对应文案且不发请求，HTTP 500 返回 Provider 失败；两次失败后正常生成成功，只有成功调用发出 js_generation_ended，变量未被失败调用修改。

Core 完整回归 531 passed / 7 ignored；桥修复后的定向 14 passed / 2 ignored、严格 Clippy 与 Flutter analyze 通过。Web 17 项通过；FRB 已重新生成，未引入手写 FFI。

当前 Core raw 输入与错误流修复后的 arm64 APK：243,088,833 bytes，SHA-256 b4bb520af5a32aef76a918ead05f935599bdd1e76238c98ed4eaa338fe6d449d。17 个 arm64 原生库（含 Gecko）均满足至少 16 KB ELF LOAD 对齐，zipalign -c -P 16 4 通过；QuickJS/rquickjs/ST 许可已包含。仍沿用项目 debug 签名，未发布或做 HyperOS 真机安装。

### 2026-09-08：输入宏的同步投影与原子提交

输入宏在上游第一个 await 前求值，后续提示词预算或 Provider 失败不撤销其变量变化。为保持 getVariables 的同步可见性，浏览器使用同源纯函数先计算并更新现有变量投影，将原始输入、预期版本与计算结果放入原写入队列。新增薄 Core 准备操作重新求值并核对结果，按 global/chat 的版本在同一个 SQLite 事务提交，返回准备好的输入与版本确认；不增加变量表或聊天数据源。

准备操作成功后才进入原 generation lifecycle。停止等待中的生成仍允许此前已经同步发生的输入宏写入落盘，但阻止 Provider 请求。输入准备与后续提示词预算试算分开：前者一次提交，后者仍需按最终组装结果处理；不得为了通过测试将预算失败时的输入宏回滚。浏览器不组装模型消息，Core 继续拥有完整提示词、预算、Provider 与持久化。

已实现上述 raw 输入路径：同源 `tavern/input.js` 在浏览器同步求值并由 Core 复核，global/chat 读版本一起校验，两个作用域的写入在一个事务提交。确认仅推进版本，不覆盖排队中的后续乐观写入。原输入送入准备 API，Core 返回的文本经内部标记直接进入组装，宏与非幂等正则不会再执行一次。只读准备失败不污染变量队列；乐观写入失败仍阻止后续依赖操作。普通 generate、预设/历史里的宏副作用尚未接入。

实际 Gecko 验证：按钮发起 `INPUT_EFFECT_{{incvar::effectCount}}`，同步读立即为 1，HTTP Provider 收到恰好一个 `P:` 前缀的 `P:INPUT_EFFECT_1`，结果 `KEVERA_TEST_OK` 写入原消息。随后提示词槽位校验失败，计数保持 2；立即取消另一次调用，计数保持 3。后两次没有 HTTP 请求。强停重启后，chat.effectCount=3、原消息 data.inputEffectCount=3 和 inputEffectReply 均恢复，canonical 聊天仍为 3 条。这是合成按钮与确定性 HTTP Provider 的实际链路验证。

Core 计算仍受 10 MiB 输入/输出、64 MiB 堆、512 KiB 栈和 250 ms 限制。浏览器公开同步宏/正则求值使用 Gecko RegExp，无法在同一 JS turn 中中断灾难性正则；Core 的时间上限不等于浏览器求值有同样上限，恶意或病态同步规则仍可能阻塞 Web 面板。未用假异步 API 隐藏这个限制。

助手 JSON/YAML 变量宏属于上游 `GENERATE_AFTER_DATA` 阶段，不是经典输入宏。该阶段尚未接入，因此 raw 提示词包含这些宏会明确拒绝；有已注册自定义 macro-like 回调时也明确拒绝生成，避免静默跳过回调。显示格式化仍使用实际宏实现。后续必须补齐真实生成 hook，不能把临时拒绝记为兼容完成。

本阶段 Node 19 项、Core 定向 15 passed / 2 ignored、完整 532 passed / 7 ignored、严格 Clippy 与 Flutter analyze 通过。输入准备 API 已重新生成 FRB。Android 构建曾分别发生 Rust 1.93.1 LLVM 与试验 Rust 1.98.0 下 NDK Clang/SQLite 编译器崩溃，尚未证明根因；项目工具链保持 1.93.1。限制验证构建的 Cargo 并发为 1 并设置 RUST_MIN_STACK=16777216 后 debug APK 成功，此临时环境参数未固化到产品构建逻辑。

arm64 构建随后出现 Dart VM GC 崩溃与 Rust 元数据解码 panic。关闭本任务的测试 AVD、将该目标的生成缓存移出构建目录后，用相同源码与工具链重新构建成功；保留原缓存和日志，不能把这次成功解释为崩溃根因已修复。当前 arm64 release APK 为 243,188,021 bytes，SHA-256 `4c67295a1fffbec49fdb0d01c6ccf0901897dcd5a3a95b31e827125e1e9393c4`。17 个原生库均仅为 arm64-v8a，包含 Gecko libxul；全部 ELF LOAD 对齐至少 16 KB，zipalign 检查通过，助手/ST/QuickJS 及 Web 依赖许可齐全。仍沿用现有 debug 签名，未发布或在 HyperOS 真机安装。

### 2026-09-08：真实生成前钩子

上游 `GENERATE_AFTER_DATA` 接受 `{prompt: SendingMessage[]}` 和 `dry_run=false`，按真实 EventEmitter 顺序等待监听器；内置 macro-like 是其中的默认监听器。现有 Core 助手 generation session 保留一次性响应通道，将已经组装的纯文本消息投影交给 Web 回调，再由 Core 校验类型、体积和最终预算。响应绑定 conversation、generation 和随机请求身份，拒绝取消或重用 generation ID 后的迟到响应。没有把 Provider DTO、凭据或提示词组装交给 Flutter。

输入准备/写入屏障后触发 `GENERATION_AFTER_COMMANDS`，Core 组装后触发 `GENERATE_AFTER_DATA`，钩子写入 flush 后才开始 Provider 和 `js_generation_started`。停止或断开正在等待的宿主必须释放 Core 等待；已经进入网络阶段的独立任务保持既有生命周期。本阶段先接助手纯文本请求；原生发送事件链与多模态/工具消息钩子仍需实际映射，不伪造支持。

已接入真实默认 macro-like 监听器，移除上一阶段对自定义回调和 raw JSON/YAML 变量宏的临时拒绝。`eventMakeFirst` 可以在默认宏展开前修改变量/提示词；后续异步监听器按注册顺序等待。每次替换重置 RegExp.lastIndex，传入真实消息 role，支持字符串和 text parts，沿用现有变量投影、深层 `$` 字段过滤与实际 YAML 库。自定义回调的生命周期仍绑定注册 iframe 的 pagehide。当前提示词钩子仅接受 system/user/assistant 的纯文本内容（包括 text 数组）；图片、工具及未知字段明确拒绝，不能静默丢弃。普通 generate 的预设/历史依赖预检尚未全部解除。

Core 在等待回调前持有自己的会话与取消 token，不持数据库锁。桥在 Core 请求回调时确认任务已接受，因此等待用户异步监听器不受普通桥调用的 15 秒响应超时限制；此确认不是 js_generation_started。离开聊天或桥断开会取消仍在准备的任务，释放一次性通道；终态仍通过原有 generations 表事务保存。回调不能修改保存的聊天，须显式调用消息 API；最终预算重新校验，超限拒绝请求而不是裁剪回调结果。

实际 API 37 Gecko 验收：真实消息 iframe 内的合成按钮调用 generateRaw，事件顺序为 commands → first → 自定义宏 → waiting。异步监听器等待超过 15 秒时，无桥错误、无 HTTP 请求。释放后依次为 last → started → ended；确定性 Provider 验证收到 `EARLY:3|CUSTOM_system|a: 1`、`P:HOOK_INPUT`、异步追加的 `HOOK_AFTER_WAIT`，结果写入原消息 data.promptHookReply。强停重启后 hookSeen、hookCancelled、原始含 `$private` 的变量对象与消息结果恢复；`$private` 仅从格式化输出移除，未修改原变量。

实际面板 Stop 取消等待中的任务，仅观察到 waiting 与 generation_cancelled，没有 started/ended 或额外 HTTP 请求。另一次永不完成的监听器在离开聊天后正常保存为 cancelled；直接读取仍运行 App 的 SQLite 副本确认没有 running 任务，聊天仍为 3 条。上述是实际 APK/Gecko/HTTP/SQLite 链路，尚不代表完整社区角色卡或真实模型验收。

本阶段 Web 20 项、Core 定向 17 passed / 2 ignored、完整 534 passed / 7 ignored、严格 Clippy、Flutter analyze 与 FRB 重新生成通过。既有 Flutter 生成生命周期/消息修改回归 28 项通过，钩子本身以上述实际 APK 验收为据。debug APK 完成上述实际验收；arm64 release 构建成功，243,253,813 bytes，SHA-256 `333ac1fa764f7bc7f1fc86826542912b62ddd2d964c5bade108997c4fbbc6964`。17 个 arm64 原生库包含 Gecko，全部 ELF LOAD 对齐至少 16 KB，zipalign 检查通过。该包仍未发布、未做 HyperOS 真机安装。

### 2026-09-08：raw 聊天历史槽位

上游 `processChatHistory` 按时间顺序先执行 USER_INPUT/AI_OUTPUT 的 prompt 正则，depth=有效历史长度-index-1；`setOpenAIMessages` 移除 CR 并倒序保存，raw 组装再反转回时间顺序逐条展开经典宏。没有 user_input 槽位时，临时输入放在 chat_history 集合末尾；有显式槽位时使用该位置。经典宏与助手后期 macro-like 属于不同阶段，不能以一个最终 replace 混代。

从 Core 当前 active variants 和既有 ContextProjection 读取完整历史，只在请求中变换文字，加入 `chat_history` 槽位、new_chat_prompt、send_if_empty 与明确的预算策略。进一步核对 ST `MessageCollection.add` / `ChatCompletion.canAfford` 后确认：上游 raw 路径按最旧到最新检查单条是否可负担，首次不足就停止；但集合在这段循环中没有逐条扣减预算，最后还会因整组总量超限而失败。不能把它改成逐条累计裁剪，或套用 Kevera 普通发送的最新后缀策略。token 数继续使用已有 Core 估算器，无法承诺与 ST tokenizer 完全相同的边界。预设/历史中的写入宏仍需后续接同步投影与原子提交，接入前明确拒绝；不在预算试算中悄悄多次持久化。

已从导入角色卡原始 `data.extensions.depth_prompt` 接入自动深度备注，默认 depth=4、role=system；按上游对反序历史的插入位置转换，超出当前历史长度时位于最前，隐式临时输入计入深度。保留 baseChatReplace 延迟角色字段替换、移除 CR、后续经典宏的阶段顺序；不把备注保存为聊天消息，也不建立扩展注入管理器。非法 depth/非字符串 prompt 明确拒绝；普通 generate 的深度备注路径仍拒绝，不能省略后继续生成。作者注释、世界书深度项、自定义 inject 和 persona 深度位置仍待接入。

角色名支持 names_behavior=-1/0/2（内容前缀）；1 的 completion name 尚未实现，明确拒绝。当前历史采用 Core 完成的 active variants，NativeReasoning 不进入文本上下文；多模态 parts、历史写入宏、公开隐藏消息操作尚未支持。不能将这一步解释为整个默认 raw order、完整预设或 ST 所有历史语义已支持。

实际 API 37 Gecko 按钮请求中，确定性 HTTP Provider 收到 HEAD → 原 canonical 三条消息 → P:HISTORY_INPUT → TAIL，确认输入正则未重复应用。按钮将结果写回原消息 data.rawHistoryReply，聊天仍三条。强停重启后，chat.rawHistoryToken=HISTORY_INPUT、message.data.rawHistoryReply=KEVERA_TEST_OK 和三条消息均恢复。角色深度备注另外通过导入卡 → canonical greeting → 实际 Core 捕获 Provider 的回归，覆盖显式/隐式输入位置、角色及重开原始备注恢复；尚未把这一结果标为 HyperOS 真机或整张真实前端卡验收。

本阶段完整 Rust 测试 537 项通过、7 项忽略，共享 Web 20 项通过，严格 Clippy、Flutter analyze、git diff --check 通过。追加深度备注后重新安装最新 debug APK，实际按钮请求再次成功且 Provider 顺序一致。最新 arm64 分包 `app-arm64-v8a-release.apk` 为 243,253,945 bytes，SHA-256 `a7eb276c2a7a3870d94ce2add26e52cdec92f34e2ea67ebe4799c10c653a8f24`；包内 Rust 库包含本轮历史/深度组装代码，17 个 arm64 原生库含 Gecko，ELF LOAD 至少 16 KB、zipalign 检查通过。构建命令使用 `--release --target-platform android-arm64 --split-per-abi`；普通 universal APK 会带入 Gecko 的其他 ABI，不能拿它冒充单 arm64 分包。仍使用项目已有 debug 签名，未发布。

### 2026-09-08：raw 历史宏的变量写入

复用输入宏的同步投影与版本回执：Core 提供当前 canonical 历史和预算上下文，Web 用同源文本处理执行同步预演，将变量写入加入既有队列；生成请求携带结果和读取版本，Core 从当前数据重新计算、验证并原子提交。私有 history_prepared 回执仅推进变量版本，不覆盖较新的乐观值；之后才分发公开生成前钩子。Web 所需 token 估算只用于预演，与 Core 原有估算器做一致性验证，最终请求和预算仍由 Core 决定。

预算失败、后续 Provider 失败或取消不得回滚已经发生的历史宏写入；宏计算只跑一次提交，不在预算裁剪中重复持久化。验收覆盖历史效果 → 钩子读取 → 后续变量写入交错 → 生成结果 → 重启，以及后续失败时的效果保留。普通 generate 的预设宏流水线仍单独推进。

已完成上述事务与队列接入，解除前一阶段对 raw 历史写入宏的拒绝。进一步复核发现，`prepareAndOverrideData` 在 raw order 不包含 chat_history 时仍执行基础阶段：深度备注 baseChatReplace 两次、creator_notes 一次、历史 prompt 正则一次；只有集合阶段的历史经典宏随 chat_history 槽位执行。实现保留这个区别。角色其他字段的写入宏、完整预设/世界书/注入依赖仍受预检限制，不能把这一步解释为完整 raw 默认槽位已支持。

Core 使用原有 token 估算器验证预演。回归覆盖 Unicode 计数边界、相同预算决策、过期变量/历史身份拒绝、宏提交后取消/预算失败以及重启原消息保持不变。新增私有 history_prepared 回执不作为 ST 公共事件发出，避免改变脚本事件序列。原子效果提交完成后才会进入 Provider 配置和最终请求阶段；后续失败不撤销效果。

最新 debug APK 的真实 Gecko 连续验收：三个生成前钩子依次读到 chat/global 计数 1/1、2/2、3/3；第一个请求成功，第二个确定性 HTTP Provider 返回 500，第三个停在异步钩子中并通过公开 stopGenerationById 取消。Provider 总共只收到前两个请求，首个请求精确内容与顺序符合预期，第二个请求含计数 2/2。取消后结果仍写回原消息，聊天保持三条；在进程仍存活时读取 SQLite，quick_check=ok、运行中的 generation 为 0，验证不是依靠重启恢复补写取消状态。

随后强停并重新启动 APK，读取到 chat.historyCount=3、global.historyGlobal=3、chat.historyHookSeen=3、原消息 data.historyEffectsCount=3 / historyEffectsReply=KEVERA_TEST_OK，消息仍三条。测试中的消息更新会重建对应 iframe，绑定的事件监听器按 pagehide 清理；连续取消用例在最终写回前执行，不依赖已经卸载的窗口监听器。

验证：完整 Rust 539 项通过、7 项忽略；Web 21 项通过；相关 Flutter 28 项通过；严格 Clippy、analyze、FRB 重新生成、diff 检查通过。当前 arm64 分包 243,288,169 bytes，SHA-256 `7570bdf4c0bf208d6f2b555a5618168456b61d93bcc7cf0b241118e86ea057c3`；17 个原生库含 Gecko，ELF LOAD 至少 16 KB，zipalign 通过。该连续用例仍是合成前端与确定性 Provider，不能代替整张社区卡、真实模型或 HyperOS 真机验收。

### 下一阶段：世界书的存储、API 与真实激活

核对同一 ST revision 的 `world-info.js`：`convertCharacterBook` 将 CC 条目转成 ST entry，公开助手 `worldbook.ts` 再进行 API 字段/RegExp 转换；不能只保存 API 的 name/content。`getSortedEntries` 默认 chat → persona → character → global，组内按 order 降序；激活后的内容输出再按 order 反向排列。扫描默认深度 2、大小写不敏感、不强制整词、非递归；世界书预算为上下文的 25%。这些全局设置不是 CC character_book 元数据，不能把 recursive_scanning 等导入字段擅自当成运行设置。

上游扫描先匹配主/次关键词、展开条目内容宏，再以 `>=` 检查世界书预算；超预算条目的已执行宏不会撤销。之后按 WORLD_INFO/prompt 执行正则，将内容放入 before/after 或按 depth/role 分组的注入。临时用户输入通过扫描注入参与关键词匹配，不冒充已保存聊天消息。WORLDINFO_ENTRIES_LOADED、WORLDINFO_SCAN_DONE、WORLD_INFO_ACTIVATED 是另外的可观察事件，接入前继续明确拒绝相关监听，不能把“扫描完成”当成完整事件兼容。其当前状态见 2026-09-11 两节：前两者中的 `worldinfo_entries_loaded` 只支持删除，`world_info_activated` 与 `worldinfo_scan_done` 分别已投影与有意不实现。

实施采用 Rust 命名世界书库与明确的 global/character/chat 绑定；嵌入卡只作初始化来源，后续修改和导出从同一库读取。同名导入不得覆盖已有书，分配可辨识名称并保存实际角色绑定。复用上游 WorldbookEntry 转换与 CRUD 行为，替换文件服务和 ST 编辑器 DOM 依赖；Web 面板显示真实条目。生成上下文读取绑定书，仍经既有同步预演、Core 重算和宏事务，不建第二聊天表或扩展管理器。

先纵向验证常驻/关键词（含次关键词逻辑）、WORLD_INFO 正则、before/after/depth 位置、预算与宏副作用，以及 API 修改后的生成/重启/导出。概率随机、sticky/cooldown/delay、包含组、向量检索和未接入位置不能被静默忽略；当前阶段不把这些规则标为已支持。模型上下文大小须来自 Core 的有效预算/预设数据，不能用无限世界书预算代替未知上限。


### 2026-09-08：命名世界书与 raw 单次扫描

本次落地比上一节计划更窄：先完成 **角色定义前/后** 两个位置，不把未实现的深度组合标为支持。

- Rust `tavern_worldbooks` 是命名库，global/character/chat 绑定为版本化记录。CC 嵌入书按 ST `convertCharacterBook` 初始化一次，和角色绑定在同一事务提交；同名加 `(2)` 等后缀，绝不覆盖已有库。无嵌入书的 `extensions.world` 保留未解析引用，缺书明确报错。删除书同事务清除所有引用。完整应用 SQLite 备份包含该库；角色卡导出将**当前主书**覆写到 `character_book` 并保留未知原始字段。额外书/全局书不会被伪装成一份 CC 嵌入书。
- `getWorldbookNames`、global/当前 char/当前 chat 绑定读取是同步投影；异步 rebind、get/create/createOrReplace/replace/updateWith/delete、条目创建/谓词删除和 getOrCreateChatWorldbook 使用现有串行队列与 Core CAS。重名 UID 沿上游碰撞规则分配，加安全整数/有界探测保护。当前库只接受 JS 数组索引键范围 `0..4294967294`；更大 UID 明确拒绝，避免 SQLite JSON 对象重排破坏同优先级激活顺序。条目转换直接选取助手源码，保留 RegExp 关键词、隐含字段和缺省值。异步 updater 不占住队列等待用户代码；并发改书以 revision 冲突拒绝，不能覆盖。
- Web 面板提供实际书目、条目名称/内容/启用编辑和聊天绑定。`render:immediate/debounced` 刷新这个真实编辑器，不修改聊天 DOM。条目高级规则可经公开 API 设置；不能执行的规则在生成时明确拒绝。默认新建 UI 条目选常驻/角色定义前；公共 API 的缺省位置仍沿用上游 at_depth，当前会明确拒绝生成。
- Core 取 canonical 活动历史，经过历史正则后送同一固定 JS 扫描器；浏览器同步预演，Core 有界重算。聊天书→角色书→全局书按源优先级扫描，同源 order 降序，跨作用域去重遵照 ST；主关键词、AND ANY/NOT ALL/NOT ANY/AND ALL 的替换和短路顺序保持。临时输入只作为扫描注入，不插入消息。
- 特别保留上游助手在 `processWorldInfo` 再次 reverse 的实际行为：此 pin 将年代顺序传给期望深度顺序的 ST buffer，因此 scan_depth 从较早一端取值。没有擅自“修正”为最新消息。扫描分隔符、1000 深度上限、正则关键词及 JS 整词边界也依源码。
- 单次扫描使用 ST 默认深度 2、含角色名、大小写不敏感、非整词、非递归、25% 世界书预算。上下文来自 Core 已知预算并扣回复预留；未知预算明确拒绝启用的书。token 边界采用已有 Core estimator，不声称与 ST tokenizer 逐 token 相同。条目内容宏在预算判断前执行；溢出条目不注入，但已执行变量效果保留；ignoreBudget 顺序沿上游。最终内容执行 WORLD_INFO prompt 正则，before/after 内 reverse-order 拼接，只有显式 raw 槽位进入请求。
- Web 计划身份同时绑定 transcript、绑定 revisions、书 revisions。Core 接受后先提交宏效果，再进入既有 prompt hook / Provider / 取消流程。持久化回执只推进变量版本，不覆盖更新的同步写入。
- 当前明确拒绝：世界书 depth/示例/作者备注/outlet 位置、概率非 100、vector、递归延迟、sticky/cooldown/delay、分组、自动命令、触发过滤、装饰器、角色过滤、额外字段扫描；世界书可变扫描事件仍未开放（2026-09-11 节已按真实激活集合接入 `world_info_activated`，`worldinfo_scan_done` 仍明确拒绝）。Persona 书绑定、全局扫描参数设置、旧 lorebook 别名尚未实现。普通发送和助手 generate 的扫描尚未接入；绑定了启用条目时 Core 明确拒绝，避免漏注入。

定向 Core 验证覆盖导入→改条目→实际 Provider 请求、同名隔离、过期 Web 计划拒绝、重启变量/书恢复、原始字段保留导出、删除解绑。Web 验证覆盖实际上游转换、异步 CRUD、关键词短路和溢出前宏效果。完整 Core 540 passed / 7 ignored；Web 23 passed；Flutter 生命周期/UI/国际化合同 34 passed；analyze 与严格 Clippy 通过。APK 运行验收仍以下续证据为准。

本阶段 APK 验证：API 37 / x86_64 的实际 Gecko 调用 `getOrCreateChatWorldbook`、`replaceWorldbook`、`updateWorldbookWith`，再由真实 iframe 按钮执行 raw 生成。确定性 HTTP 端点逐消息核对 `system WORLD:1 → user P:WORLD_KEY → system WORLD_AFTER` 通过，回复 `KEVERA_TEST_OK` 与计数 1 写入原消息 data；编辑器确实显示新内容。强停重启后，聊天书绑定、编辑内容、chat 计数和原消息回复全部恢复，消息数仍为 3，SQLite quick_check 为 ok。此样本仍是合成按钮，不代替完整真实社区卡或真实 Provider/HyperOS 验收。

最终 arm64 APK（release 构建、现有 debug 签名）为 243456941 bytes，SHA-256 `50ceed20f36c6f87b7a6968a6177ce2140ce21ad3def6d8d8c5c36aaffa958e8`，内含 17 个 arm64 原生库及 Gecko，ELF LOAD 与 APK ZIP 的 16 KB 对齐通过。最后 UID 上限回归已通过；模拟器运行发生在加 UID 上限前，两者主链一致，未声称设备运行验证了超界 UID 拒绝分支。


### 2026-09-08：世界书深度组合

沿已固定的 ST `checkWorldInfo` 和助手 `populationInjectionPrompts` 接入 at_depth：激活条目按深度/角色分组，同组按反向 order 拼接，WORLD_INFO 正则使用实际注入 depth。世界书组的宏替换发生在按深度合并之前；随后读取同位置 DEPTH_PROMPT，按 system/user/assistant 插入反向历史，再整体反转。特别保留同深度多角色最终显示为 assistant/user/system 的源行为；不能按 UI 看起来更顺而重排。

深度计数以 canonical 历史及是否存在显式 user_input 槽位为准；不生成新的聊天消息。无 chat_history 槽位时仍扫描并执行激活阶段宏，但不执行组级注入替换，也不加入深度消息。范围 0..10000，非法 depth/role 明确报错。世界书预算仍先于组级替换；组级和最终历史替换后的合计预算失败保留已执行宏效果，经现有事务提交。公共 WorldbookEntry 默认 at_depth 现已能进入 raw 历史集合；其余高级规则和普通生成的未支持限制不变。

Web 回归覆盖组/备注宏阶段计数、多个角色顺序、WORLD_INFO depth 正则、显式/隐式输入、无历史及预算失败。Core 捕获 Provider 请求验证两种输入摆放，重启后计数 6 保留，原始单条 OLD 消息未增加/改写；真实 APK 结果另列。

深度阶段 APK 验证：真实 Gecko 的公开 `replaceWorldbook` 写入 system/depth=1 与 assistant/depth=0 条目，实际 iframe 按钮触发 raw 历史生成。确定性端点核对 canonical 三条历史 → `system DEPTH:1` → `user P:DEPTH_INPUT` → `assistant DEPTH_END` 的角色/内容顺序通过。回复和计数回写原消息，强停重启后 `worldDepth=1`、原消息 `worldbookDepthReply=KEVERA_TEST_OK`、两条编辑内容和消息总数 3 均恢复。

### 下一验收样本：真实社区成品卡

已定位 [bronie-honkai/red-thread-administration](https://github.com/bronie-honkai/red-thread-administration/tree/5bb2190d5ea7b82925dcd5fb7b05258507613c3c)，固定 revision `5bb2190d5ea7b82925dcd5fb7b05258507613c3c`。`dist/诸天红线管理局.json` 是 CCv3 成品卡，单条显示正则含约 300 KB 内联前端，带 63 个世界书条目；其中 62 个启用条目为 before 位置，没有当前未支持的概率/计时/分组/装饰器规则。此结论来自该 revision 的实际 JSON，不代表整卡已通过。

`src/adapters/tavern.js` 的实际消费者明确依赖：同步聊天变量及 updater；`generate({preset_name:'in_use', should_stream:true, max_chat_history:'all'})`；候选/副本/结算生成使用 `overrides` 清空指定字段和历史、`max_chat_history:0`、静默非流式；格式修复用显式 raw order；世界书编辑可使用已有 `updateWorldbookWith`。它还含本地演示输出与浏览器存档回退，验收必须证明实际调用 Core/Provider 和 canonical 变量，不能将演示或镜像恢复算成功。

下一阶段按这份真实依赖推进 helper generate 的预设准备、历史上限、overrides 和流式事件，再运行成品前端的实际按钮与重启。该卡有多人房间功能；验收使用单机路径，不加入或向公共房间发送测试内容。公开源码只保存在验证缓存，未把第三方成品卡或用户预设复制进 Kevera 仓库。其他搜索到的仓库只有初始 UI 或为空，不作为闭环样本。

深度阶段最终验证：锁定 Rust 1.93.1 的 helper 定向套件 24 passed / 2 ignored，Web 24 passed，严格 Clippy 通过。最终 arm64 release APK 为 243457313 bytes，SHA-256 `6f7b56f364f2dcf5df53b98bb61ef632f3fb2d3673c226405b3136303d13bbc4`，17 个内置原生库及 Gecko、ELF LOAD/APK ZIP 16 KB 对齐检查通过；现有 debug 签名与真机未验收边界不变。

### 2026-09-08：历史限制与覆盖参数的共享准备

真实成品卡需要 `max_chat_history` 和 `overrides`。此阶段将参数贯穿 Web → FRB → Core 的准备上下文及最终请求，先开放在 `generateRaw`；普通 `generate` 后续进展见下一节。

- `max_chat_history:'all'` 不截断；有限 number 按上游 JS `slice(0,limit)` 作用于反向历史，随后恢复年代顺序，包含其负数/小数截取行为。先执行所有 canonical 历史的 prompt 正则，再截取，因此 `0` 不会撤销已执行的宏效果，也不删除消息。
- `overrides.chat_history.prompts` 为请求局部纯文本 role/content 数组，替换的是生成上下文。提供数组时绕过 canonical 历史正则，忽略 max_chat_history；空数组还过滤历史集合、跳过最初的角色深度备注设置，保留临时输入的既有放置规则。宏读取的 lastmessage/变量仍来自 canonical 会话，不创造新的聊天源。
- `with_depth_entries:false` 关闭世界书深度组，仍执行世界书激活阶段；单独使用这个字段不会关闭角色 DEPTH_PROMPT。空 author_note 允许用于明确清除当前不存在的作者备注；非空作者备注仍拒绝。
- `world_info_before/after` 覆盖的是扫描后的内容，空字符串移除对应块；扫描中的宏效果照常执行。raw 的角色描述等其他 override 字段尚未开放，不能静默吞掉。选项在 Web 与 Core 校验，绑定同一次预演/重算请求；异步工作不修改当前角色、预设、历史或绑定。

验证：Core 捕获 Provider 请求覆盖 limit=0 和空历史覆盖的输入保留，重启后的宏计数为 9，原单条 OLD 消息不变；Web 26 项通过，包括请求参数捕获后不受调用方修改影响、截断前正则、空覆盖跳过正则、负数 limit、非空覆盖优先级和覆盖世界书时宏仍执行。FRB 已重生成，Flutter analyze、Core helper 24 passed / 2 ignored 通过。该参数阶段尚未更新 APK 运行证据；上节 APK 哈希对应深度阶段。

### 2026-09-08：generate 的共享输入与原生预设字段覆盖

`generate` 和 `generateRaw` 共用同步输入宏 → 空输入处理 → USER_INPUT prompt 正则 → Core CAS 提交。Web 在首次异步等待前捕获输入和覆盖对象；Core 独立调用时自行准备，收到内部 input_prepared 标志时不重复执行。公开 API 不接受该内部标志。停止发生在变量队列屏障期间，已经可见的宏写入仍提交，生成不会发往 Provider。

当前 `generate` 新增 `preset_name:'in_use'`、`max_chat_history:'all'`，以及原生 Kevera 预设中的 `char_description`、`char_personality`、`persona_description`、`scenario`、`dialogue_examples` 请求级覆盖。空字符串清空对应内容；示例复用 Core 既有解析器。字段只修改本次 PromptConfiguration，交由现有 PromptAssembler、预算与上下文摘要流程处理，不转换为 raw order，不修改角色原始 JSON、预设绑定或 canonical 历史。scenario 覆盖替代原生配置中的场景输入，避免同一请求重复注入；系统提示与 post-history 指令不属于这些覆盖字段。

兼容界限：ST 导入预设的上述字段覆盖仍明确拒绝。固定 Helper 的 handlePresetPath 传入 `Scenario`，固定 ST preparePromptsForChatCompletion 解构 `scenario`；personaDescription 也不是该 ST 函数的直接输入，ST 从宿主 persona 设置读取。不能只换字段名并把原生路径的测试当成上游预设兼容。后续须结合 getPromptCollection → preparePrompt → 源字段替换的实际宏执行顺序接入。普通 generate 的数值历史上限、history/worldbook overrides、非当前命名预设、should_stream:true 仍拒绝；启用世界书或尚未实现的历史正则依赖也仍拒绝。

下一实施范围保持真实成品卡依赖：将原生预设的世界书、历史覆盖与裁剪接入同一次 Core 准备，再补流式清理与事件；ST 导入预设单独对齐其准备顺序。流式不能直接透传 delta：上游 StreamingProcessor 对增量执行 cleanUpMessage、临时 Markdown 平衡，并在最终回调再次发 full/incremental 事件；ended 使用清理后的文本，而 generate() 返回其保留的原始 result。这些差异必须有回归证据后再开放。

本阶段验证：Core Tavern 定向 26 passed / 2 ignored，全 Core 543 passed / 7 ignored，Web 27 passed；严格 Clippy、Flutter analyze 与 diff 检查通过。新回归捕获了实际 Provider 输入、字段清空、示例角色文本、原生卡 system/post-history 保留；重开 Storage 后原角色配置和单条历史均不变。未运行真实成品卡按钮，也未更新 APK；最近 APK 运行证据仍是深度阶段，不能据此宣称真实卡或流式已打通。

### 2026-09-08：原生预设的历史覆盖与来源边界

继续接入真实卡所需的 `generate({max_chat_history:0, overrides:{chat_history:{prompts:[]}}})`。该参数不创建、删除或替换存储中的消息，仅选择本次请求的 canonical 上下文；仍走同一 Core PromptAssembler、预算和独立 helper generation。临时 user_input 保留为本次输入，不写入聊天。

- 原生预设接受有限数值上限，按反向历史的 JS slice 语义选择最新消息，保留负数与小数截取行为。显式 prompts 数组优先于上限；空数组保留临时输入。角色仍限 system/user/assistant，内容为纯文本。
- 原生 helper 历史支持 Core 已有静态字段宏；需要变量效果或其他未实现宏的历史明确拒绝，Provider 不接收未经执行的占位符。canonical prompt 正则依赖仍由原有严格检查拒绝，不能在 limit=0 时跳过其本应执行的效果。
- 助手的全部历史使用 canonical 消息，不用原生聊天摘要替代；普通聊天仍使用其原有摘要。显式替换/限制历史时，还排除从原会话派生的 Scene State 快照，以免把被排除的上下文重新注入。摘要、快照、消息的持久化数据均不变。
- 临时覆盖消息没有数据库 ID；Prompt 检查使用 Custom 来源，而非伪造 Conversation ID。真实消息继续携带原始 ID。仍不支持 ST 导入预设的历史准备、普通 generate 世界书、历史变量宏效果和流式；这些边界没有因数值/数组参数可接受而开放。

验证：Provider 捕获验证原生普通聊天包含保存摘要，但 helper 默认/全部历史包含原消息；0、1.9、-5、空覆盖和覆盖优先于 max=0 的输出均正确，原生静态字段宏得到展开。未实现的历史变量宏导致显式错误且未调用 Provider。关闭并重开 Storage 后，8 条 canonical 消息及保存摘要逐项相同。全 Core 544 passed / 7 ignored，Tavern 定向 27 passed / 2 ignored，Web 28 passed，严格 Clippy、Flutter analyze 通过。本阶段未更新 APK，也尚未证明真实社区卡按钮闭环。

下一步将上述 native preset 请求接入世界书扫描及其变量效果提交。复用已验证 scanner 和版本检查，保持世界书覆盖在扫描之后执行；不能因为真实卡传空字符串就跳过激活阶段。完成这条依赖后再接 StreamingProcessor 的真实输出清理和事件顺序。

### 2026-09-08：原生预设的世界书准备与同步效果

原生 generate 现在复用 raw 的 Web 同步预演 → Core 同源计算 → transcript/世界书/变量版本核对 → global/chat 原子提交 → generation prompt hook 流程。内部 historyContext 的 orderedPromptsJson=null 表示预设准备；公开脚本 API 仍只有 generate/generateRaw。没有新增聊天源、网络后端或扩展管理器。

扫描使用受限的同一个世界书 scanner，canonical 历史 prompt 正则先于历史截取执行；显式 history.prompts 跳过原历史正则。creator_notes 与角色深度字段的 base 读取、世界书临时输入扫描也共享原有顺序。即使 world_info_before/after 被覆盖为空，已执行的变量效果仍会提交；之后的错误或取消不回滚它们。预设历史从同一准备结果接入 Core 组装器，不再二次读取并截取一份未经正则处理的历史。未实现的历史变量宏、预设深度注入仍明确拒绝。

原生预设放置规则：world_info_before 在请求开头；world_info_after 位于已启用的 chat_history 锚点前，无该锚点时在剩余历史前；无显式布局时放在示例/历史前。Core 的临时 PromptConfiguration 保存扫描结果，参与原有预算检查，不创建伪造模块 ID 或写入保存的预设。ST 导入预设的世界书 marker/准备顺序仍待接入，不能把这些原生放置规则宣称为 ST 预设等价。普通发送的世界书与 source-ingestion 正则仍未开放。

回归同时验证原生生成中的世界书宏、历史正则写入、creator_notes 效果、空世界书/空历史覆盖，以及过期计划拒绝。Provider 收到实际注入文本；重开 Storage 后 count=2、regexCount=1、notes=2，原消息和绑定不变。Web 也验证取消等待回执时已可见的世界书写入保留。此前测试的私有首事件改为 history_prepared 后再 started；内部 input_prepared 不阻止后续独立的世界书临时输入宏阶段。被拒绝的预设深度注入仍保留此前 base 阶段的写入。

阶段检查：全 Core 545 passed / 7 ignored、Tavern 28 passed / 2 ignored、Web 29 passed、严格 Clippy 与 Flutter analyze 通过。x86_64 debug APK 已构建并安装到专用 API 37 模拟器，开始导入未改动的社区成品卡；此处尚不记录真实卡按钮成功，也未更新 arm64 release APK 验收。

真实卡导入后的入口检查发现：CharacterHomePage 的“Start Chat”调用 createConversationWithProfile，仅绑定角色，未插入已有 first_mes，导致原卡启动标记缺失。现改用已有 Core createCharacterChat，并在有开场白时选择第一个；无开场白仍创建空聊天。没有改动已创建的空会话或卡 JSON。对应 widget 测试覆盖有/无开场白，8 项通过；继续以新 APK 验证原卡入口。

### 2026-09-08：未改写社区卡的原生按钮、画面与重启

使用上文固定 revision 的“诸天红线管理局”成品 CCv3 JSON，通过 Android SAF 原样导入。CharacterHome 的新聊天现在由已有 createCharacterChat 插入 `【诸天红线管理局·启动】`；在助手面板明确开启该角色的显示正则后，原卡 HTML 启动。使用单机模式，不加入公共房间。默认三本候选是卡片本地种子，不作为生成证据。

实际按钮路径为“剧本池 → 生成新剧本 → 原创 → 生成一本并入池”。首次通过真实 DOM 按钮调用，随后在修正渲染后的 APK 中使用 Android 原生触摸再次调用；请求经 Gecko → 固定 native bridge → Flutter → Rust generation → 本地确定性 HTTP Provider。两次请求均为 system/user/system 三条文本，首尾分别严格等于原卡 system_prompt 和 post_history_instructions；临时输入包含卡片组装的本次任务。模型文本由测试服务返回，不是卡片 demo。原卡自行解析 redline_dungeon、校验并写入 chat 变量，库存实际从三本到四本再到五本，原生画面显示“钟楼来信 1/2”。

强停后复制 app 私有 `files/kevera.sqlite3` 及 WAL/SHM，确认同一个 canonical 会话的 `tavern_variables` 包含五本库存，两次生成的 opening 各 912 字且内容哈希相同；两条 generations 均为 tavern/completed，user_message_id/assistant_message_id 均空。canonical 消息仍只有原始 assistant 开场白。重新打开应用后，Core 的 getVariables 投影和原卡实际剧本池恢复已有库存。原卡 adapter 在存在 helper getVariables 时从它读取会话，即使无值也不会改从浏览器镜像读档；SQLite 证据与此读取路径共同区分浏览器镜像回退。

这次实跑暴露并修正两处渲染问题：默认 AndroidView 纹理路径曾在 DOM 更新后仍显示旧封面，现使用 PlatformViewLink/AndroidViewSurface 与明确的 Android hybrid composition，让 Gecko 的 SurfaceView 直接参与原生合成；浏览器区放在 Flutter SafeArea 内。该选择依据[Flutter 平台视图文档](https://docs.flutter.dev/platform-integration/android/platform-views)和项目实际 SDK 的 initExpensiveAndroidView 实现，不使用持续 invalidate/定时器假刷帧。iframe ResizeObserver 回调的高度写入移到下一动画帧，值相同不再写入，并在 pagehide 清理；实跑不再出现 ResizeObserver loop 错误。

同时复用上游 replaceVhInContent：将 min-height 中的数值 vh 转为 `--TH-viewport-height`，在卡片执行前设置并随 native viewport resize 更新。原先重启后卡片被 200px 初始 iframe 视口限制，此后按真实宿主高度渲染。普通 height/vh/dvh 保持上游原有处理范围，不对所有 CSS 单位或动态外链样式做额外改写。Flutter 外层仍不是 ST DOM；卡片内是真实 Gecko DOM，未添加伪造的 ST 设置节点。

验证材料位于 `/home/ss/.cache/kevera-tavern-validation/`：`community-provider.log`、`community-sqlite-before-restart.json`、`community-sqlite-after-native.json`、`community-pool-restored.png`、`community-native-generation.png` 及对应构建日志。Web 30 项通过，Flutter analyze 通过。此阶段为 x86_64/API 37/debug APK 验收；arm64 release 仍是前文深度阶段产物。测试 Provider 返回固定文本且不执行真实模型输出预算，不能替代真实服务与 HyperOS 设备证据。这张卡的该按钮只保存聊天变量；完整故事按钮的 should_stream:true、完整消息更新消费链及其余未开放 API 仍待完成，不把这一子路径说成全卡或总目标完成。

最终 debug APK 重启检查恢复五本库存；`community-final-restart-rdp.json` 中两条新增 opening 长度均为 912，status 为空，竖屏视口与 iframe 高度均为 787 CSS px，原生底部按钮结束于系统手势区上方（见 `community-final-restored.png`）。横竖屏切换会更新 `--TH-viewport-height`（787 → 305 → 787），变量仍为五本；卡片自己使用的 height:100vh/dvh 仍相对 iframe，横屏可能保留较高内容并滚动，并未宣称所有视口单位都被改写或强制缩屏。隐藏面板后实际 Flutter 聊天页正常可见；再打开时 host/iframe performance.timeOrigin 均不变，未重建页面，库存和界面状态保留。

本阶段最终 debug APK SHA-256：`ed91c1466e12dab5d9858f25aedbe06d52d1eb527d789de61298d28e809bd76e`。验证结束已关闭专用模拟器和本地测试 Provider，保存其数据与日志供后续阶段继续。

### 2026-09-08：流式清理与 Core 输出回执

`should_stream:true` 接入固定上游 StreamingProcessor 的文本行为：full 事件携带原始累计文本，incremental 使用 AI_OUTPUT source 正则和输出清理后的增量，再补齐不成对的星号、引号、代码围栏；终结时仍发一次 full/incremental，再以清理后的全文发 before_end/ended，而 generate 的 Promise 返回原始全文。流式 before_end 监听器对临时对象的修改不改变 ended/返回值；非流式继续保留其不同的同步修改行为。native Provider 的 chunk 仍先归一为 Core 事件，不把协议交给 Web。

输出清理复用 ST cleanUpMessage 的 Chat Completion 默认路径：去除逐行尾随空格、错误用户名及其后文本、endoftext 后文本、角色名前缀，执行生成文本 Markdown 空格修正并 trim。AI_OUTPUT source 正则在格式修正前实际运行，promptOnly/markdownOnly 规则不会混入；不自动把模型正文中的所有宏当指令执行。ST 全局 power_user 配置尚未导入；当前固定为上游默认的 trim_spaces/auto_fix_generated_markdown 开、name display 关，无自定义停止串/prompt bias/句尾截断，也无 instruct/group-chat 状态。不能把这些宿主默认值宣称成所有 ST 个性化清理设置均兼容。

Web 在事件前同步预演正则变量效果，复用现有有序队列；Core 用同一受限 JS 源码重算、核对 global/chat 版本和结果，事务提交后仅确认版本，避免覆盖之后的乐观写入。与 input 相同，已执行的输出宏提交不依赖生成仍活跃，取消不回滚已观察到的效果。Core 在 Provider 流结束后等待一次带 request_id 的输出队列回执，再持久化 completed 并发终态；错误/过期回执不完成任务。输出清理失败会取消 Provider 并持久化 failed；用户取消仍是 cancelled。Flutter 跟踪依赖 Web 输出的生成，在宿主断连/销毁时取消，避免无接收者的终结等待。

当前验证：Web 32 项通过，其中新增真实共享清理函数的 full/incremental/ended/Promise 差异和取消期间版本确认；Core 终结回归覆盖完成、取消、清理失败、错误 request_id、重复宏计划拒绝与数据库重开。全 Core 546 passed / 7 ignored、严格 Clippy、Flutter analyze 通过。新 debug APK 已构建，真实社区卡故事按钮的 APK 验收正在继续；尚未以这些定向检查宣称完整故事路径通过。

APK 实跑现已完成：未改写社区卡从现有池随机选出“钟楼来信 2”，通过原卡选择/确认进入押注阶段，原卡调用 writeDungeonWorldbook 成功；锁定押注后，原生触摸“推进下一轮”使用 should_stream:true。测试 Provider 收到六条 canonical 请求消息，返回 371 字符带 content 标签文本，原卡存档为 352 字正文。记录到 started → 九对 full/incremental → 最后一次重复 full/空 incremental → before_end → ended；原生截图在第二次 full、尚无 ended 时显示部分正文与 Stop 按钮，证明并非只有末尾整段更新。

共完成两轮故事；第三次在两次 full 后用 Flutter Stop 取消，Provider 连接中止，未发成功 ended，原卡恢复第 2 轮。SQLite 中保留 912 字开场和两段各 352 字故事，最新 generation 为 tavern/cancelled，其余四次（两次剧本生成、两次故事生成）为 completed，均没有自动创建 user/assistant 消息。强停重启后 helper 投影中的轮次、故事数组和池数量与取消后逐项相同，真实卡界面恢复第 2 轮。这张卡仍把故事存在 chat 变量中，不能冒充另一个真实卡的 setChatMessages 消费链。

证据：`community-story-first-rdp.json`、`community-story-midstream.png`、`community-story-before-cancel.png`、`community-story-cancel-rdp.json`、`community-story-sqlite.json`、`community-story-restored-rdp.json`、`community-story-restored.png`，以及 `stream-provider*.log`。以上真实卡实跑 APK SHA-256 为 `16d9d26d96bea05d8cab0c9dea2e5974c47fd594d9cd0bbd6fd0c326a3817839`。仍为 API 37 模拟器与本地确定性 Provider，不是外部真实模型或 HyperOS 真机验收。

收尾的异常回归还补齐：输出清理的较晚正则抛错时，之前已经执行的宏写入同步可见并提交，再令生成失败；不发成功 token，不把已生效的写入丢掉。共享 Core/Web 函数都验证 count=1 重开可恢复，Web 队列在成功提交这些部分效果后仍可使用。这个异常分支改动发生在上述 APK 实跑之后，需与后续构建身份区分。

异常分支补齐后的最终检查：全 Core 547 passed / 7 ignored、Web 33 passed、严格 Clippy、Flutter analyze、git diff --check 通过；FRB 已按新增的薄 output command 接口重生成。原卡和用户预设源文件没有修改，通用扩展安装/更新功能没有加入。验证结束后已关闭专用模拟器与本地测试 Provider。

异常分支补齐后重新构建的 debug APK SHA-256：`0252b9a0179a5789806a0a33ed120bd14c28c70277448bbe76d1e61471db709f`，673627538 bytes；该最终构建通过，异常路径的证据为上述 Core/Web 回归，真实卡 APK 实跑对应前述 `16d9d26d...` 版本。

### 追加阶段：创建消息的末尾追加路径

`createChatMessages([{role, message, data?}], {insert_at:'end', insert_before:'end', refresh})` 接入现有 `messages/message_parts/tavern_variables`。缺省位置为末尾；`insert_at` 依上游优先于 `insert_before`。新消息完成态、独立 UUID、无 generation_id，不调用发送或生成函数。批量消息及其 data 同一事务提交；所有角色先后处理中的失败回滚整批；入口持有现有 conversation reservation，校验 runtime epoch 和 transcript fingerprint。保留原文空白，不改旧消息/附件/摘要覆盖前缀；纳入现有搜索索引和聊天活动时间。

支持 user/assistant/system；data 省略时保留未初始化状态，显式 `{}` 则初始化。自定义 name/extra、`is_hidden:true`、数值位置/中间插入仍明确拒绝。native Core 数据域没有 ST 的任意 extra/swipe_info 字段，此阶段没有创建假的元数据存储。不能由创建成功推导其他 message mutation API 已完整实现。

创建 Promise 等待 Core 提交，随后仅向共享投影追加新 UUID 及其变量，不以完整回执覆盖旧楼层、聊天变量或后续乐观写入。并发创建与 set/变量写入共用原有有序队列。默认 `affected` 在持久化后为每个新楼层依次 await `MESSAGE_SENT`（user）或 `MESSAGE_RECEIVED`（其余），参数为实际新楼层索引和 `extension`，再发送对应 rendered 事件。`none` 不发这些事件；`all` 走完整刷新，沿用普通 ST 路径的刷新分支。此处修正上游普通 surface 批量追加时 `insert_before - converted.length + index + 1` 的偏移错误，返回/事件中的楼层号始终对应真实 transcript；不照搬错误索引。Kevera 常规发送入口仍未提供完整 ST sent/received 事件链，本阶段事件支持限定助手创建入口。

验证：新增一个 Core 回归验证批量失败回滚、未设置/显式空变量、canonical 消息与 UUID、陈旧 transcript/epoch 拒绝、关闭重开及零额外 generation；一个 Web 回归验证入参捕获、创建回执不覆盖后续旧楼层写入、队列顺序、持久化后事件和无副作用参数拒绝。当前 Core 全量 548 passed / 7 ignored；Web 全量 34 passed；FRB 已重生成，strict Clippy、Flutter analyze 和 diff 检查通过。APK 行为证据另列，不能用这些测试替代真实卡验收。

APK 新增消息验收：debug x64 SHA-256 `4c1d2aedc9fcbfb22b29c6f1ce3b5b6b3d268dbc69779069e4b5c62ed6def182`，673,630,289 bytes；专用 `codex_tavern_api37` 模拟器。既有合成测试聊天 `ba5b13b7-5122-4239-ad2d-fdf4644dd422` 的 iframe 中临时加入验收按钮（没有修改用户预设或社区卡文件），真实 Android 触摸后调用原公开 API：读取 chat.createdFloors → generateRaw → createChatMessages(user + assistant/data) → 同步更新聊天变量 → setChatMessages 更新新增回复并充当提交屏障。确定性 HTTP Provider 收到请求、返回 `KEVERA_TEST_OK`；生成记录 tavern/completed/null message IDs。新增 user `62e7c6b2-ca26-4764-bd8e-7d66516fb620` 和 assistant `42dc14b7-b5a5-4323-9594-6d116381c9e7`，后者正文 `KEVERA_TEST_OK / APPENDED`，楼层变量与聊天变量 createdFloors 均为 1。事件按 sent(3), received(4), user-rendered(3), character-rendered(4) 记录；Flutter 主聊天真实显示新增两楼。

强停后复制 SQLite/WAL/SHM，原有三条 canonical 消息逐字段不变，总数为五；重新启动，Flutter 仍显示新增楼层，Gecko 同步读取同样正文和变量，临时验收按钮已消失，说明恢复不依赖旧 realm。证据在 `/home/ss/.cache/kevera-tavern-validation/create-native-rdp.json`、`create-native-chat.png`、`create-native-sqlite.json`、`create-restored-rdp.json`、`create-provider.log` 和 `create-restart/`。结束后停止本任务模拟器及测试 Provider。此处仍是合成用例和确定性 Provider；公开社区卡只变量存档的实际路径、真实卡消息闭环缺口、HyperOS/真实模型未验收的界限保持不变。

同一源码的 arm64 release APK 已更新：`build/app/outputs/flutter-apk/app-arm64-v8a-release.apk`，243,657,081 bytes，SHA-256 `a63c0b1db2e0aa82b6b84283a5b80de84c79f1ea95ead1e3d54d1d803572cf2c`。包内只有 arm64-v8a，含 Gecko `libxul.so`；17 个 native libraries 的所有 PT_LOAD 对齐至少 16 KB，ZIP 16 KB 页面对齐检查通过，助手/ST/QuickJS 等许可仍在 assets 内。证据 `create-release-build.log`、`create-release-inspection.json`、`create-release-zipalign.log`。本次实际交互在 x64 debug APK，arm64 包仅构建及打包结构验证，仍未声称 HyperOS 真机通过。国际化生成及现有硬编码契约测试 6 项通过；未新增产品静态文案。

### 默认 raw 提示词准备

下一步按上游九个默认槽位补齐 generateRaw 缺省 order，公开 builtin_prompt_default_order。需要同时补上 getCharacterCardFields 的 eager 宏阶段：system → mesExamples → description → personality → persona → scenario → jailbreak → depth → creatorNotes → firstMessage → alternateGreetings；原字段先求值，再覆盖或过滤，副作用不能因省略槽位而跳过。这也纠正先前只计算两次 depth / 一次 creatorNotes 的不完整假设：普通路径还会在 eager fields 中各计算一次。

继续采用锁定 ST 默认 host settings（prefer_character_prompt/jailbreak=true、collapse_newlines=false、persona_position=IN_PROMPT），不冒充导入了全套 power_user。实际非空示例对话保留 example_user/example_assistant 的 named system 消息；后续阶段已补齐 canonical、钩子和 OpenAI Chat Completions 的 name 路径。其他协议尚未映射，仍明确拒绝，详见下节。

实现与定向验证已完成：省略 ordered_prompts 时 Web 捕获上游九个默认槽位送入 Core，五个字段 overrides 已接入；空示例及实际 named 示例槽位均可通过；名称映射的协议限制见下节。选中字段使用实际 token estimator 占用 raw 历史预算，最终仍由 Core 总预算校验。原生 Kevera 预设未配置 ST 的 new_chat_prompt/send_if_empty 时对应值为空；导入 ST 预设使用其实际值。这是明确的宿主配置映射，并非加载完整 ST 全局设置。

新增 Core 回归核对 Provider 实际 canonical 内容、未入选的 system/jailbreak/greeting 宏副作用、失败前变量提交和重启恢复；Web 回归核对 eager field 顺序、原 persona 设置门控、override 不再展开以及失败前副作用。原 depth/notes 回归按源码增加的 eager 调用更新。Core 全量 549 passed / 7 ignored，Web 全量 35 passed，strict Clippy、Flutter analyze 和 diff 检查通过；本阶段无 public FRB 类型变更。

APK 默认 raw 验收通过：x64 debug SHA-256 `8a42d1d0a8976d4d7a077965e197dd110570595f013e1c07b7d715625db14c8e`，673,630,289 bytes。专用 API 37 模拟器内，原合成测试会话 iframe 的临时按钮直接调用 `generateRaw({user_input, max_chat_history:0, overrides})`，完全省略 ordered_prompts。字段 override 保留 description、其余清空并以空 prompts 排除历史；确定性 HTTP Provider 实际收到 `[system: RAW_DEFAULT_DESCRIPTION, user: P:KEVERA_DEFAULT_RAW]`，回复 RAW_DEFAULT_OK。按钮写 chat.rawDefaultRuns=1，并通过 setChatMessages 更新现有第 4 楼及其变量；Flutter 原聊天页显示新正文。

强停复制 SQLite/WAL/SHM 验证：消息数仍 5，所有消息 UUID 不变，前四条逐字段不变；末条 `42dc14b7-b5a5-4323-9594-6d116381c9e7` 正文 RAW_DEFAULT_OK，楼层及聊天 rawDefaultRuns=1。生成记录 tavern/completed/null message IDs。重启后的 Flutter 与 Gecko 读取一致，临时按钮消失，宿主没有错误状态。证据：`/home/ss/.cache/kevera-tavern-validation/raw-default-button.js`、`raw-default-provider.log`、`raw-default-native-rdp.json`、`raw-default-native-chat.png`、`raw-default-native-sqlite.json`、`raw-default-restored-rdp.json`、`raw-default-restart/`。这验证默认 order 的 APK 通路；不是新的真实卡或真实 LLM 验收。专用模拟器和测试 Provider 已停止。

当前 arm64 release 同步更新为 243,641,485 bytes，SHA-256 `1c3790aec74c7757ec1ad3fb19693688a1fa343b6abcfc4f546bea495e3aabeb`。仍只有 arm64-v8a 的 17 个 native libraries，包含 Gecko libxul；所有 PT_LOAD 至少 16 KB 对齐及 APK ZIP 16 KB 对齐通过，许可文件仍打包。证据 raw-default-release-build.log / raw-default-release-inspection.json / raw-default-release-zipalign.log。该包未在 arm64/HyperOS 真机运行。

### Named 示例消息

raw 示例对话在现有 CanonicalMessage 请求 DTO 中增加可选 name；这不是持久消息域的新副本，也不增加数据库表。沿 parseExamples → raw assembly → GENERATE_AFTER_DATA → Provider 保留 name，命名 system 消息不能参与普通连续 system 合并，预算包含名字长度。OpenAI Chat Completions 直接序列化 name（[官方参数定义](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create)）；现有 Responses/Gemini/Claude 适配器在对应语义尚未映射前明确拒绝命名消息，不能把名字写入正文或静默丢弃。验证同时覆盖 wire JSON、钩子往返、预算和不支持协议的失败路径。


本阶段已验证：Core 554 项通过、7 项既有忽略；Web 35 项通过；严格 Clippy、Flutter analyze、本地化 6 项检查及 diff 检查通过。测试覆盖双角色解析、名称预算临界值、named/new-chat 的 system 合并屏障、默认槽位仅放置一次、生成前钩子名称往返和协议拒绝路径。同步预演、Core 重算和最终预算均计入名称；空内容示例仍按上游 setName 阶段占用预预算，最终 wire 过滤空消息。

API 37 / 16 KB x64 模拟器中，已有合成 iframe 的临时原生触摸按钮调用默认 generateRaw，HTTP 捕获依次为：system `NAMED_DESCRIPTION`；system/name=example_user `NAMED_USER_EXAMPLE`；system/name=example_assistant `NAMED_ASSISTANT_EXAMPLE`；user `P:KEVERA_NAMED_INPUT`。P: 来自已有输入正则。响应 `NAMED_EXAMPLES_OK` 更新原第 5 条消息，chat.namedExampleRuns 和该楼层 data.namedExampleRuns 均为 1。SQLite 的 5 个 UUID 和前 4 条内容未改；generation 为 tavern/completed，user/assistant message ID 均为空。强停重启后 Flutter 与 Gecko 读取结果一致，临时按钮消失。本用例验证的是合成前端路径，仍不能替代未修改真实卡的消息更新闭环。

证据在 `/home/ss/.cache/kevera-tavern-validation/`：`named-provider.log`、`named-native-rdp.json`、`named-native-sqlite.json`、`named-restored-rdp.json`、`named-restart/` 和 `named-native-chat.png`。提供端为确定性 HTTP fixture，无真实 LLM 结论。

当前构建产物：x64 debug APK 673628501 字节，SHA-256 `a2b5b1cd98a8e47887acf61d6118c830ced34f2ff7f73a6d4af0877d9fc839c9`；arm64 release APK 243657893 字节，SHA-256 `e6a55f4908eb48b4694461f4ae2bcac06cc9482c4f89badd52e6c02bdb11b7e0`，包含 Gecko/libxul 和许可，17 个 arm64 原生库 ELF/ZIP 16 KB 对齐通过。release 仍为本地 debug 签名，未发布、未做 HyperOS 真机验收。


### 真实消息闭环样本的进一步核对

新增候选 [Cyberpunk2077](https://github.com/linxin1925/tavern_helper_template/tree/5ef30d34fe02951fc637db5ae24570dba64ce078/src/Cyberpunk2077) 已固定源码 revision。角色创建界面 App.vue 的“自定义出身”路径包含 getVariables、generateRaw、replaceVariables、createChatMessages 和 triggerSlash('/trigger')，满足寻找消息闭环消费者的条件。卡片使用远程加载的角色创建 HTML、MVU、变量结构、出身选择器和变量兜底脚本，并绑定 67 项世界书。未修改或执行卡片中的提示词指令。

当前不能把此卡作为已兼容样本：界面启动等待真实 Mvu 和 message.stat_data；MVU revision `61010dab47bc3a08a1b626320bf7fc8c9573eca4` 源码直接依赖 SillyTavern.chat/saveChat、extensionSettings/saveSettingsDebounced、ST 面板与聊天生命周期事件。getTavernHelperVersion 仍缺失，/trigger 基础入口已在后续阶段接入，但完整普通生成前事件和提示词依赖仍需补齐；不能靠返回成功或注入空 Mvu 对象绕过。源码缓存仅用于依赖核对，未复制进产品或 Git；这项发现保留为真实兼容缺口。


第二个真实消费者 [MGQ v4 frontend](https://github.com/ddfffss/mgq-v4-frontend/tree/bc6804b18c38827521d159256b0fc84802294321) 的发布 bundle 也直接使用 createChatMessages → triggerSlash('/trigger')；开局还调用 setChatMessages(0, refresh:none)。它同时依赖真实 Mvu/MGQController 和 ST 对象，不能把仅加载 HTML 当作可运行。核对文件位于缓存 `community-mgq/mgq-v4.js`、`message-loader.html`，只读获取发布源码，没有复制角色内容或资源到产品。

#### 下一阶段：已有历史上的正常生成入口

[锁定 ST slash-commands.js](https://github.com/SillyTavern/SillyTavern/blob/8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8/public/scripts/slash-commands.js#L4986) 的 triggerGenerationCallback 默认立即返回空 pipe，await=true 才等待生成完成；它清空输入草稿后调用 Generate('normal')，没有再次创建用户消息。忙时先有界等待解锁。助手 triggerSlash 返回该命令的 pipe，错误应传播。

现有 Kevera start_generation 强制非空输入并写入 user + assistant；retry_generation 要求既有 assistant 目标。两者都不能直接代替 /trigger。最小实现应在既有 GenerationSession 内增加“从当前 transcript 生成下一条 assistant”的入口：Rust 事务只追加 assistant 与 generation，复用现有 prompt/provider/cancel/terminal persistence；Flutter 继续通过既有观察流显示，Web 只转发命令和等待真实事件。需要校验 epoch、当前会话、排队变量/消息写入、忙时行为、终结错误和 iframe 关闭，默认非等待与 await=true 的差异必须实测。slash 的其他命令、组合/管道和群组参数未实现时继续明确拒绝，不建立通用命令或扩展安装框架。原生普通生成中的世界书、ST 事件顺序仍需随该入口补齐，不能通过直接绕过现有拒绝分支来宣称成功。

本段记录候选核对阶段；当时尚未实现 /trigger。后续实现和 APK 证据见下节，不据此扩大整卡兼容结论。


#### /trigger 默认入口实现进度

已接入单条 `/trigger` 及 `await=true/false`（同时接受 ST 布尔值 on/off、yes/no、1/0），另保留 triggerSlashWithResult 别名。默认 Promise 立即返回空 pipe，真正操作在后续任务先 flush 既有变量/消息队列；await=true 等待真实 Core 终结、消息投影刷新与接收/渲染事件。其他 slash 命令、组合/管道和群组参数明确拒绝。Core 的 busy 等待上限为 10 秒，不持锁等待，之后仍忙则明确报错。相较 ST 超时 toast 后返回空串，Kevera 保留结构化失败；默认非等待调用也由面板显示失败，不伪装成功。

新增事务只追加 assistant 和 kind=trigger 的 generation，不设置 user_message_id，全部既有消息按历史原序投影；既有 user 内容、附件和变量保持原样。generation 使用原有正常 prompt/provider/tool/cancel/terminal pipeline 和 Flutter 观察流，操作分类仍为正常 send，不走 helper.generateRaw、不复制用户消息。生成由 Rust 原生会话拥有，助手 stopAllGeneration 不会取消它；离开 iframe 不终止已启动的原生生成。Flutter 在实际 Started 通知清空自己的输入草稿，没有构造 #send_textarea 假 DOM。

成功或已持久化的取消/失败回执先刷新同一 canonical snapshot，再按实际 UUID 定位楼层，await MESSAGE_RECEIVED(index, 'normal') 后触发渲染事件；等待回执若有错误再向调用者抛出。持久化失败不冒充保存成功，也不以旧 SQLite 覆盖 Core 的实时错误展示。完整 ST 普通生成事件链、真实 worldinfo_entries_loaded 扫描事件和其他依赖仍未接通，依赖相应缺失能力的卡仍会明确报错；此入口不代表 Cyberpunk/MGQ 或完整 slash 已兼容。

Core 全量 555 项通过、7 项既有忽略；新增专项覆盖已有 user、busy 等待、epoch、完成/取消、楼层变量和重启恢复。Web 37 项通过，包含默认/await 返回差异、提交屏障、组合命令拒绝、错误传播和取消后的投影刷新。APK 行为验收待本阶段构建后进行。


首次 /trigger APK 实跑已证明只生成一条 assistant、变量/消息写入正常，但发现普通 Flutter 刷新抢先发出 CHARACTER_MESSAGE_RENDERED，真实顺序不符合要求，因此未作为通过证据。修复采用 Web 临时待处理计数：命令进入 Core 后，普通快照刷新（包括已发出的快照请求）延后到命令终结；命令自己合并快照、await 接收/渲染监听器，再放行普通刷新。计数不承载聊天业务数据，也不替代 Rust generation。终结的取消/失败/中断消息允许渲染已保存 HTML，生成中仍不执行不完整前端。正在重跑原生时序与取消用例。


事件顺序修复后的 APK 实跑已得到 received(1, normal) → rendered(1, normal) → resolved，且只有一条 user、一条 assistant；接收监听器写变量在 await 返回前生效。随后长生成取消测试发现通用 bridge 的 15 秒请求超时错误地截断 awaited trigger。本次仅对 trigger 等待移除传输计时器，继续由 Core 终结或真实断连结束；其他普通读写保留超时。新增 Web 回归在触发普通读取超时后验证 trigger 仍待处理、可接受后续持久化回执。Web 当前 38 项通过；长于 15 秒的原生取消正在重跑。


长于 36 秒的原生取消已通过，接收/渲染事件顺序、取消错误、partial HTML 和监听器变量均正确。HTTP 捕获进一步发现原入口把“最后 user ID”传给 normal send 的新输入投影，导致旧 user 被移动到历史末尾。已改为 trigger generation 的 user_message_id=NULL，让全部既有消息保持历史原序；新增包含两对 user/assistant 的 Provider 捕获回归，避免只有一条 user 的测试漏掉此错误。该根因与普通 send 的新输入语义不同，不能通过重新排序 Web 消息修补。


/trigger 本阶段最终验收：Core 556 项通过、7 项既有忽略；Web 38 项通过；strict Clippy、Flutter analyze、本地化 6 项和 diff 检查通过。最终 x64 APK 上 HTTP 捕获顺序为 system → 原 user TRIGGER_NATIVE_INPUT → 原 assistant TRIGGER_NATIVE_OK PERSISTED；native 接收/渲染/等待返回顺序为 received(4, normal) → rendered(4, normal) → resolved。旧 4 条消息全文、变量和顺序不变，只新增第 5 条回复。SQLite 最新 generation 为 trigger/completed、user_message_id=NULL；末条正文经公开 setChatMessages 保存为 TRIGGER_NATIVE_OK HISTORY_ORDER_OK，楼层 data.historyOrderVerified=true，聊天变量 receivedTriggers=2、triggeredRuns=2、cancelledTriggers=1。强停重启后 Flutter 和 Gecko 读取完全一致，两个已取消 HTML 前端也实际恢复，临时测试按钮消失。

证据目录仍为 `/home/ss/.cache/kevera-tavern-validation/`：`trigger-native-rdp.json`、`trigger-over-15s-rdp.json`、`trigger-cancel-rdp.json`、`trigger-partial-ui.txt`、`trigger-history-provider.log`、`trigger-history-rdp.json`、`trigger-native-sqlite.json`、`trigger-restored-rdp.json`、`trigger-restart/`。新建的专用会话 ID 为 5a78272f-ece1-4a20-8e29-98e4f44f0127。全部使用明确标注的合成按钮和确定性 HTTP fixture，尚未使依赖 MVU 的真实候选整卡可运行。

本阶段当时的剩余边界（后续历史投影及准备链修复见下节）：本入口的上下文筛选仍沿用现有 Core 只纳入 complete 历史的规则；已取消/失败/中断的部分文本保存在 canonical 消息并可显示，但尚未按 ST 历史语义加入 trigger 请求。普通生成世界书、历史宏/正则准备和完整生成前事件链仍有缺口。上述限制没有通过改变卡片或伪造宿主对象绕过，目标仍未完成。

最终 x64 debug APK：673634121 字节，SHA-256 `702e5697fdad32913b9bf635145fd1178388b0fcb0a8a506d3c72fda43a6fc2d`。最终 arm64 release APK：243674889 字节，SHA-256 `43261784d0b5be2b17745f231ccf47003f53937273912532a8307d2379581f83`，17 个 arm64 原生库及 ZIP 的 16 KB 对齐通过，保留内置 Gecko 与许可。arm64 未运行、仍沿用本地 debug 签名，未发布；没有真实 LLM 或 HyperOS 真机结论。


### 世界书准备前的历史输入修正

锁定 helper dataProcessor.ts 的 coreChat 筛选仅排除 ST is_system，没有把已保存的部分回复从历史移除。Kevera 的通用 ContextProjection 目前只接受 Complete，因此助手 raw/native-preset 的历史预演、实际生成与 /trigger 都会遗漏 Cancelled/Failed/Interrupted 正文。这会影响下一步世界书扫描，先修正该依赖。

增加局部 Tavern 投影入口，仍读取原有 Rust Message，使用相同 parts 转换，只扩大可选终结状态；生成中占位继续排除，NativeReasoning/TaggedDraft/工具协议/错误信息继续不进入正文。通用原生聊天投影保持现有规则。/trigger 使用明确 operation=trigger（提示词触发类型映射为 normal），并避免原生摘要替换其公开历史；助手原有历史预演与 Core 重算调用同一个投影。无新表、无新消息域、无 Web 历史副本。验证 Provider 中的 UUID/内容原序、部分内容和私密数据过滤，以及取消后再生成。


### /trigger 共享历史与世界书准备

在原生 GenerationSession 前复用助手 `prepare_tavern_history`，Web 侧也调用已有 `createHistoryPreparation`。`GENERATION_AFTER_COMMANDS` 的异步监听器与前序写入先完成，然后预演历史正则、字段和世界书宏。Core 校验相同 epoch、transcript（包括绑定依赖）和 global/chat revision，独立重算并比较结果，事务提交宏副作用，发送 history_prepared 回执，再开始原生生成。回执释放变量队列；最终完成或取消通过单独的 trigger_result 到达，`await=true` 仍等待消息刷新及接收/渲染事件。回执先于结果或晚于结果均不会丢失终结状态。无新持久化表、任务注册表或聊天数据源。

本次支持 Kevera 原生预设下既有世界书常驻/选择扫描、before/after、WORLD_INFO 正则和宏，以及历史 prompt 正则与已支持的静态字段展开。历史筛选纳入已保存的 cancelled/failed/interrupted 公开文本，原始 UUID、parts 和顺序不变；普通 Flutter send 仍使用自己的既有投影。Core 回归验证世界书通过历史正则结果命中、宏写入在创建新回复前持久化、旧变量版本拒绝且不新增消息、Provider 实际收到处理结果，以及关闭重开后正文/变量一致。

明确限制：原生预设历史中的动态变量宏仍拒绝；导入 ST 预设的世界书布局、多模态助手历史、完整 generate_after_data/输出清理事件链尚未接入此入口。Kevera 原生预设 depth 注入的后续实现见下节。普通 Flutter send 的世界书准备仍未实现，会显式拒绝；不因 `/trigger` 可用而宣称所有原生生成已兼容。这些后续依赖应继续复用现有纯准备模块，并分别核对锁定上游的处理顺序。

本节验收完成：Core 558 项通过、7 项既有忽略；Web 38 项通过；strict Clippy、Flutter analyze、gen-l10n 与本地化 6 项、diff 检查通过。已重新生成 FRB，未新增 native bridge 的业务所有权。

API 37 x64 专用模拟器的原生触摸测试：既有 5 条 canonical 消息中的两条 cancelled HTML 正文进入请求；聊天绑定的新测试世界书以其中的 TRIGGER_PARTIAL_FRONTEND 命中，Provider 收到 PARTIAL_WORLD 1。既有 USER_INPUT prompt 正则也实际把临时投影变成 P:TRIGGER_NATIVE_INPUT，原文未改。事件为 GENERATION_AFTER_COMMANDS(normal) → received(5,normal) → rendered(5,normal) → resolved；前 5 条完整公开消息数据不变，新增第 6 条正文经 setChatMessages 保存为 TRIGGER_NATIVE_OK WORLD_HISTORY_OK，楼层 data.triggerWorldClosedLoop=true。第二次原生 Stop 保存第 7 条部分回复，接收/渲染后 await 才报 generation_cancelled，世界书宏写入保持 triggerWorldRuns=2。

强停重启后，7 条消息与全部聊天变量逐值相等，世界书绑定 TriggerPreparationAudit 保持，3 个 cancelled HTML iframe 实际 body 文本均为 TRIGGER_PARTIAL_FRONTEND，临时测试按钮消失。最终聊天变量为 cancelledTriggers=2、receivedTriggers=4、triggerWorldRuns=2、triggeredRuns=3。仍为专用会话 5a78272f-ece1-4a20-8e29-98e4f44f0127，使用合成按钮与确定性 HTTP fixture；不构成真实 MVU 整卡或真实模型/HyperOS 设备验收。

证据位于 `/home/ss/.cache/kevera-tavern-validation/`：`trigger-preparation-provider.log`、`trigger-preparation-rdp.json`、`trigger-preparation-cancel-rdp.json`、`trigger-preparation-before-restart.json`、`trigger-preparation-restored-rdp.json`、`trigger-preparation-sqlite.json`、`trigger-preparation-restart/`。测试后已关闭专用模拟器和 fixture 服务。

当前 x64 debug APK 为 673635071 字节，SHA-256 `74f437aa9fadc7eaef512e239c67588605d4e8b91331265dc552c6a3c260ab68`；arm64 release 为 243707981 字节，SHA-256 `53b2da352d603254e2bc1f5dd775f2066ed990d6b3503a2c3c3111bb577af97e`。release 包内 17 个原生库通过 ELF/ZIP 16 KB 对齐检查，包含 Gecko 与许可证。仍为本地构建、debug 签名，未发布；arm64 包未运行于 HyperOS 设备。


### 原生预设 depth 注入依赖

当前真实 Cyberpunk2077 候选的 character_book 有 9 个 extensions.position=4 条目（全书 67 个、启用 54 个）。MVU 本身还直接依赖 ST chat/settings、原生面板和工具注册；不会通过假宿主或空 Mvu 对象绕过。先补助手 generate 与 /trigger 在 Kevera 原生预设下的 depth 条目：复用 raw 已核对的世界书/角色备注分组和宏处理，再交给既有 PromptAssembler 的 in-chat 深度插入及预算流程。prepared 内容不得再作为未处理模块二次宏展开；不增加世界书存储或消息数据源。导入 ST 预设布局仍单独拒绝，直到其 PromptManager 顺序完整接入。

上游依据为锁定 ST openai.js 的 populationInjectionPrompts：按 depth 升序、order 降序、system/user/assistant 分组，向逆序历史插入后翻回正常顺序；同深度最后展示顺序与分组遍历相反。必须用同深度多 role、超过现有历史深度、临时 user_input、空历史覆盖和宏次数验证，不能只以不再报错作为验收。


本轮另外核对的公开候选：four-nine49/jianbian-card `796e7067295b32582aba39edcd9d9fcb1e1a85d1` 是依赖 ST 主页面/context/settings 的原生扩展；anaka123987-cmd/kassel-phone `b8f6d9c414f07a1bd52234d745309031093c9b60` 在入口等待 Mvu 且生成调用含 custom_api；kencuo/vocab-break `d671261833c7f108b199492a923629b33b6cffce` 也是主页面扩展。均仅在本地缓存只读审计，未复制进产品、未通过改写脚本或隐藏失败纳入兼容名单。

已实现：Web 与 Core 共享的 depth 准备函数先完成世界书各组及角色备注的宏处理；RawHistory 返回已准备的深度条目。Core 将它们交给现有 PromptAssembler 的 in-chat 插入，不再经过普通预设模块的宏展开，也不写入持久化预设。静态字段名不进入模型正文。原生预设与 raw 的回归共同覆盖三种 role 的同深度顺序、备注合并、临时 INPUT、max_chat_history=0 和空覆盖；随后用两层 getvar 生成迟到的 incvar 检查原生收集阶段的第二次宏处理，变量 stage 恰为 18，重开后唯一原始 OLD 消息保持不变。原先要求角色备注失败的测试已改为检查 Provider 真正收到 `10 FIELD | Depth` 的 assistant 注入。


首轮 APK 在 depth=10000 发现真实失败：Web/QuickJS 已提交世界书宏副作用，但 prepared depth 被错误送入 Kevera 普通可编辑预设模块的 9999 校验，Provider 未被调用。已将助手 prepared depth 校验保持为锁定上游的 0..10000，不改变原生编辑器范围，也不钳制为较小值；现有 raw/native 联合回归新增 depth=10000 的 FAR_DEPTH，检查真实 Provider 顺序。失败轮已经持久化的 depthAudit=3 会在重试时保留，不能为了通过测试清零它。


宏顺序修正依据：ST `getExtensionPrompt` 按 key 排序，将 DEPTH_PROMPT 放在 customDepthWI 前，对合并文本调用 substituteParams；随后 `populateChatHistory` 从最新侧调用 PromptManager.preparePrompt，再执行一次 substituteParams。raw 则预先处理所有世界书分组，并在正文收集阶段展开。共享函数仅复用分组和深度计算，按已存在的 preset/raw 语义选择各自宏阶段；不得为了复用把两个公开行为混为一谈。嵌套回归中原生末尾 depth=0 文本为 16，depth=1 系统组为 `17\nsame\n18`，证明注入并非只返回结构而遗漏第二次处理。当前普通历史内的动态宏仍明确拒绝，尚未宣称实现完整 PromptManager。


最终 API 37 x64 APK 验证：在同一专用会话上重试，保留首轮失败写入的 depthAudit=3。原生 preset `generate({user_input:'DEPTH_INPUT'})` 返回 PRESET_DEPTH_OK，Provider 顺序为默认 system → depth=10000 的 OLDEST_DEPTH → 原有历史 → depth=1 的 assistant 6/user 5/system 4 → 临时 P:DEPTH_INPUT；宏计数为 6，调用前后 7 条 canonical 消息逐值不变。随后脚本显式 createChatMessages 追加第 8 条带 data.nativePresetDepth=true 的回复，再 await `/trigger`；其请求同样在原历史正确深度注入 assistant 9/user 8/system 7，并生成第 9 条回复。received(8,normal) → rendered(8,normal) → resolved；公开 setChatMessages 将末条保存为 TRIGGER_DEPTH_OK DEPTH_CLOSED_LOOP、data.triggerDepthClosedLoop=true。最终 depthAudit=9，证明既未丢弃失败阶段已确认的写入，也未额外执行宏。

强停重启后，9 条消息、完整聊天变量及 PresetDepthAudit 绑定逐值一致，原有 7 条内容/变量不变，临时按钮消失。证据目录 `/home/ss/.cache/kevera-tavern-validation/`：`preset-depth-provider.log`、`preset-depth-native-rdp.json`、`preset-depth-before-restart.json`、`preset-depth-restored-rdp.json`、`preset-depth-sqlite.json`、`preset-depth-restart/`、`preset-depth-native-ui.txt`。仍为明确标注的合成按钮和确定性 Provider fixture，不是未修改的 MVU 整卡或真实模型测试。专用模拟器和 fixture 服务已关闭。

本阶段最终检查：Core 558 项通过、7 项既有忽略，Web 38 项通过；strict Clippy、Flutter analyze、diff 检查通过。gen-l10n 与本地化 6 项通过。当前 x64 debug APK 为 673635071 字节、SHA-256 `e60139f86443684086e35c36afd28970c8f083bd7a4fa9b22bfb40a160be8a74`；arm64 release 为 243806473 字节、SHA-256 `7bef4fddef6fbb3e9d79a490715ea169c77f52545d022ae05995791243f72cd4`。release 内 17 个原生库通过 ELF/ZIP 16 KB 对齐检查，含 Gecko 内核及许可证；仍为 debug 签名、本地未发布，也未在 HyperOS 真机运行。

### MVU 宿主设置和面板：已完成的基础片段

源码依据：MagicalAstrogy/MagVarUpdate `61010dab47bc3a08a1b626320bf7fc8c9573eca4` 的 `src/store.ts`、`src/main.ts`、`src/panel/index.ts`、`util/script.ts`。卡引用的远端 bundle 已下载至工作缓存核对，SHA-256 `be149c7fb531c9f8755bde722931b3389ac8470218248fec12440d2b2a9b9c89`；不随应用冒充完整可用 MVU 分发。

最小实施：在现有 `business_settings` 保存 `mvu_settings` 的可写 Web 投影，Core 校验 runtime epoch 和全局 settings revision；共享写入屏障覆盖防抖保存、生成、刷新和卸载。只支持已核对命名空间，非空 `密钥` 显式拒绝，自定义模型密钥管理尚未接入，不能写入普通业务数据库。提供真实当前会话 UUID、Flutter 语言和带移植后缀的助手版本。

渲染改动：`#tavern_helper` 和 `div[data-script-id]` 对应实际脚本管理列表；编辑器独立于列表，防止编辑时 MVU 唯一实例检查丢失身份。`#extensions_settings2` 是助手中可见的脚本设置区域。它们不是隐藏占位 DOM；ST 聊天页 DOM、完整 ST 样式和完整可写 chat/context 仍不支持。完整 MVU 还依赖生成配置事件、世界书事件及函数工具接口，本片段不宣称 MVU 或其角色卡已能完整运行。

验收：设置写入次序及保存屏障、过期版本拒绝、关闭重开恢复；脚本列表身份和真实面板的原生 Gecko 交互。


实施结果：增加集中 `tavern/st_host.ts`，公开 `SillyTavern.extensionSettings`、`saveSettingsDebounced`、`getCurrentChatId`、`getCurrentLocale` 和助手 `getTavernHelperVersion`。设置使用现有业务表中的单个记录及 UUID revision，未增加聊天数据源或扩展管理器。Web 防抖保存进入现有有序写入队列，生成、刷新、页面返回和卸载共用其屏障；早期回执只更新版本，不覆盖后续编辑。刷新同时校验变量队列和设置编辑序号。当前不提供完整 `SillyTavern.getContext`/可写 chat，不模拟 `/version` 的 ST 版本，也不提供通用安装更新 API。

API 37 x64 Gecko 验收：专用脚本通过父窗口 jQuery 在真实 `#extensions_settings2` 挂载按钮，原生点击后立即返回（两次 input 调用间约 26 ms，早于 1 s 防抖）再强停；SQLite 保存 `mvu_settings.keveraHostAcceptance=1`，重启自动加载脚本显示该值、正确会话 UUID、`en` 和 `4.9.5-kevera.1`。原有 9 条 canonical 消息未增加。打开真实脚本编辑器并更新脚本 data 后，列表 `data-script-id` 和未保存草稿仍在。专用测试脚本、测试设置字段均已通过公开接口移除，pagehide 清理了实际面板；未修改任何 MVU 代码来伪造完成。证据为缓存 `host-settings-{before-restart,restored-rdp,editor-rdp,editor-refresh-rdp,cleanup-rdp}.json` 与 `host-settings-restart/settings.json`。模拟器已关闭。

Core 新增最小联合回归覆盖设置重开、跨会话一致、旧 revision/旧 epoch、非空密钥与未知命名空间拒绝；Web 新增两项覆盖防抖合并、保存期间再次编辑、共用屏障和失败传播。这些证据只证明宿主设置和挂载入口，MVU 的 ST 抽屉交互/样式、chat/context、工具注册、世界书及生成配置事件仍需分别实现和验收。


本片段验证结果：Core 559 通过、7 既有忽略；Web 40 通过；strict Clippy、Flutter analyze、本地化 6 项和 diff 检查通过。x64 debug APK 为 673636311 字节，SHA-256 `b04f830f5266b6bd1f1ab969a8594c72a62d441830445ceac9bddaa175443a38`；arm64 release 为 243807077 字节，SHA-256 `9a344a0fb69ef26090d9277c3d7a8ce9290b6f501b113ce60b6cc84ce233fabc`，17 个原生库和 ZIP 均通过 16 KB 对齐检查。仅 x64 模拟器执行过本片段交互，arm64/HyperOS 实机仍未验收，release 仍为 debug 签名且未发布。


### MVU saveChat 与 swipe 变量：已实现的变量保存路径

卡引用 bundle 在模块初始化执行 `_.debounce(SillyTavern.saveChat, 1000)`，故缺少 saveChat 会在 DOM ready 前失败。已核对 MVU `src/function/cleanup/cleanup_variables.ts`、`src/button.ts`：真实写入包括替换整个楼层 variables 数组、修改非活动 swipe 的 snapshot 标志及清理变量字段。下一片段将支持这些写入，由现有变量 Web 投影承载，通过 Core 一次事务保存所有变化；每条写入同时校验当前活动消息 UUID、目标 variant UUID 和变量 revision。普通助手 message 变量 API 的活动楼层约束保持原有行为。

宿主 chat 提供真实消息文本、swipes 与可写 variables，结构和其他消息字段暂时只读并明确拒绝修改；不得用空 saveChat 或独立 ST 消息数组掩盖缺口。已有变量 API 与 chat.variables 必须即时互相可见，保存回执不得覆盖随后编辑。生成/刷新/关闭的共享屏障还须保存尚未触发 MVU 自身防抖函数的变量变化。验收覆盖活动与非活动 swipe、跨接口可见、事务回滚、活动身份变化和关闭重开。


首次 APK 运行原卡 `import 'https://testingcf.jsdelivr.net/gh/MagicalAstrogy/MagVarUpdate/artifact/bundle.js'`：已挂载 MVU 英文设置面板，`Mvu` 对象由实际脚本创建；启动/错误处理在 `toastr is not defined` 处失败。为解除实际依赖，随 APK 复用锁定 ST revision 中的 Toastr 2.1.3 JS/CSS 与既有父 jQuery，保留 MIT 许可证和来源 hash，不定义通知空函数。默认通知选项与 ST 一致；未复制 ST dialog 的容器挂钩，ST Popup 仍是未支持项。[上游 Toastr 文件](https://raw.githubusercontent.com/SillyTavern/SillyTavern/8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8/public/lib/toastr.min.js)。


实现边界补充：`SillyTavern.chat` 是现有 transcript 的实时 Array 视图，持有引用后仍能观察追加/刷新；楼层 `variables` 使用现有变量投影，所有 swipe 的读取与 helper 的 include_swipes 保持一致。视图使用 Proxy 拒绝当前未支持的结构/文本写入；JSON、lodash/klona 的普通读取可用，原生 structuredClone 不能克隆 Proxy，直接 structuredClone(chat) 不在本片段支持范围内。helper 公共 getChatMessages/getVariables 仍返回普通深拷贝数据。


已实现 `SillyTavern.chat` 的 mes/name/is_user/is_system/swipe_id/swipes 读取与楼层 variables 写入、`saveChat` 事务及共享屏障。Core snapshot 返回真实 variant UUID 和各自变量版本；一次 saveChat 校验 transcript、当前活动 UUID、所属 variant、runtime epoch 和 revision，整体事务失败时不留部分变量写入。原有 helper message API 对非活动消息的限制未放宽。测试覆盖旧 swipe snapshot 标记、活动 swipe stat_data 更新、整组清理赋值、helper 与宿主双向同步读取、保存中再次编辑、保留实时 chat 引用、过期整批回滚、错误楼层归属和活动切换。

原卡 MVU import 的实际 APK 进展：可挂载真实 MVU 面板，由原脚本创建 Mvu，对应 bundle UI 显示 Build `2026-08-31 14:20 (7fe9ae7)`。加入真实 Toastr 后，订阅库自身通知记录发现 `[MVU] Reinitialization failed: ReferenceError: getLorebookSettings is not defined`，随后仍会显示 `[MVU] Script loaded`。因此加载通知/Mvu 对象均不能证明初始化成功。下一项明确依赖是旧世界书设置 API，须按上游 `src/function/lorebook.ts` 与实际 Core 世界书设置语义实现，不能返回空默认对象。证据 `mvu-startup-state.json`、`mvu-startup-toastr-state.json`、`mvu-observed-reload.json` 位于验证缓存。

API 37 保存/重启验收：合成按钮直接修改最后一条消息的 variables，并将真实 saveChat 放入 1 s 防抖。首个试验在点击返回后尚未确认屏障完成就强停，值未保存；该结果保留在 `mvu-save-chat-before-restart.json`、`mvu-save-chat-restart/`，不把未确认的写入声称为 durable。随后记录明确顺序：checkpoint 在 Web 时间 42565 ms 到达、saveChat 请求 42570 ms、Core 回执和 flushed 均为 42830 ms、脚本防抖回调直到 43492 ms 才触发。返回 Flutter 聊天页后再强停，SQLite 与重启 Web 均恢复 `mvuSaveChatRuns=1`；9 条原消息及所有其他变量逐值不变。证据 `mvu-save-chat-return-events.json`、`mvu-save-chat-return-ui.txt`、`mvu-save-chat-completed-restart/`、`mvu-save-chat-restored.json`。之后通过公开接口清除了测试字段、审计脚本和测试产生的宿主设置，`mvu-save-chat-cleanup.json` 确认完成。模拟器已关闭。此处是宿主保存链路的定向验收，仍不是完整 MVU 卡的生成闭环。


本片段验证：Core 全套 560 通过、7 既有忽略，新增保存接口的最终定向回归通过；Web 41 通过；strict Clippy、Flutter analyze、gen-l10n、本地化 6 项与 diff 检查通过。最终 x64 debug APK 为 673637925 字节、SHA-256 `946ec0e7c981d7c79a7c80de6e2fcd0187c68a174fb07b29376fbd5a49dee7a1`，已进行上述模拟器交互；arm64 release 为 243749453 字节、SHA-256 `fce0d21054241da0208b2ee9e0469e5a1a8d808526a3f5c6c42db00393aaab38`，含 Toastr JS/CSS/许可证及 Gecko，17 个原生库与 ZIP 通过 16 KB 对齐。arm64/HyperOS 真机和真实模型均未进行本阶段验收，release 仍为 debug 签名、未发布。


### MVU 世界书设置与开场白变量（2026-09-09）

已实现旧版 getLorebookSettings/setLorebookSettings、getCharLorebooks/getCurrentCharPrimaryLorebook、getLorebooks/getLorebookEntries。全局配置使用现有 business_settings，选中全局书仍用绑定表，两者同一事务 CAS；同步 setter 的投影即时可读，并进入生成/关闭的共享屏障。排队期间其他读取回执不能借用新的配置 revision 覆盖并发更改。配置快照也进入生成输入身份校验。

实际扫描支持深度、预算百分比/上限、递归/递归步数、大小写/整词、三种插入策略；Gecko 和 Core 使用同一代码。最低激活数量、名称扫描、分组评分、预算通知尚未实现，启用时明确拒绝。Core 回归验证真实 Provider 请求包含递归激活条目、预算上限能将其排除、宏变量只执行预期次数、重启保留配置、准备期间配置变化拒绝旧请求。

原版 Cyberpunk 卡已通过 Flutter/SAF 导入独立新会话并启用其原有角色脚本。首次实际运行越过旧设置 API，停在 worldinfo_updated 订阅；加入真实保存事件后，进一步暴露 SillyTavern.loadWorldInfo、generation_started 和 setChatMessages.swipes_data。缓存证据：cyberpunk-world-settings-startup.json、cyberpunk-world-event-startup.json。Mvu 对象和脚本加载通知并不代表初始化成功。

已接 WORLDINFO_UPDATED：成功保存后发出书名及实际 raw entries，监听器在写入队列外执行，可以 await 读取；没有保存成功就不发事件。loadWorldInfo 读取同一 Core 世界书，缺省名称返回 undefined，不存在的名称返回 null；返回对象是深拷贝，直接修改该对象不会保存。与 ST 的缓存对象共享、保存防抖时点不同，本宿主按 Core 完成回执发出事件。

/trigger 现在按 GENERATION_STARTED → 保存屏障 → GENERATION_AFTER_COMMANDS → 保存屏障 → 原生准备/生成执行，监听器逐个 await。独立 helper generate 仍保留自身 js_generation_started 语义，不把它伪造成普通生成。

setChatMessages.swipes_data 支持替换当前楼层已有全部变体的数据，复用 saveChat 的 UUID/归属/epoch/revision 校验，并与同批文本更改一起事务提交。已有 message 或 data 字段时按上游选择普通消息分支。变体数量变化、切换活动 swipe 及 swipes 文本批量改写尚未实现，明确拒绝；本片段不创建新消息域。测试验证旧 swipe 与活动 swipe 同时初始化、保存中后续编辑不会被旧回执覆盖，以及任何过期变量导致同批文本回滚。

API 37 实际验收：原卡脚本初始化 55,281 字节楼层数据（initialized_lorebooks/schema/stat_data），关闭回到 Flutter 后强停，SQLite SHA-256 与重启后 Web 全量变量摘要一致：`7305f7b55f2775de2ed64fcd4740ef740fbb74d3b3e8be3a7161997ac73d061d`。预算 100%、recursive=true 同时恢复，原“角色创建”页面重新显示。证据 cyberpunk-swipes-startup.json、cyberpunk-swipes-restart/evidence.json、cyberpunk-swipes-restored.json/png。新会话 `76450ed5-fda8-437a-8875-742815fd8057` 与原有验收会话分开，原卡脚本未改写。

随后原生触摸完成属性分配并点击“进入夜之城”。卡写入角色变量与第二条 user 档案消息；卡自身在失败时也设置 submitted，因此页面“档案已同步”不能当作 Provider 成功证据。等待生成时发现宿主错误处理死锁：trigger 准备在变量队列内等待桥回执，桥拒绝后的 wrapper 又调用 refreshFromCore，后者等待同一队列。已删除这个队列内刷新，保留 pendingTriggers 计数清理与原错误返回；尚未收到 history_prepared 的请求不需要在队列内刷新。死锁证据 cyberpunk-trigger-queue-deadlock.json；这次受阻关闭未获得保存屏障回执，不声称未确认的写入已经持久化。


死锁修复后的 APK 重试：/trigger 返回 invalid_input，紧随其后的 getWorldbook 正常返回 67 条，关闭可返回 Flutter；证据 cyberpunk-trigger-queue-fixed.json。进一步用实际 119,065 字节计划验证反序列化成功，再在数据库副本运行 Core 准备，稳定触发原 250 ms 执行期限；临时 5 s 限制下同一输入约 0.96 s 成功。诊断测试只读取缓存副本，结束后已移除，不把原卡/会话数据纳入 Git。最终仅 prepareHistory 使用 5 s 上限，其他宏调用仍 250 ms；64 MiB、输入/输出大小与取消检查不变。此前段落中的统一 250 ms 描述仅适用于该调整前。


5 s 历史准备在 API 37 实际通过。验证用的确定性 HTTP/SSE Provider 收到 5 条消息、37,568 字符请求并返回，Core 保存第三条 assistant 消息；该重试直接调用同一 /trigger API，是故障定位重试，不替代从原卡按钮重新开始的闭环验收。请求仍含 1 个 `{{format_message_variable...}}`，新回复未产生 MVU 变量，因此这次结果判定为不兼容，不能称作成功闭环。证据 cyberpunk-provider-request-1.json、cyberpunk-provider-result.json。没有使用真实模型。

已将原先仅独立助手生成使用的宏检测复用到原生 trigger：在其 Web 提示词钩子尚未接通时，对含 get/format_*_variable 的实际请求明确返回 tavern_unsupported，Provider 不接收占位符；Stage A 已创建的 generation 按既有失败事务终结，原消息保留。定向 Core 回归同时验证 Provider 调用为零和失败消息已持久化。宿主角色名投影已接入；原生 `/trigger` prompt hook、`chat_completion_settings_ready` 和 `worldinfo_entries_loaded` 仍未接通。独立助手 generate/generateRaw 的 `generate_after_data` 钩子不等于原生 `/trigger` 钩子。此前补丁发送了与 Core 参数无关的固定设置，且事件未被允许，会导致 prompt 阶段直接失败；现已移除该补丁，保持缺失能力显式拒绝。世界书条目事件需要在扫描前提供真实可修改条目，不能发送空数组。MVU 的完整响应链仍待实现和设备验证；源码 main.ts 显示 initRequest 位于 initResponse 前，任一初始化异常都会撤销之前的监听器，不能只补 name2 就宣称变量回复处理可用。

### 2026-09-10：支线暂停记录

本支线在 `codex/builtin-tavern-helper` 暂停（后续恢复见下节）。已落地的范围包括：固定 revision 的 JS-Slash-Runner/Tavern Helper 适配层、真实 GeckoView 155 内核与 APK 内置资源、真实 iframe 渲染、变量/脚本/正则/宏/世界书/消息 swipe 持久化、Core 生成生命周期和取消/失败终态，以及独立 `generate`/`generateRaw` 的 Web hook。通用扩展安装、更新/重装/卸载和管理能力没有加入；缺失宿主 API 均显式报 `tavern_unsupported`。

已完成的静态和自动化验证：Rust 全量单元测试 562 passed / 7 ignored，严格 Clippy 和 rustfmt 通过；Tavern Web 测试 45 passed；Flutter analyze 和本地化检查通过；`git diff --check` 通过；release APK 已确认包含 arm64 Gecko `libxul.so` 与 `tavern-host/runtime.js`。已有 API 37 合成/部分真实卡证据记录在本文件前文及 `/home/ss/.cache/kevera-tavern-validation/`，不把合成卡或故障定位重试当作完整社区卡兼容。

暂停时仍未满足的验收项：原生 `/trigger` 的完整 ST/MVU prompt request/response 事件生命周期和真实 `worldinfo_entries_loaded` 扫描投影尚未实现；`format_message_variable` 在原生 `/trigger` 中仍会被明确拒绝而不会发送占位符；Cyberpunk 真实卡的 assistant 回复变量更新及退出/重启后的 canonical 消息变量闭环没有最终证据。`ke_api37`、`ke_api37_16k`、`codex_tavern_api37` 三个本地 AVD 均在启动初始化后退出，`adb devices` 为空，因此设备级证据无法补齐。恢复工作需要先获得稳定的 Android 运行目标，再实现真实事件投影并重新执行 Cyberpunk 卡的消息、变量、Provider 请求和重启检查；不得用空事件、假 DOM 或固定 payload 替代。

### 2026-09-10：恢复——原生 /trigger 的 prompt/request 事件生命周期

恢复本轮的目标是补齐原生 `/trigger` 的 prompt request/response 链路，并接上 MVU 依赖的两个真实事件投影。三项均在 Core 与固定 Web 适配层内实现，没有新增聊天/变量数据源、假 DOM 或固定 payload。

**共享 prompt 钩子（一个 owner）**。`generation/tavern/prompt_hook.rs` 的 `TavernPromptHooks`（Core 级 `Arc`）现在是助手 `generate`/`generateRaw` 与原生 `/trigger` 的唯一 owner。原生会话 `SessionContext` 增加可选 `prompt_hook`（hooks + 该次会话的 sink）；`run_session` 在 `Started` 与任何 Provider 工作之前 await Web 的 `GENERATE_AFTER_DATA` 回调，失败或结果仍含 macro-like 表达式时以 `tavern_unsupported` 终结并持久化 failed，不把占位符发给 Provider。回调只改请求 DTO，不写 canonical 聊天；最终预算与宏检测仍由 Core 重算。

**trigger 侧的 Web 接线**。`lib/tavern/tavern_page.dart` 的 trigger 事件流把 `{"type":"prompt"}` 用 `_notify` 转发给 Web（附 `trigger_id` 以便与 Web 命令对应），并在宿主缺失/断开时用原生 `cancelGeneration` 释放 Core 的等待，新增内部请求 `cancelTrigger`。`tavern/slash.ts` 收到 prompt 后调用共享的 `tavern/prompt_hook.ts`：跑 `generate_after_data` → flush → `completePrompt`（使用原生 generation_id/request_id）。回调失败时记录真实原因并取消该原生生成；`await=true` 抛出该原因，而不是被随后到达的取消回执掩盖。等待语义与助手生成一致：trigger 命令仍无通用 15 秒传输超时，由 Core 终结或真实断连结束。`tavern/generation.ts` 的 prompt 分支改为同一共享函数，两份逻辑不再重复。

**`chat_completion_settings_ready` 真实投影**。同一个回调在 prompt 之后再发出 `CHAT_COMPLETION_SETTINGS_READY`，`generate_data` 只包含 Core 真正拥有的值：`messages`（回调后的最终文本消息）、`model`、`stream`（Kevera 的 Provider 请求始终流式）与 `sampling.{temperature,top_p,frequency_penalty,presence_penalty,max_tokens}`。监听器可改 messages 与采样，Core 按白名单与数值范围重新解析后作用于本次请求；`tools`/`tool_choice`/`model`/`stream` 等无法兑现的字段当时不在投影里，监听器新增或修改它们时明确报 `tavern_unsupported`，不会静默忽略。其中 `tools` 已由 2026-09-11 节改为按 Core 解析出的真实集合投影，`tool_choice` 仍不投影。

**`worldinfo_entries_loaded` 真实投影**。扫描/激活之前，`tavern/worldbook_host.ts` 用 Core 绑定快照构造真实的 `{globalLore, characterLore, chatLore, personaLore}`（条目为真实条目对象，含 `world`/`uid`；沿用 ST 的跨作用域去重：全局已选的书不再算 chat，全局或 chat 已选的书不再算 character；persona 组为空是因为 Kevera 尚无 persona 书绑定），交给监听器（MVU `filterEntries`）就地删改。被删条目以 `{world,uid}` 列表回传，写入历史计划的 `worldbook_removed`；Core 校验每个键确实属于当前绑定条目（否则 `tavern_conflict`，不把过期绑定当成过滤），再对同一份 JS 扫描施加相同删除，因此 Web 预览与 Core 重算结果一致后才提交宏效果。过滤发生在 `check()` 之前，所以被监听器移除的不支持条目不会再阻止激活——这与 ST 一致。plan 字段缺省为空，`completePrompt` 的 `sampling` 字段可选，因此没有公开签名变化，FRB 未重新生成。

**本轮验证**。Core 568 passed / 0 failed / 7 ignored，`cargo fmt` 与 `cargo clippy --lib --tests -- -D warnings` 通过；Web 54 passed；`dart format`、`flutter analyze` 通过；`tavern && npm run build` 已重建 APK 内 bundle。`git diff --check` 对源文件通过；重建后的 `runtime.js` 有 4 行尾随空格，来自 bundle 内 zod 4.4.3 自身的模板文本（当前 esbuild 版本会原样保留其内容），不是本轮源码引入，未另做后处理。新增回归覆盖：

- prompt 事件顺序：同一条宿主通道上 `history_prepared → prompt → started → completed`，且回调改写只影响请求、保存的聊天保持原文，Provider 实际收到展开后的结果。
- 未展开拒绝：回调原样返回 `{{format_message_variable::stat_data}}` 时 Core 拒绝且 Provider 调用为零；Web 侧监听器抛错只是被上报，回调仍应答，最终由 Core 判定。
- 释放等待：从不回答的宿主由原生取消释放 Core 等待（Provider 零调用、generation 终结为 failed），Web 侧写入屏障失败时发送 `cancelTrigger` 并把真实原因抛给调用者。
- 事件投影：真实分组、去重、删除集进入两侧扫描，未支持条目被删除后不再阻止激活；`chat_completion_settings_ready` 暴露真实 model/stream/采样并把监听器改动回传，不支持的键使回调显式失败。

**设备验收见下节**。`codex_tavern_api37` 在本环境实际启动并保持存活（`emulator-5554`，之前“启动初始化后退出”的现象未复现），本轮已安装新构建并在真实 Gecko/SQLite 上验证上述三项；真实 MVU 整卡、真实模型与 HyperOS 真机仍未验收。`worldinfo_entries_loaded` 只覆盖“删除条目”的监听器行为，添加/替换条目仍不支持；`WORLD_INFO_ACTIVATED` 与 persona 组的当前状态见 2026-09-11 两节；`chat_completion_settings_ready` 不投影 ST 的全部采样键（top_k/min_p/top_a/repetition_penalty 等），使用这些键的代码会明确失败而不是被忽略。`tools` 投影见 2026-09-11 节，`tool_choice` 因 Core 无对应值仍未投影。

### 2026-09-10：API 37 设备验收（原生 /trigger prompt/request 生命周期）

环境为固定 `codex_tavern_api37`（API 37 / x86_64 / 16 KB 页），`emulator-5554`；本轮恢复时该 AVD 实际启动并持续存活。安装的 debug APK 为 813,610,671 bytes，SHA-256 `7ccf828e92cc574238d19055f70ee7a7de9193e339f87a87f5bd4ab80a6c164f`。

**通道说明（诚实边界）**：本节探针没有走 DevTools。当时记录的“GeckoView 155 远程调试端口在本环境始终没有打开、`adb forward tcp:6089/6000` 被 device 拒绝”是**错误结论，已于 2026-09-11 在本机更正**：`remoteDebuggingEnabled(debug)` 一直生效，端口也一直可连；真正的原因是 `adb forward` 用错了命名空间，详见下文「GeckoView 远程调试（DevTools）接入」。构建时临时加入的 debug-only `devtools.debugger.*` 资源对连通性没有作用，该临时文件随后已从工作树删除（产品代码与提交源码一致）。因此探针改走 App 自己真实的 Web 通道：在内置面板新建一个全局脚本，内容只有一行 loader `fetch("http://10.0.2.2:19081/probe").then(r=>r.text()).then(eval)`，把 `trigger-prompt-probe.js` 载入真实脚本 realm；确定性 HTTP fixture 同时提供该脚本与固定回复（`TRIGGER_PROMPT_HOOK_OK`）。验收后该脚本已停用并清空内容，探针世界书已删除、聊天绑定恢复为 `APK Worldbook`。

验收会话为 `ba5b13b7-5122-4239-ad2d-fdf4644dd422`（Tavern integration fixture），Provider 为 `http://10.0.2.2:19081/v1`。三份证据（Provider 捕获、脚本 realm 记录、SQLite）一致：

1. **入口不再死等**：脚本 realm 调用 `/trigger await=true` 正常返回（`pipe: ""`），Core 追加 assistant 消息 `TRIGGER_PROMPT_HOOK_OK`，generation 为 `trigger/completed` 且 `user_message_id=NULL`。此前的实现会让 Core 一直等待不存在的 Web 回调。
2. **prompt 事件与真实宏展开**：`generate_after_data` 在真实 Gecko 中触发；内置 `format_message_variable` macro-like 把世界书条目中的 `{{format_message_variable::stat_data}}` 展开为 `null`（该变量未设置时的真实语义），Provider 收到 `HOOK_KEEP null`、请求中不含 `{{format_message_variable` 占位符——即此前被判定为不兼容的那类请求。探针自己的监听器把 `PROBE_INJECT` 改写成 `PROBE_REWRITTEN`，Provider 捕获到改写后的文本，而 canonical 消息仍保留原文（`canonical_literal_rows=1`、`canonical_rewritten_rows=0`），证明回调只改本次请求、不动保存的聊天。
3. **`worldinfo_entries_loaded`**：监听器收到真实分组 `{chatLore: 2}`（两条真实探针条目），删除 `PromptHookProbe.780995` 后，Provider 请求包含保留条目、不含被删条目。
4. **`chat_completion_settings_ready`**：事件携带真实 `{model: "tavern-fixture", stream: true, temperature: null, max_tokens: null}`；监听器改为 `0.42`/`321` 后，Provider 线上请求确为 `temperature=0.42`、`max_tokens=321`。

证据文件：`trigger-prompt-device-evidence.json`、`trigger-prompt-provider-requests.jsonl`、`trigger-prompt-probe.js`、`trigger-prompt-provider.py`（`/home/ss/.cache/kevera-tavern-validation/`）。

仍未验收：未改写社区卡的整卡流程（Cyberpunk/MVU 自己的 macro-like 与响应链）、真实模型服务、HyperOS 真机，以及 `{{get_*_variable}}` 形式在真实卡中的行为；本轮只证明宿主把提示词真正交给 Web 回调、接受其改写，并让两个投影事件与采样覆盖真正到达 Provider。

### 2026-09-11：GeckoView 远程调试（DevTools）接入更正

2026-09-10 记录的“远程调试端口始终没有打开”不成立。本机实测（`codex_tavern_api37` / API 37 / x86_64 / 16 KB 页，`emulator-5554`，debug APK）确认端口一直可用，失败原因是 `adb forward` 的命名空间选错，不是 GeckoView 或 prefs 的问题。

**实际机制**。GeckoView 的 USB remote debugger 由 `GeckoViewRemoteDebugger.sys.mjs`（AAR 内 `assets/omni.ja` 的 `modules/`）在 `devtools.debugger.remote` 置位时启动，绑定的是 **abstract Unix domain socket**，名字为 `@<applicationId>/firefox-debugger-socket`（由 `MOZ_ANDROID_PACKAGE_NAME` 拼出）。它**不是文件系统 socket**：设备上不存在任何对应路径。`remoteDebuggingEnabled(debug)` 映射到该 pref，因此只有 debuggable 构建才会创建它，产品代码无需改动。`tavern-gecko.yaml` 里的 prefs 与此无关，当时临时加的 `devtools.debugger.*` 资源确实是无效手段。

**正确接法**：

```bash
# 先让 GeckoRuntime 真正启动（App 内进入一个已绑定角色卡/助手的会话）
adb shell cat /proc/net/unix | grep firefox-debugger-socket

# abstract 命名空间；socket 名含 '/'，照原样传
adb forward tcp:6000 localabstract:com.ss.kevera_next/firefox-debugger-socket
```

**为什么之前的命令必然失败**。

- `localabstract:` / `localfilesystem:` 的区别是根因：`localfilesystem:` 指向一个从不存在的文件，`adb forward` 本身仍返回成功，但连接建立后立刻被关闭（读到 EOF），表现为“端口没打开”。
- `adb forward tcp:6089 tcp:6089` 是把宿主端口转发到**设备自己的** 6089，设备上没有任何监听者，同样连上即断。转发到宿主侧端口应使用 `adb reverse`。
- `adb forward` 不会校验目标 socket 是否存在，因此配错时不会报错，只在连接阶段暴露；这是该问题被误判为内核限制的主要原因。

**边界与生命周期**。

- socket 只在 GeckoRuntime 存活期间存在。强停 App 后 `/proc/net/unix` 中消失，重新进入已绑定会话（`TavernPlatformView.start()`）后以同名重建。
- `adb forward` 按名字解析、连接时才握手，因此 **App 重启不需要重新 forward**；只有 adb server/设备重连后需要重跑。
- 名字取自 `applicationId`（当前 `com.ss.kevera_next`），改 applicationId 必须同步改命令。

**本机验证证据**。socket 存在期间，经上述 forward 连接 `127.0.0.1:6000`，发出 DevTools RDP 包 `{"to":"root","type":"getRoot"}`，收到
`{"from":"root","applicationType":"browser","traits":{...}}`；随后 `listTabs` 返回 root actor 集合（`addonsActor`、`deviceActor`、`screenshotActor`、`preferenceActor`、`perfActor` 等）。即真实页面 realm 完全可以被外部 DevTools 客户端附着，后续验收不必再借道 `fetch(...).then(eval)` 注入探针脚本。

**未验证**：桌面 Firefox `about:debugging` 的图形化附着（其 USB 设备发现依赖 ADB helper 扩展）未实测；本轮只证明 RDP 传输层与 root actor 在真实 APK 上可用，不代表 HyperOS 真机同样通过。

### 2026-09-11：`chat_completion_settings_ready` 的 tools 投影

上一轮遗留的“工具调用类监听器仍未接入”指 `chat_completion_settings_ready` 不携带 `tools`：监听器读到的 `generate_data.tools` 是缺失值而不是真实集合。核对固定上游后确认消费方有三处——`responseGenerator.ts` 的内置 `optionsInjector`（仅在调用方传入 `generate({tools})` 时把 `effectiveToolOptions` 写回）、`macro_like.ts`（只读 messages）与 `PromptViewer.vue`（展示）。其中只有第一处会写 tools，而 Kevera 的助手 `generate` 仍未实现 `tools` 选项，因此本轮补的是**真实投影**：让监听器看到 Core 实际会发给 Provider 的工具集，而不是伪造 ST 的完整契约。

- 原生 `/trigger` 复用正常生成路径，`chat_tool_definitions` 已经解析出真实定义（内置/MCP 工具，按场景状态决定是否保留 `update_scene_state`）；`PromptSettings` 现在把它们一并投影为 ST/OpenAI wire shape `{type:'function',function:{name,description,parameters}}`，与 OpenAI adapter 的序列化一致。`tool_choice` 不投影，因为 Core 没有对应值——监听器写入它会在 Web 白名单处显式失败。
- 监听器可以**删减或重排**工具集：回传的每项必须与 Core 拥有的某个定义完全一致。名字不属于 Core（`is not owned by Kevera`）、定义被改写（`cannot be redefined`）或重复（`tavern_duplicate`）都明确失败，Provider 不会被调用；Core 用**自己的**定义重建被保留的集合，不从监听器 payload 取定义。缺省或 `null` 表示不变，空数组表示清空。这条边界的原因是实现归属：工具执行属于 Core 的 ToolRuntime，Web 只能决定不发送，不能凭空广告一个运行不了的函数。
- 助手 `generate`/`generateRaw` 的 `tool_definitions` 仍为空，因此投影为 `[]`，那里的监听器只能保持为空；`settings.tools` 缺失时 Web 侧投影同样回退为 `[]`，不会留下 `undefined`。
- `tool_choice` 之外的未支持键行为不变：Web 白名单仍显式报 `tavern_unsupported`。

验证：Core 全量 571 passed / 8 ignored（新增 3 项，另加下述被忽略的设备诊断用例），严格 Clippy 与 `cargo fmt` 通过；Web 57 passed（新增 3 项）。新增回归覆盖：真实解析出的工具集进入监听器并可原样保留、按监听器选择收缩 Provider 实际收到的定义、伪造/改写定义在 Provider 之前失败且 generation 持久化为 failed、助手路径投影为空集并拒绝添加；Web 侧覆盖 `tools` 往返、缺失设置时为 `[]`、`tool_choice` 被白名单拒绝。

边界：本轮只有自动化验证，**没有** APK/设备证据——未在真实 Gecko 或模拟器上重跑 `/trigger`，也没有以真实卡片读取 `tools` 的行为作为验收；`docs/tavern_helper.md` 上文 2026-09-10 记录的设备验收仍对应那一次的构建。ST 采样键（top_k/min_p/top_a/repetition_penalty 等）仍是未接入项。

### 2026-09-11：`world_info_activated` 投影与 `worldinfo_scan_done` 的决定

固定 ST `world-info.js` 的 `getWorldInfoPrompt` 在 `checkWorldInfo` 之后、`allActivatedEntries.size > 0` 时发出 `WORLD_INFO_ACTIVATED`，payload 是**激活条目数组**（helper 把它标注为 `({world} & FlattenedWorldInfoEntry)[]`），dry run 不发。核对了本机缓存中的真实消费者：`community-qiyue` 的 `activation-monitor` 据此记录每轮激活了哪些条目，其余命中都只是 `@types` 声明。

实现沿用既有边界，没有新增数据源：

- 共享扫描 `scanWorldbooks` 现在额外返回 `activated`（真实激活集合，按激活顺序，与发往 Provider 的 `before/after/depth` 文本分开）。
- `prepareHistory` 把它放在结果 JSON 顶层；**Web 适配层**（`createHistoryPreparation`）在 Core 接受计划、事务提交之后、Provider 之前调用注入的 `notifyWorldInfoActivated`，只有至少一条激活时才发事件——与 ST 的时点一致（条目宏已生效、请求尚未发出），计划被拒绝时不会报告激活。
- 通知是**注入**的而不是 `import './host'`：`tavern/input.js` 同时被 Core 用 `include_str!` 在无宿主全局的 QuickJS 里求值，不能依赖 `eventSource`。这与既有的 `loadEntries` 注入是同一模式。
- 事件载荷是扫描实际使用的条目对象，不是重建物。Core 只读 `worldbook`，plan 跨到 Core 之前 `activated` 已被移除，因此 `RawHistory` 两边仍然一致。这一条有实际风险：Core 用 `plan.result != history` 校验 Web 预演，若把 `activated` 留在 Rust 结构里，凡是激活了条目的请求都会误报 `tavern_conflict`；回归 `trigger_applies_the_web_worldbook_entry_removal_to_its_own_scan` 现在按 Web 的形状剥离该字段并断言 Core 重算仍然相等。

`worldinfo_scan_done` **有意不实现**，仍保持注册时显式 `tavern_unsupported`：ST 从扫描循环内部发出它，payload 含 `state.current/next/loopCount`、`new.all/successful`、`activated.entries/text`、`sortedEntries`、`recursionDelay`、`budget`、`timedEffects`，并且 emit 之后 ST 会读回 `args.state.next` 等字段来改变后续扫描行为。Kevera 的扫描是另一套实现（不支持 delay/sticky/cooldown/分组等），伪造这个 payload 只能给出“永远不发”或“语义不符”的监听器；核对的固定卡片与 MVU bundle 里也没有真实监听者（只有类型声明）。

验证：Core 全量 571 passed / 8 ignored（上述回归按剥离形状改造；第 8 项忽略用例即下述设备诊断），严格 Clippy 与 `cargo fmt` 通过；Web 58 passed（新增 1 项：真实激活列表 + 事件必须在 Core 接受计划之后发出；改造 1 项：原先断言 `WORLD_INFO_ACTIVATED` 被拒绝，改为断言 `WORLDINFO_SCAN_DONE` 被拒绝）。

边界：本轮只有自动化验证，未在真实 Gecko/模拟器上观察该事件；事件在 Core 重算路径不发出（Core 无 Web 监听器），这是设计而非缺陷。

### 2026-09-11：persona 书绑定维持未实现（有依据的取舍）

上一轮把它列为缺口，本轮核对后判断它是**产品功能而非兼容缺口**，因此不实现：

- 固定 helper 的公开世界书 API 只有 `getLorebooks`、`getCharLorebooks`、`getCurrentCharPrimaryLorebook`、`setCurrentCharLorebooks`、`getChatLorebook`、`setChatLorebook`、`getOrCreateChatLorebook`——**没有任何 persona 访问器**。卡片无法通过助手 API 绑定 persona 书；ST 里它来自用户自己的设置 UI。
- Kevera 目前没有 persona 书绑定入口，所以 `worldinfo_entries_loaded` 投影里的 `personaLore` 为空是**真实**结果（“没有任何 persona 书被绑定”），而不是缺失实现。
- MVU 的 `filter_entries.ts` 对四个组做同样的遍历（`remove_and_check`、`apply_comment_regex_filter`），空组可正常工作。

因此要落地它，需要的是新增绑定存储、Flutter 设置入口与 ST 的 chat → persona → character → global 扫描位次，而不是补一个卡片已在调用的兼容点。当前不建这套面向未来的抽象；等真实卡片或真实需求出现时再按当时的证据实现。

### 2026-09-11：API 37 验收尝试（受阻，根因已定位）

本节记录一次**未完成**的设备验收，以及它定位到的真实原因。结论先行：tools 投影与 `world_info_activated` **没有设备证据**，只有自动化回归。

**已确认可用的部分**。新构建的 x64 debug APK（SHA-256 `dca93d02afda5e8928cd21f1b59c953169ed38c282c657137bc7e8b5740c97cf`，673,639,929 bytes）装入运行中的 `codex_tavern_api37`（`emulator-5554`，16 KB 页）。用内置面板的全局脚本载入探针这个既有通道可用：脚本内容为一行 loader，探针在自己的 realm 里记录到 `{status: 200, length: 2660, evaluated: true}`，即 `fetch` 与 `eval` 都真实执行（早前两次失败只是本地 fixture 尚未重启，不是通道问题）。包内 `assets/tavern-host/runtime.js` 已含 `world_info_activated` 与 `notifyWorldInfoActivated`，确认装入的是本次源码。

**受阻点**。`/trigger` 在本会话中一直以 `tavern_unsupported` 结束，且 Web 侧两个监听器都没有触发。当时把该会话的数据（`ba5b13b7-5122-4239-ad2d-fdf4644dd422`）复制出来，用一次性诊断用例复现 Core 的同一路径，得到以下输出。该用例已在测试清理中移除，输出仅作为本轮历史观察保留：

```text
CONTEXT OK: worldbook_context=null history=9
JS ok: error=String("tavern_unsupported")
```

即 `worldbook_context` 为 null，共享扫描按既有约定拒绝启用的世界书（“未知预算明确拒绝启用的书”），`prepareHistory` 返回 `{error:'tavern_unsupported'}`，Core 计划校验因此以 `tavern_unsupported` 终结——这与本次改动无关。原因在应用配置：本会话开始时该应用的当前模型已是外部网关（`gcli.ggchan.dev`），其模型行没有 context window / response reserve（该值在 UI 选择模型时写入运行时预算），而会话仍绑定启用的世界书。本任务开始前的设备日志显示 01:13 发生过一次与本任务无关的模型切换。

**处置**。这是环境配置变化，不是本任务的验收目标，因此没有通过改写用户配置来绕过：临时加入的 fixture provider/model 行已删除，`active_provider_profile_id` 恢复为原模型，测试脚本恢复为“停用且内容为空”，本地 fixture 已停止。探针与 fixture 脚本当时保留在 `/home/ss/.cache/kevera-tavern-validation/`（`tools-projection-probe.js`、`tools-activation-provider.py`）；此处记录历史位置，不保证当前仍可复用。

**因此**：截至本轮，`tools` 投影与 `world_info_activated` 的证据只有上述自动化回归；当时要在设备上补齐，需要一个带 context window 的确定性 Provider 配置（或用 UI 选择该模型以写入运行时预算）。

### 2026-09-11：原生（非助手）生成的命名世界书激活

**问题**。在此之前，只要会话绑定了一本含启用条目的世界书，普通原生发送就会被 `ensure_no_tavern_worldbooks` 以 `tavern_unsupported` 拒绝（"Worldbook activation outside helper raw generation is not yet implemented"）。助手路径也没有更好：`check_tavern_prompt_dependencies` 在导入预设上直接拒绝世界书，`apply_preset_worldbook` 也拒绝带内容的导入预设。也就是说，导入带 `character_book` 的社区卡后聊天主路径根本无法生成——这是"因代码不全中断进度"最直接的一处。本轮把它补上，没有新增数据源、假 DOM 或第二套扫描。

**实现**。

- `Storage::tavern_worldbook_scan_required` 取代 `ensure_no_tavern_worldbooks`：只回答"这次是否需要扫描"，不再拒绝。没有绑定书、或条目全部 `disable` 时返回 false，普通会话不为 JS 求值付费。
- `CoreInner::apply_native_worldbook`（`generation/tavern.rs`）在原生路径上跑**同一个**共享扫描：Core 自己的受限 QuickJS 求值 `tavern/input.js` 的 `prepareHistory`（`preset=true` 分支），拿到 `worldbook.before/after` 与 `depth_prompts`，经 `RawHistory::apply_preset_worldbook` 交给既有的 `TavernWorldbook` 装配路径（before 作为首个 system 块、after 落在 `chat_history` 锚点之前、depth 组按 depth/role 进入 in-chat 注入）。条目内容宏的效果与助手路径一样经 `commit_tavern_macro_effects` 按作用域版本提交。
- 接线位置在 `assemble_prompt_with_summary` 的原生分支（`tavern_request == None`）。新增的 `commit_tavern_effects` 区分生成（true，提交宏效果）与 prompt 预览 / context summary 预演（false，只算不写）；`prepare_tavern_history` 增加同名开关。
- 导入预设的放置：`interop_runtime::resolve` 现在把 before/after 文本填进预设自己的 `worldInfoBefore`/`worldInfoAfter` 槽位（**不再二次展开宏**，文本已由扫描展开），并在 `interop` 下跳过独立的 before/after 注入；扫描产生的 depth 模块不再受"必须出现在预设布局里"的门控——它是否生效由世界书决定，不由预设编辑器决定。预设导入也不再为这两个标识符报 `preset_inert_marker`。
- 预算：扫描沿用 ST 的上下文预算语义。模型没有 context window 时不再返回含糊的 `tavern_unsupported`，而是新的稳定 code `worldbook_context_unknown`，Flutter 文案直接指向"在模型设置里填写上下文窗口与回复预留"。

**仍然明确失败（不静默）**。条目级 `check()` 未放宽：position 2/3/5/6、vectorized、delayUntilRecursion、sticky/cooldown/delay、`useProbability` 且 probability≠100、group、automationId、triggers、`@@` 装饰器、characterFilter、match* 字段、非法 scanDepth/selectiveLogic 仍在 Provider 之前以 `tavern_unsupported` 终止本次生成。persona 书绑定仍未实现（见上一节）。世界书覆盖参数（`world_info_before/after` overrides）与导入预设的字段覆盖顺序仍未开放，保持原有拒绝。

**验证**。

自动化：Core 575 passed / 0 failed / 8 ignored（新增 4 项），`cargo fmt` 与 `cargo clippy --lib --tests -- -D warnings` 通过；Tavern Web 58 passed（未改 JS）；`dart format`、`flutter analyze`、localization 合约与 audit 回归测试通过；已重跑 `flutter gen-l10n`。新增回归覆盖：

- `native_generation_activates_bound_worldbook_and_commits_entry_macros`：角色卡自带 `character_book`（before/after/at_depth 三条）+ 卡片 `depth_prompt`，原生发送的实际 Provider 请求首条为 before 块、倒数第四条为 after、聊天末尾前一条是 `CARD_DEEP\nDEEP_WORLD`（ST 的 DEPTH_PROMPT 先于 customDepthWI）；canonical 消息保持原文，`{{incvar::nativeRuns}}` 的效果重开数据库后为 1。
- `imported_preset_native_generation_places_scanned_worldbook_in_its_own_slots`：导入预设只声明 `main/worldInfoBefore/worldInfoAfter/chatHistory` 时，扫描结果正好落在预设自己的槽位，depth 组仍进入聊天历史（预设布局没列它）。
- `native_generation_rejects_unsupported_worldbook_rules_before_the_provider`：`useProbability`+probability 50 的条目让本次生成以 `tavern_unsupported` 失败、Provider 零调用；不静默丢条目，也不完成。
- `native_worldbook_activation_names_the_missing_context_window`：未配置上下文预算时以 `worldbook_context_unknown` 失败，而不是含糊的 unsupported。

设备（`codex_tavern_api37` / API 37 / x86_64 / 16 KB 页，`emulator-5554`）。三条验收链：

1. **内容**（fixture Provider `http://10.0.2.2:19081/v1`）：会话 `181decc0`（角色卡 `诸天红线管理局`，character 书 63 条全部启用）的原生发送请求首条即 4,708 字符的世界书 before 块（`# Kevera桥接验收·钟楼来信 2` …），回复 `WORLDBOOK_FIXTURE_OK_2` 落库。
2. **depth 组与条目宏**：会话 `ba5b13b7`（绑定 `APK Worldbook`，两条 position=4 条目）的请求里 `DEPTH:1` 位于用户回合之前、`DEPTH_END`（depth 0 / assistant）位于最后一条；`{{incvar::worldDepth}}` 的结果落库为 chat `worldDepth=1`。
3. **真实 Provider**：把该 provider 的 API Root URL 改回 `https://gcli.ggchan.dev/`，并在模型设置里为活跃模型 `gemini-3-flash-preview-search` 写入上下文窗口 128000 / 回复预留 4096（这同时确认了上一节遗留的"未知预算"环境阻塞）。会话 `743dbed3`（同一张卡与同一本世界书）的原生发送不再被拒绝，模型流式返回整段剧情并跑完 `update_scene_state` 工具循环，generation 终态 `completed`；UI 的 Prompt Preview 同时显示 `system / Custom prompt · world_info_before`（约 4195 tokens）与同一份世界书正文。

证据文件：`/home/ss/.cache/kevera-tavern-validation/native-worldbook-provider.py`、`native-worldbook-provider-requests.jsonl`、`native-worldbook-provider.log`。三条链接收时安装的 debug APK 为 813,610,671 bytes：内容链与 depth 链在 `e699307c4592e61ac114f59f3d2bdbae49306d1ccac261e97ca025c214002fec` 上，真实 Provider 链与最后一次 fixture 复跑在 `943fc1a72850ae34270fdbfeb39541a3ea7cb2eb3847403c688689b5764d0702`（即加入 `worldbook_context_unknown` 与激活预算前置检查之后的源）上；两次之间只有错误码与文案差异，扫描路径未变。此后又修掉两处与本轮同源（均来自 `c84e00a`）的红灯门：`lib/tavern/tavern_page.dart` 未完成的 Ke 化（`AppBar`/`TextButton` → `KeAppBar`/`KeButton`/`KeIconButton`，触碰 `ui_kit_controls_test` 的退役控件守卫），以及 `ChatPage` 的 `PopScope` 在组合输入框菜单打开时仍执行离开聊天（`ChatComposer` 现在上报菜单可见性，页面据此让菜单消费该次返回；`chat_overlay_layout_test`）。最终 debug APK 为 `ea35384c0bbdfd550dfc0d6e8e6b5b0ecb720e339ae0fd707d24e20d0e934718`，已装入模拟器并完成助手面板开关与聊天渲染的冒烟检查；Flutter 全量 283 项通过。模拟器上该 provider 的 API Root URL 已恢复为 `https://gcli.ggchan.dev/`，活跃模型仍是 `gemini-3-flash-preview-search`（本轮为其写入 128000/4096 的上下文预算），本地 fixture 已停止。

**仍未验收**：HyperOS 真机；Cyberpunk/MVU 那张卡的原生整卡流程（本轮只用它的世界书做绑定面证据，没有跑它自己的 macro-like 与响应链）；`world_info_activated` 与 `tools` 投影的设备证据仍只有自动化回归（见上一节）。条目宏在每次生成都会重算（与 ST 一致）；扫描失败不提交部分效果，但已提交的历史效果不会因随后失败而回滚。

### 2026-09-11：原生生成的预设经典宏与深度备注

**问题（有实测证据）**。绑定导入预设后，原生装配把预设/卡片的字段原样交给 Provider：Core 探针显示请求里出现字面量 `MAIN {{getvar::mood}} {{random::a,b}}`，`mood=calm` 从未生效；上一节的 `check_tavern_prompt_dependencies` 只对助手/trigger 路径硬拒绝，普通发送则是静默泄漏模板文本。用户自己的两份预设（`双人成行v10.0—青云上`、`三人逆行v10.0`）在**启用**的条目里就用了 494 次 `{{getvar}}/{{setvar}}/{{incvar}}` 与 46 次 `{{random}}`，因此这条路径直接影响它们。

**实现**.

- 新增 `tavern/input.js` 的 `evaluatePromptTexts(serialized)`：复用与助手完全相同的 `textContext`（`evaluateClassicMacros`）对一批文本求值，返回 `{texts, variables}`；`tavern_unsupported` 时返回 `{unsupported:true}` 且**不提交任何变量**（与输入路径一致）。
- `CoreInner::expand_native_prompt_macros`（`generation/tavern.rs`）把 `PromptConfiguration` 中会被渲染的字段（system prompt、scenario、character definition（无卡片时）、persona、启用的模块、示例对话、卡片的 description/personality/scenario/mes_example/system_prompt/post_history_instructions，以及卡片 creator_notes —— 后者只为效果求值）批量求值并写回；效果经 `commit_tavern_macro_effects` 按作用域版本提交。只有含 `{{` 的字段才触发 JS 求值，普通会话零开销。prompt 预览传 `commit_effects=false`，只算不写。
- `{{random}}` / `{{random::a::b}}`（ST 的两种写法等价，也支持 `1-5` 区间）在**有 seed 时**才注册为受支持宏；`Core` 为每次请求生成一个 seed，因此一次请求内的每次求值一致，而未提供 seed 的助手/Web 路径继续显式拒绝 `random`（两侧必须一致，不能各掷一次骰子）。
- 字段归属只有一处：`RawHistory::apply_expanded_fields` 把扫描已经展开过的卡片字段写回配置，`prepare_history` 的 `expand_fields` 在渲染字段的路径上传 `false`（Core 自己展开）——ST 的 base 字段 pass 仍然只在助手 raw/preset 路径执行一次，`creator_notes`/深度备注的既有计数不变。
- 删除整段 `check_tavern_prompt_dependencies`（含"预设扩展依赖"、"Prompt requires unsupported macros"、"creator-note macros"、"character depth injection" 四项硬拒绝，共约 4 KB）：字段由上面的 pass 真正求值，无法求值的宏由 evaluator 显式失败；预设 `extensions` 里的未知键（例如 `SPreset.ChatSquash/MacroNest/RegexBinding/ToolBindings`）是宿主元数据，导入时已作为 inert 报告，不再阻断生成。深度备注的注入不再要求绑定世界书：`tavern_worldbook_scan_required` 为假时 `has_tavern_depth_note` 仍会让同一次扫描运行（深度备注不需要上下文预算，因此也不需要模型上下文窗口）。

**边界**. 未注册表达式（Vue 模板等）仍按 ST 保留字面量；已知宿主依赖（`{{time}}`、`{{pick}}`、`{{outlet}}`、`{{if}}`、嵌套宏等）在任何路径都显式失败，Provider 不会被调用；`{{pick}}` 尚未实现（ST 语义按聊天稳定，Kevera 的 seed 是每请求的，不冒充）。深度备注的 base 读取仍是两次（与 ST `prepareAndOverrideData` 相同的计数，写宏因此执行两次）。被卡片 `system_prompt` 覆盖的预设 system prompt 仍会执行其宏效果，但文本不进入请求。

**验证**。Core 578 passed / 0 failed / 8 ignored（新增 3 项：宏展开与提交、seed 下 `random`/`{{time}}` 的两侧行为、扩展元数据 + 无世界书深度备注）；`cargo fmt`、严格 Clippy 通过；Tavern Web 59 passed（新增 seeded random 用例）；Flutter analyze 与 283 项测试通过；`tavern && npm run build` 已重建 APK 内 bundle（`runtime.js` 含新的 `seededRoll`）。

设备（`codex_tavern_api37` / API 37 / x86_64，`emulator-5554`，debug APK 813,610,671 bytes，SHA-256 `f5018367c9014b416f42c4cc76ff8938f35ad1823bd16c81a4314c5f49e2f843`）：在预设编辑器里把 Default 预设的 system prompt 设为 `NATIVE MACRO PROBE RUNS {{incvar::presetRuns}} PICK {{random::alpha,beta,gamma}}`，用 fixture Provider（`http://10.0.2.2:19081/v1`）捕获原生发送：

- 第一次请求首条为 `NATIVE MACRO PROBE RUNS 1 PICK beta`，全部消息中**没有任何 `{{`**；同一次会话的第二次请求为 `NATIVE MACRO PROBE RUNS 2 PICK gamma`（读回上一次提交的 `presetRuns=1` 后自增，`random` 因每请求 seed 重新掷出）。
- SQLite 中 `chat:<conversation>` 的 `tavern_variables` 分别为 `presetRuns:1`（两个不同会话各自独立），与请求文本一致。
- 验收后 Default 预设的 system prompt 已恢复为 `You are a helpful assistant.`，provider 的 API Root URL 已恢复 `https://gcli.ggchan.dev/`，本地 fixture 已停止。

**仍未验收**：HyperOS 真机；用户那份 1.2 MB 真实预设的整份导入（未在设备上导入，只用等价的可求值宏集合做了设备验证）；`{{pick}}`、`{{time}}` 等宿主宏；`world_info_activated` 与 `tools` 投影的设备证据。

### 2026-09-11：宿主时间宏与每请求宏戳

**问题**. 上一节把预设字段交给了共享宏求值器，于是**已知宿主依赖从"泄漏字面量"变成"显式失败"**：Core 探针确认卡片描述里的 `{{time}}` 让整次原生生成以 `tavern_unsupported` 结束（探针输出 `PROBE FAILED: tavern_unsupported`）。ST 用 moment 在浏览器 locale 下渲染这些宏，卡片与预设里都很常见，因此这条路径仍然会中断生成。

**实现**.

- `tavern/upstream/st/macros.js` 新增 `{{time}}`、`{{date}}`、`{{weekday}}`、`{{isotime}}`、`{{isodate}}`、`{{datetimeformat <format>}}`、`{{time_UTC±N}}`，语义按固定 revision `8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8` 的 `public/scripts/macros.js` 核对（该文件已临时取回比对，未 vendor）。`datetimeformat` 支持 moment 记号子集（YYYY/YY/MMMM/MMM/MM/M/DD/D/dddd/ddd/HH/H/hh/h/mm/m/ss/s/A/a），`time_UTC±N` 打印该偏移下的墙上时间。
- **只有拿到 stamp 时才注册这些 pass**：Core 每次请求生成一个 `MacroStamp { seed, time }`（seed 为 UUID，time 为 SQLite `strftime('%Y-%m-%dT%H:%M:%SZ','now')` 的 UTC 时间戳），随 context 进入 JS；JS 用设备本地时区字段渲染。没有 stamp（例如输入框宏路径）时这些宏仍显式失败。
- **两侧一致**：助手历史的 context 携带 `macro_seed`/`macro_time`，Web 预览把这两个值原样回传进 plan（`HistoryPlan.macro_seed/macro_time`，均为可选字段），Core 重算使用同一份值；没有 plan 的原生路径由 Core 自己盖戳。因此"Web 预览 vs Core 重算"仍然逐字节一致，`{{random}}` 与时钟宏不再各掷一次骰子。原生路径的扫描与字段 pass 共用同一个 stamp。
- Core 的 QuickJS **没有 Intl**（实测 `typeof Intl === 'undefined'`），所以 `{{time}}`/`{{date}}`/`{{weekday}}` 用固定形式（`HH:mm`、`YYYY-MM-DD`、英文星期名）而不是 moment 的 locale 串（`LT`/`LL`/`dddd`），这是有意的偏差并已记录；本地时区解析正常（实测 `getTimezoneOffset()` 随设备返回 -480）。

**验证**。Core 580 passed / 0 failed / 8 ignored（新增 2 项：stamp 下的时钟宏与 seeded random 在同一请求内一致、助手 plan 回传 stamp 后扫描仍与 Web 预演一致）；`cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings` 通过；Tavern Web 60 passed（新增时钟宏用例，含"无 stamp 仍拒绝"）；Flutter analyze 与 283 项测试通过；bundle 已重建（`runtime.js` 含 `stampOverrides`/`momentFormat`）。

设备（`codex_tavern_api37`，`emulator-5554`，debug APK 813,610,671 bytes，SHA-256 `a95d5a2f0475f8124e392474625dc95a03d95773a68fd0f66acfb4a2c2b059fa`）：把 Default 预设的 system prompt 设为 `CLOCK PROBE {{isotime}} {{isodate}} {{weekday}} {{time_UTC+0}}`，fixture Provider 捕获到的请求首条为 `CLOCK PROBE 03:19 2026-09-11 Friday 19:19`——设备本地时间（+08）、本地日期、英文星期名与 UTC+0 墙上时间都与宿主 `date` 输出一致，且所有消息中没有任何 `{{`。验收后 Default 预设与 provider URL 均已恢复（`You are a helpful assistant.` / `https://gcli.ggchan.dev/`），本地 fixture 已停止。

**仍未验收 / 已知偏差**：`{{time}}`/`{{date}}`/`{{weekday}}` 的格式与 moment 的 locale 串不同（Core 无 Intl、无浏览器 locale）；`{{idle_duration}}`（需要消息时间戳）、`{{pick}}`（ST 按聊天稳定，Kevera 的 seed 是每请求的）、`{{outlet}}`、`{{input}}`、`{{model}}`、`{{if}}`、嵌套宏仍显式失败；输入框宏路径（`prepare`）没有 stamp，其中的 `{{random}}`/时钟宏仍拒绝；HyperOS 真机未验收。

### 2026-09-11：`{{pick}}` 与 ST 列表语义对齐

**问题**. `{{pick}}` 仍在显式拒绝之列，而带"同一聊天内稳定的随机"的卡片与预设会用它，因此这些卡的原生生成仍会中断。此外上一节给 `{{random}}` 加的数值区间形式（`{{random::1-5}}`）并不存在于 ST。

**实现**.

- 依据固定 revision `8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8` 的 `public/scripts/macros.js` 对齐两者：列表按"含 `::` 时按 `::` 切、否则按未转义逗号切并 trim（`\,` 保留为字面逗号）"；`{{random}}` 只做列表均匀取值，**删除了数值区间扩展**（ST 对单个值原样返回，例如 `{{random::1-5}}` → `1-5`）。
- `{{pick}}` 按 ST 的语义实现：seed 由聊天身份、被替换的原文与宏在该原文中的位置组成，因此同一聊天、同一文本、同一位置永远得到同一项（换聊天或改文本才会变）。它不需要每请求 seed，只在快照带有聊天身份时注册。
- 聊天身份通过 Core 的 `text_snapshot` 投影（新增 `conversation_id`）进入 `macroEnvironment` 的 `macro_chat`；Web 预览与 Core 重算拿到的是同一份投影，因此两侧选择一致，不会产生 `tavern_conflict`。缺少聊天身份的路径（输入框宏）继续显式拒绝。
- 与 ST 的差异只在哈希取值方式：字符串哈希与 ST 的 `getStringHash` 相同，但索引推导不是 ST 的 seedrandom 抽签，因此选择项稳定但不保证与 ST 逐项相同。

**验证**。Core 580 passed / 0 failed / 8 ignored（`{{pick}}` 用例覆盖：同一聊天两次生成选择相同、结果属于列表、`{{random::1-5}}` 保持字面量、`{{outlet::}}` 仍失败且 Provider 零调用）；`cargo fmt`、严格 Clippy 通过；Tavern Web 61 passed（新增 pick 稳定/无身份拒绝/区间形态用例）；bundle 已重建（`runtime.js` 含 `pickChoice`）。设备证据见本节后的验收小节（同一次会话两次生成的 pick 值一致）。

**仍未验收**：HyperOS 真机；`{{idle_duration}}`、`{{outlet}}`、`{{input}}`、`{{model}}`、`{{if}}`、嵌套宏仍显式失败。

### 2026-09-11：世界书 outlet 位置与 `{{outlet::key}}`

**语义核对**. 取回固定 revision `8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8` 的 `public/scripts/world-info.js`、`script.js`、`openai.js`、`macros.js` 后确认：

- outlet 条目（`position: 7`）与其它条目走**同一套激活逻辑**（constant/关键词/递归都适用），激活后按同一 `sortFn` 排序，内容同样先过 `getRegexedString(..., WORLD_INFO, {depth: atDepth ? entry.depth : null, isPrompt:true})`，空内容直接丢弃。
- 位置分发阶段 outlet 走独立分支：`WIOutletEntries[entry.outletName].push(content)`，没有 `outletName` 的条目在 ST 里只 `console.warn` 并跳过（它无法被任何宏引用）。
- `script.js` 扫描后把它写成 `setExtensionPrompt(CUSTOM_WI_OUTLET(key), value.join('\n'), extension_prompt_types.NONE, 0)`——**`NONE` 表示不做任何位置注入**，只供宏读取；`macros.js` 的 `{{outlet::(.+?)}}` 读 `getOutletPrompt(key)`，未知名返回空串。

**实现**.

- `tavern/upstream/st/worldbook.js`：`check()` 接受 position 7；最终分组循环里 outlet 条目按 `outletName` 归并（`\n` 连接，顺序与 ST 的 push 顺序一致），无名字的条目按 ST 行为跳过；扫描结果新增 `outlets`。
- `tavern/input.js` 把它带出 `prepareHistory`（`RawHistory` 增加可选的 `outlets`，因此 plan 的 Web/Core 逐字比较也覆盖它）；`macro_environment.js` 以 `macro_outlets` 暴露给宏求值器，`macros.js` 在存在该映射时注册 `{{outlet::key}}`（未知 key → 空串，与 ST 一致）。
- Core 侧：`apply_native_worldbook` 把扫描得到的 outlets 返回给调用方，原生发送、原生 `/trigger` 与助手预设路径都把它们注入字段求值用的快照，因此在**卡片描述或预设模块**里的 `{{outlet::key}}` 与 ST 一样能读到本次扫描激活的 outlet 内容（ST 的字段渲染发生在扫描之后，因此两者一致）；outlet 内容本身从不按位置注入。

**验证**. Core 581 passed / 0 failed / 8 ignored（新增：outlet 只经宏出现、内容恰好两处、无字面量）；Tavern Web 62 passed（新增：outlet 不进 before/after/depth、未命名条目被跳过、仍激活计数、未知 key 为空、position 8 仍失败）；`cargo fmt`、严格 Clippy 通过；bundle 已重建。

设备（`codex_tavern_api37`，`emulator-5554`，debug APK SHA-256 `1efa48e5c7a3514b11faa46e1ba34b69c6e8c5c1684fe244b98441abf10c61e3`）：推送一张带 `character_book` 的合成卡（一条 `before_char`，一条 `after_char` + `extensions.position=7/outlet_name=main`）并从 Characters 导入；首绑定时 Core 按需把嵌入书写入 `tavern_worldbooks`（`OutletAuditLore`）并绑定为该角色的 primary，SQLite 中两条条目分别是 `position=0` 与 `position=7 / outletName=main`（存储回环确认）。该会话的 Prompt Preview（不发 Provider 请求）显示 `system · Character` 为 `AUDIT OUTLET_DEVICE`（卡片描述里的 `{{outlet::main}}` 展开为 outlet 条目内容）、`system · world_info_before` 为 `BEFORE_DEVICE`，且 `OUTLET_DEVICE` 在整份提示词中**只出现这一次**——与 ST 的 `NONE` 放置一致。验收后已删除该合成卡与两个审计世界书、解绑聊天、移除推送文件；本轮未新增真实 Provider 请求。设备端另确认：上游 helper 的条目模型（JS-Slash-Runner 4.9.5）没有 outlet 类型，帮助脚本无法创建 outlet 条目，这类条目只来自卡片内嵌世界书——因此该验证走真实导入路径。

**仍未做**：嵌套宏（`{{setvar::x::{{getvar::y}}}}` 等）仍需核对 `MacroEngine`/`MacroEnvBuilder` 的展开次数与顺序；`{{idle_duration}}`、`{{input}}`、`{{model}}`、预算类宏仍显式失败。另有两处自动化产生的残留（一个只含开场白的 "Outlet Audit" 会话、一个 "Generation interrupted" 的 New chat），长按删除手势在本环境未被 UiAutomator 触发，留给用户手动删除。

### 2026-09-11：卡片/预算宿主宏与"剩余未实现"的证据化判定

**新增的宿主宏**（依据固定 revision 的 `script.js`/`macros.js`）：

- `{{chardepthprompt}}`、`{{creatornotes}}`、`{{charversion}}`/`{{char_version}}`、`{{greeting}}`/`{{charfirstmessage}}`（含 `::N` 索引：0 = `first_mes`，N ≥ 1 = 第 N 条 `alternate_greetings`，越界为空串）——值来自 Core 已有的卡片运行时投影；`character_version` 由 `load_tavern_snapshot` 新增转发。
- `{{maxPrompt}}`/`{{maxPromptTokens}}`、`{{maxContext}}`/`{{maxContextTokens}}`、`{{maxResponse}}`/`{{maxResponseTokens}}`——`script.js` 的 `getMaxPromptTokens()` 定义为 `getMaxContextTokens() - getMaxResponseTokens()`，因此分别取当前模型的上下文窗口、回复预留与两者之差；`history_context` 把它们放进同一份快照投影，字段 pass 也注入同一份值，Web 预览与 Core 重算因此一致。
- 这些宏只在对应值存在时注册：没有卡片运行时字段或未设置上下文窗口的会话继续显式失败，不返回空串。

宿主 `bootstrap` 现在也投影同一份活动模型预算，供 `substitudeMacros` 使用；刷新快照会同步更新该值。输入和输出宏的 Core 重算使用相同投影，避免 Web 已展开预算宏却在提交时因结果不一致而拒绝。

**剩余未实现项的判定（有证据，不再当作缺口）**：

- **嵌套宏**（`{{setvar::x::{{getvar::y}}}}`）：固定 revision 的 `script.js` 显示嵌套宏属于 `power_user.experimental_macro_engine` 才启用的实验引擎（`substituteParamsLegacy` 只在检测到嵌套/`{{if}}`/作用域宏等特征时弹出实验引擎引导，默认关闭；旧引擎用 `[^}]*` 捕获，遇到嵌套会产出残缺文本）。因此"显式拒绝"是与**默认** ST 一致的兼容行为，不是缺功能；实现它等于实现一个 ST 默认关闭的实验特性，本仓库不做（`docs/tavern_helper.md` 的边界保持不变）。
- **`{{input}}`**：ST 取的是聊天输入框的当前文本（`$('#send_textarea').val()`）。Kevera 的草稿是 Flutter 本地状态，Core 不持有；用"已保存的上一条用户消息"冒充会在语义上写错，因此不实现（已在边界列出）。
- **`{{idle_duration}}`**（需要消息时间戳的人类可读时长）、`{{roll}}`（骰子公式解析）、`{{banned}}`、`{{mesexamples}}`（需 ST 的 instruct 示例格式化）、`{{model}}`：仍显式失败。
- 判定依据：对本地缓存的 552 个社区卡/预设相关文件做宏名统计，实际用到的是 `{{user}}`/`{{char}}`（数千次，早已支持）、`{{random}}` 51、`{{time}}` 6、`{{pick}}` 5、`{{input}}`/`{{model}}`/`{{roll}}` 各 2、其余（含 `{{outlet::}}`、`{{idle_duration}}`、各预算宏、各卡片宏）各 1 次，且这些"各 1 次"集中在宏参考表而非卡片逻辑里。

**验证**。Core 581 passed / 0 failed / 8 ignored（新增：预设字段里的 `charversion`/`creatornotes`/`chardepthprompt`/三个预算宏同时展开、无字面量）；Tavern Web 63 passed（新增：同一批宏的取值、`{{greeting::N}}` 索引与越界为空、缺少投影时仍拒绝）；`cargo fmt`、严格 Clippy 通过；`flutter analyze` 与 283 项 Flutter 测试通过；bundle 已重建。设备（`codex_tavern_api37`，`emulator-5554`，debug APK SHA-256 `cc06af8df0981e12a4e1929b7969c99f1a2184ae53ce4f16c29a8c7d899b1c41`）：把 Default 预设的 system prompt 设为 `BUDGET {{maxContext}} {{maxResponse}} {{maxPrompt}}`（会话无角色卡）后，Prompt Preview 显示 `BUDGET 128000 4096 123904`——正好是活动模型的上下文窗口、回复预留与两者之差，且全程无 `{{`、无 Provider 请求。同一会话若使用 `{{chardepthprompt}}`（无卡片运行时字段）预览则以 "Could not build prompt preview." 明确失败，即缺值路径仍然显式报错而不是渲染空串。验收后 Default 预设与 provider URL 均恢复。

### 2026-09-11：缺陷审计三轮修复与五轮无缺陷复核

本轮以"找缺陷、修复、最小验证"为节奏复核了共享宏、世界书扫描、原生生成路径、消息/变量 API 与宿主接线，共定位并修复三处真实缺陷（外加一处无行为影响的重复键）。

**已修复**.

- `{{time_UTC±N}}` 在**没有**每请求时间戳的路径（输入框宏）静默保留字面量，而 `{{time}}`/`{{date}}`/`{{weekday}}`/`{{isotime}}`/`{{isodate}}`/`{{datetimeformat}}` 都显式失败。原因是"已知宿主依赖"守卫的 `(?=[:\s]|$)` 前瞻不匹配 `+8`/`-5` 这类后缀形式，于是该 token 既没有注册成 pass 也没有进入拒绝名单。已把守卫改为 `time_utc(?:[-+]\d+)?`，与文档第 902 行"没有 stamp 时时钟宏仍拒绝"的既有契约一致。
- 卡片只有 `alternate_greetings`、没有 `first_mes` 时，`{{greeting::N}}`（N ≥ 1）以 `tavern_unsupported` 中止整次生成，尽管要取的第 N 条问候确实存在。注册条件原先只检查 `typeof card.greeting === 'string'`，而替换函数本身已经按 `card.alternate[index - 1]` 取值。现改为"`first_mes` 是字符串或 alternates 非空"才注册，索引 0 用 `card.greeting ?? ''`，避免把 `null` 渲染成 `"null"`。
- **原生（非助手）发送从不执行卡片 `creator_notes` 里的写入宏。** 原生装配把 JS 的 eager 字段 pass 传 `expand_fields=false`（"Core 自己渲染卡片字段"），而 Core 的 `native_macro_fields` 只覆盖会被渲染的六个卡片字段，`creator_notes` 不在其中；更糟的是 `expand_native_prompt_macros` 只在"某个字段含 `{{`"时才继续，因此当唯一带宏的字段就是 creator notes 时，整段 pass 直接早退。ST 的 eager pass 对 creator notes 只求效果（其文本不进请求），所以这是静默丢失副作用。修复：`CardPromptFields` 增加 `creator_notes`，`NativeMacroField` 增加只求效果的 `CardCreatorNotes`，`expand_native_prompt_macros` 新增 `eager_card_fields` 参数——只有原生装配传 `true`（助手 `generate` 与 `/trigger` 传 `false`，因为那里的 JS 字段 pass 已经执行过一次，重复执行会改变两侧宏计数并触发 `tavern_conflict`）。该字段追加在批次末尾，因此不影响此前各字段的既有计数。
- `text_snapshot` 里 `"greetings"` 键重复出现两次（值相同，无行为影响，纯重复语句），已删除其中一处。

**后续修复**. 原生生成现在也按酒馆 eager 字段 pass 求值 `first_mes` 与 `alternate_greetings` 的写入宏，即使该问候语未插入当前会话。提示词配置从角色记录读取当前问候语，避免合并卡片时的空占位覆盖它们。只提交宏效果，不改写已保存的问候消息；普通历史内的动态宏限制仍按第 611 行执行。

**后续修复**. 酒馆快照的 `greetings` 也读取已合并的当前角色字段。`update_character_full` 修改问候语后，宏上下文立即使用新值，不再从导入时保存的原始卡片读取旧文本。

**后续修复**. 旧版角色卡只有 `creatorcomment` 时，卡片解析器已将其视为作者备注；提示词字段和酒馆快照现在采用相同的回退规则，使该字段中的宏在原生生成时生效。

**验证**. Core 583 passed / 0 failed / 8 ignored（新增 `native_generation_runs_card_creator_notes_macro_effects`：只有 creator notes 带写入宏时原生发送也必须提交该效果，修复前为 `Null`、修复后为 `1`）；`cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings` 通过；Tavern Web 63 passed（新增 `{{time_UTC+8}}` 在无 stamp 时仍拒绝、`first_mes` 缺失时 `{{greeting::N}}` 取到第 N 条 alternates）；`tavern && npm run build` 重建的 `runtime.js` 与源码重新构建的结果逐字节一致。修复后连续五轮复核（世界书扫描与 outlet、消息/变量/macro-like/正则宿主、`/trigger`/`st_host`/`generation`/`prompt_hook`、变量投影 `variables.js`、脚本树宿主与默认槽位顺序）未再发现新缺陷；这五轮均为自动化与源码比对，**没有**新的 APK/设备证据，HyperOS 真机与本轮改动对应的设备验收仍未进行。

### 2026-09-11：外部审计 8 项缺陷的复核与修复

一份针对 `f1c28811bf8ac52d3e7a5a31b8eaa24b6bcb6951` 的外部审计（审计方自行声明了覆盖边界：无完整 checkout、无 Rust/Flutter 工具链、无真实浏览器/设备）列出 8 项缺陷，其中 3 项有隔离探针复现。本轮逐项回到工作树核对，**8 项全部确认存在**，并按审计建议的顺序修复 7 项；第 8 项（流式成本）与一处语义偏差按下文理由明确不修。

**已修复**.

- **`/trigger` 的刷新守卫按 RPC 次数计数（P1）**。宿主把 `pendingTriggers++` 放在传给 `createSlash` 的通用 RPC 包装器里，于是 `trigger` 与 `completePrompt` 各计一次、终态刷新只减一次，成功的一次 `/trigger` 就让后续所有普通刷新被 `refreshFromCore` 短路（助手 realm 停留在旧快照，原生已显示新内容）。取消路径同样会泄漏。现由 `createSlash` 拥有一个按 `trigger_id` 的**任务集合**：启动登记一次，`finally` 释放一次；`completePrompt`、`cancelTrigger`、断连回执都不是任务。`refreshFromCore` 通过 `slash.activeTriggers()` 查询。同时把「任务结束后那次普通刷新」也移到任务释放之后（`createSlash` 的 `finally`），因此触发消息仍在守卫下渲染，而它之后那次读取是真的普通刷新。`host.js` 里那段「队列内刷新会死锁」的注释所描述的约束（文档 2026-09-09 节记录的 pendingTriggers 死锁修复）保持不变：守卫仍然覆盖整个任务窗口。
- **提示词回调越过尚未结束的世界书激活监听器（P1）**。Core 用自己的通道发 `prompt`，与「历史准备里 `await notifyActivated`」之间没有全局顺序屏障，因此激活监听器先 await、再初始化变量时，提示词回调可能读到旧变量并提交。`tavern/host.ts` 现在持有**就绪门**：历史准备在派发计划前 `openHistoryGate`、在其监听器全部结束后 `closeHistoryGate`，`/trigger` 与助手 `generate` 两条独立分发路径在调用 `completePrompt` 前都 `awaitHistoryGate`。这是状态依赖而非固定延时；未被打开或已释放的门不构成等待。门归属于**开门的那个任务**（`HistoryGate` 句柄，不是 generation id 上的全局表），因此同名 id 被重用时旧准备既不会继承、也不会释放新任务的门（2026-09-11 二次复核修复）。任务到达终态或被断连时由终态释放门与刷新守卫，因为此时已没有读取者；`completePrompt` 也在跑任何监听器之前先校验任务是否还活着。
- **设置快照替换使脚本持有的嵌套对象失效（P2）**。`stHost.replaceSnapshot` 原先删除 `extensionSettings` 的全部键再克隆整个 incoming 树，脚本常见的 `const config = extensionSettings.MyScript; config.enabled = true; saveSettingsDebounced()` 因此写进孤儿对象，即使 revision 完全没变也会丢修改。现在 revision 未变即为 no-op，真正的外部变化按「原位采用」写入已发布的同一批对象（数组保持同一实例、对象递归采用、被移除的键仍然删除）。数组元素同样原位采用，`config.rules[0]` 这类引用在外部只改其他字段时不会被替换（2026-09-11 二次复核修复）；身份跟随**位置**（与对象跟随键一致），被重排、替换或删除的元素不再被承诺引用，脚本对它的写入会落在该位置上现存的元素里，而不是落进一份不会被保存的孤儿。
- **改绑角色后卡片宏上下文部分过期（P2）**。`refreshFromCore` 只重发快照中的一小部分字段，`{{charversion}}`/`{{greeting}}`/`{{charcreatornotes}}` 仍来自启动时绑定的卡片。现以**一份字段清单**（`labels`、`macro_environment`、`send_if_empty`、`regexes`、`depth_prompt`、`creator_notes`、`character_version`、`greetings`）整体投影，避免初始化与刷新各抄一遍字段。
- **普通刷新覆盖世界书编辑草稿（P2）**。面板每次刷新都 `replaceChildren()` 重建控件（连与消息无关的刷新也会重建，并额外付出一次 RPC），未保存的名称/内容/启用状态因此丢失。现在只在世界书投影真正变化时重建；Core 快照记录全部书籍的版本，包括未绑定但正在编辑的书，因此外部修改也能触发重建。未保存输入存放在 DOM 之外的草稿表（`worldbook_drafts.js`，按书名 + 条目 uid），重建时恢复，保存或删除该条目才清除。**只有被真正编辑过的条目才持有草稿**：仅被显示过的条目跟随存储值，因此零输入时的外部更新在下次渲染立即可见（2026-09-11 二次复核修复：此前每次渲染都无条件建立草稿，等于把已显示条目全部当成草稿，外部更新被首个显示值遮蔽、保存按钮再把旧值写回）；保存写入的是点击保存时捕获的那一版草稿，保存进行期间产生的新编辑不会被这次保存清除。**仍存在的取舍**：同一书名 + 同一条目 uid 被外部改动、而本地又有该条目的草稿时，草稿优先且**不会**给出冲突提示（审计建议的「明确提示冲突」需要新增本地化文案与提示控件，本轮不引入）；保存走的是 `updateWorldbookWith` 的「先读当前书 → 只覆盖该条目的三个字段」，因此该条目的其他字段以及其他条目的外部改动不会被丢。
- **桥断连后持久化屏障返回成功（P2）**。`_bootstrapped = false` 把「从未启动」与「已启动但桥断了」合并成同一状态，`_barrier` 因此对后者直接返回 true。现在 `TavernBridgeState` 显式区分四种状态（idle/ready/lostBeforeStart/lost），只有 `lost` 使屏障失败并进入既有的显式放弃流程；从未挂载助手的普通聊天不受影响。
- **GeckoView 缺少 `GeckoSession.PromptDelegate`（P2）**。GeckoView 只提供引擎，`<select>`（助手自带的世界书选择框就是一个）、`confirm()`、`prompt()`、`alert()`、`<input type=file>` 必须由嵌入方实现，否则控件能渲染、能点击、永不回话。新增 `TavernPromptDelegate`，接通 alert / button / text / choice（menu/single/multiple，`<optgroup>` 展平、分隔符与 disabled 项不计入）/ file（`ACTION_OPEN_DOCUMENT`，单选与多选、mime 过滤、以 `confirm(context, uris)` 回话）。一个提示只回答一次（GeckoView 对二次 confirm/dismiss 抛异常，且一次交互可能同时触发按钮与取消），`dispose()` 会关掉对话框并释放未回话的提示，文件选择结果按既有文档通道的模式经 `MainActivity.onActivityResult` 转发。

API 细节按**锁定的 AAR**（`org.mozilla.geckoview:geckoview:155.0.20260903215306`）核对，未凭记忆：该版本每个 prompt 子类各自持有 `confirm(...)` 重载，`AlertPrompt` 没有公开 `confirm()` 且文档说明它「只能 dismiss」，按钮/选择/文件类型常量分别位于 `ButtonPrompt.Type`（POSITIVE=0、NEGATIVE=2）、`ChoicePrompt.Type`（MENU=1、SINGLE=2、MULTIPLE=3）、`FilePrompt.Type`（SINGLE=1、MULTIPLE=2、FOLDER=3）。

**明确不修（有依据，不冒充已完成）**.

- **流式增量的累计全文与无背压队列（F08）**。审计的量级推导成立：每个 delta 都随请求带上累计全文，重复传输量为 O(N²)；Rust 端每次还要加载快照并求值共享 JS。但它同时给出「不要粗暴合并增量后假装等价」的约束，而这属于 Generation 模型与流式语义的改动，验收必须在真实设备上以 payload/队列上限与取消后的行为为准。本轮没有设备环境，也不愿在没有测量的情况下改流式语义，因此**记录为已知未修项**：它需要「有界队列/背压 + 降低重复快照成本 + 明确保留逐增量副作用语义」一次成型的改动与设备测量，而不是顺手合并 delta。
- **`creator_notes` 的执行顺序偏差**。审计把它列为「需真实请求捕获确认」的语义偏差，本轮核对了仓库内固定 ST 源码后确认差异比该条描述更大：`tavern/upstream/st/character_fields.js`（改编自 ST `script.js` 的 `getCharacterCardFields`）的字段顺序是 charprompt → 示例 → description → personality → persona → scenario → charinstruction → depth_prompt → creator_notes → 问候语，而 `native_macro_fields` 的顺序是 system_prompt → scenario → 定义 → persona → 卡片 description/personality/scenario/示例/system prompt/instructions → 模块 → 示例对话 → **creator_notes 追加在末尾**（2026-09-11 上述 creator notes 修复所放的位置）。也就是说差异不只在 creator_notes 一处，整个原生批次与 ST 的字段顺序都只是近似。只在末尾挪动 creator_notes 并不能让原生批次「与 ST 一致」，反而会改动既有宏计数的回归基线；正确做法是以一个「字段宏互相依赖变量」的 fixture 先确定应采用哪一侧的顺序（原生批次是否需要完全采用 ST 顺序，还是维持现状并写明差异），因此本轮只把证据记录在此，不做半程修改。助手路径不受影响：`expand_fields=false` 时 Core 不跑字段 pass。
- **F07 未覆盖的委托**。auth、颜色、日期时间、popup、share、redirect、before-unload、文件夹上传、autocomplete、identity、证书提示仍未实现，保持接口默认的「未处理」行为，**不**声称可用。它们需要各自的设备验证清单，而不是一次性的整体宣告。
- 审计提到的 `worldinfo_scan_done`、persona 书绑定、`generate` 参数白名单等属于既有已声明限制，本轮未改（结论与文档前述各节一致）。

**验证**. Core 583 passed / 0 failed / 8 ignored（本轮未改 Rust，`cargo test` 全量通过）；Tavern Web 35 passed（新增 5 项：提示词回调与取消不产生任务且任务结束后归零、提示词回调在受控激活监听器释放前不发送 `completePrompt`、助手 `generate` 同样等待该门、失败触发不留任务、设置对象在「无变化刷新」后保持同一引用且真实变化被原位采用并仍能删键；3 项既有 `/trigger` 测试按新的刷新序列更新）；`cargo fmt`/严格 Clippy 通过（无 Rust 改动）；`flutter analyze` 通过，新增 `test/tavern_bridge_barrier_test.dart` 覆盖四种桥状态；`:app:compileDebugKotlin` 与 `:app:testDebugUnitTest` 通过（新增 `TavernPromptDelegateTest` 固定请求码且不冒领其他通道的结果）；`npm run build --prefix tavern` 重建后的 `runtime.js` 与源码重新构建逐字节一致，`node --check` 对 `host.js`/`runtime.js` 均通过。

**用审计方自己的探针回验**. 审计目录的 `kevera_audit/probes.cjs` 支持 `KEVERA_REPO=<checkout>` 直接读取生产 TS。在本轮修复后的工作树上运行（Node 18 需 `--experimental-global-webcrypto`，审计当时用的是 Node 22）：三项全部 **FAIL**，即缺陷不再复现。逐项说明，避免把工具限制误读成结论：

- 第 2 项（设置嵌套引用）是**真正的反证**：断言 `saved.Mvu.enabled === false` 现在得到 `true`，即脚本对保留引用的修改已经可以持久化。
- 第 1、3 项失败在**探针自身的桩**上：探针的 `./host` 桩只提供 `eventSource`，而修复后的 `slash.ts`/`generation.ts` 还要从 `./host` 取历史就绪门，因此报 `openHistoryGate is not a function`（该桩写于修复前）。第 1 项的计数器与刷新短路条件本来就是审计方在探针里按 `host.js` **重建**的局部变量（不读取 `host.js`），所以它无法验证宿主侧的真实守卫。
- 因此另做了一次同源复验：把真实 `tavern/host.ts` 接入同一加载器、断言改为修复后的正确结果（即审计 README 所说「修复后应把测试的断言改为正确结果」），仍用探针原有的 mock、真实 `createHistoryPreparation`（从 `tavern/input.js` 抽取）与真实 `generation.ts` 驱动。结果：`{"phase":"gated","observed":["activation:start"],"submissions":[],"settled":false}` → `{"phase":"released","observed":["activation:start","activation:end","prompt:macro_hook"],"submissions":[{"beforeActivation":false,"content":"initialized"}]}`，即监听器未结束前不提交、释放后提交且读到初始化结果。第 1 项的同源版本即仓库内的 `a prompt callback cannot keep a trigger task registered or delay a refresh`（`activeTriggers()` 在提示词回调期间仍为 1、终态后归零，宿主守卫读的就是该值）。这份同源脚本是一次性验证，未纳入仓库（仓库回归用 `test/tavern_runtime_test.mjs` 的等价用例）。

**边界**. 本轮**没有** APK、模拟器或 HyperOS 真机证据：F01/F02 的自动化回归运行在 Node VM 的 runtime bundle 上，`host.js` 自身的两处修改（字段清单投影、世界书草稿）与 F07 的全部对话框行为都没有在真实 Gecko 中执行过。审计给出的最小联合验收清单（尤其是第 4 项改绑/解绑后的卡片宏、第 5 项未保存草稿、第 7 项 select/confirm/prompt/文件选择、第 9 项离开重进不重复挂载）仍需要在 `codex_tavern_api37` 上补齐。

### 2026-09-11（二次复核）：9333178 的 R1/R2/R3 边界与 PromptInstanceDelegate

针对 `9333178d62f38dfb083be6ce73be503a17ae617f` 的修复复核（随附隔离探针目录，`KEVERA_REPO=<checkout> node probes.cjs` 可复跑）确认上一轮方向正确，同时指出三个仍未关闭的边界。三项均已修复，并补上它指出的 prompt 实例生命周期缺口。

**已修复**.

- **激活监听器不返回时，取消/断连解不开触发任务的等待（R1，P1）**。终态回执与断连此前只置 `settled` 并 resolve 那份回执；`execute` 仍阻塞在 `prepareHistory`，于是只有监听器返回才会关上门、才轮到 `finally` 释放任务——`activeTriggers()` 可能永久为 1，宿主的普通刷新被永久短路；监听器事后返回时，已被取消的提示词回调还会继续跑 `generate_after_data` 监听器。现在门是**每个任务自己的 `HistoryGate` 句柄**（不再是 generation id 上的全局表：同名 id 被重用时，旧准备既不能继承、也不能释放新任务的门），终态与断连都调用 `endTask`/`end`，释放门与刷新守卫并使过期回执失效；`completePrompt` 在跑任何监听器**之前**先校验任务是否还活着，因此被唤醒的回调既不再产生副作用，也不会回答 Core。助手 `generate` 与 `/trigger` 两条路径、以及同名 id 复用，都有回归用例。
- **数组内元素引用仍被整体替换（R2，P2）**。`adopt` 的数组分支先 `target.length = 0` 再逐项克隆，旧元素因此成为孤儿：外部 revision 只改同一设置对象的其他字段时，脚本保存的 `config.rules[0]` 修改依然丢失。现在按下标原位采用（对象递归、数组递归、类型不符才克隆）。**语义声明**：身份跟随**位置**（与对象跟随键一致）；被重排、替换或删除的元素不再被承诺引用，脚本对它的写入会落在该位置现存的元素里，而不是落进不会被保存的孤儿。
- **零输入的世界书条目被当成草稿（R3，P2）**。面板渲染时无条件建立草稿，"显示过"就等于"编辑过"：外部更新被首个显示值遮蔽，保存按钮再把旧值写回。现在只有真正输入过的条目（`input` 事件）才持有草稿，未编辑条目跟随存储值；保存写入的是点击保存时捕获的那一版，保存进行期间产生的新编辑不会被这次保存清除。策略抽到 `worldbook_drafts.js`（与 `variables.js` 同为无 DOM 的宿主资产，由 `index.html` 先加载），使"零输入时外部更新立即可见"与"只保护实际编辑过的条目"两项能被真正断言，而不是只靠人工点。

**Gecko PromptInstanceDelegate（补齐上一轮 F07 列表的实例生命周期）**. 上一轮的覆盖清单里少了这一项：没有实例委托时，页面导航或消息 iframe 被普通刷新替换会让提示词失效，而我们的对话框既不关闭也不回话；`<select>` 在打开期间被更新时（GeckoView 只把更新交给原提示词携带的委托，并把提示词重新绑定到新实例）对话框会继续回答那个已被替换的实例。现在 `TavernPromptDelegate` 为每个已显示的提示词设置 `PromptInstanceDelegate`：`onPromptDismiss` 关掉对话框并以 dismiss 释放挂起的结果，`onPromptUpdate` 把待回答的提示词换成新实例并重建选择列表（AlertDialog 的条目不能在显示后替换，列表又很短，重建比跟踪更省）。选择列表为空与文件选择器的既有释放路径不变。

**验证**. Tavern Web 41 passed / 0 failed（新增 6 项：取消与断连各自释放守卫并丢弃挂起回调、同名 id 重用时旧准备不释放新门、助手 `generate` 终态丢弃挂起回调、外部设置更新保持数组元素身份、世界书草稿只保护实际编辑过的条目）；同一套用例在修复前的工作树上失败 6 项，即这 4 项 R1、1 项数组身份，以及第 6 项因 `worldbook_drafts.js` 当时尚不存在而无法加载。`tavern && npm run build` 重建的 `runtime.js` 与源码重新构建逐字节一致，`node --check` 对 `host.js`/`worldbook_drafts.js`/`runtime.js` 通过；`:app:compileDebugKotlin`、`:app:testDebugUnitTest` 与 `flutter test test/localization_contract_test.dart`（6 项）通过；本轮未改 Dart 与 Rust。

**用复核方的探针回验**. 该目录的 `probes.cjs` 支持 `KEVERA_REPO=<checkout>` 直接读取生产 TS，其断言写成"缺陷存在"。在修复后的工作树上运行：退出码 1，且是在**第一项断言**上失败（`activeTriggers` 期望 1、实得 0），即守卫泄漏不再复现。把它复制成临时副本、只把断言改成修复后的期望值后再跑（未改动复核目录的原件），三个用例全部通过：

- `cancel_during_activation`：`activeTriggers=0`、释放监听器后 `afterCancelPromptCallbacks=0`（修复前为 1，即取消后回调仍会跑 `generate_after_data`）、未发送 `completePrompt`、命令以 `generation_cancelled` 结束。
- `disconnect_during_activation`：同样 `activeTriggers=0`、`afterCancelPromptCallbacks=0`、未发送 `completePrompt`，以 `tavern_disconnected` 结束。
- `retained_array_item`：`itemPreserved=true`、`saved=true`（修复前为 false/false，即脚本对保留元素引用的修改无法持久化）。

一处必须说清楚，避免把工具限制当成结论：该副本里的 `gateReleased` 是按 `awaitHistoryGate(triggerId)` 观测的，而门现在以句柄传递，所以那一项（实得 true）**不是**有效观测；"被唤醒的回调不再启动提示词副作用"由仓库用例断言（`listeners === 0`）与上面的 `afterCancelPromptCallbacks=0` 共同给出。

**设备验收（`codex_tavern_api37`，x64 debug APK，本轮重建并安装）**. 首次在有设备的情况下复核 prompt 委托。证据为 `build/tavern_acceptance/` 下的 8 张截图（`build/` 属忽略目录，未纳入提交）。

- **已确认**：助手 host 正常挂载（`01_host_boot.png`）；真实的世界书 `<select>` 弹出可选列表对话框且预选项正确（`02_worldbook_select_prompt.png`）——即本轮加的 `prompt.setDelegate(Instance(...))` 没有破坏既有提示词路径。另外用一个只做「在 host 文档里造一个 `<select>`」的面板脚本验证：脚本执行后创建的选择框可点、对话框列出脚本给的两个选项（`03`），说明由页面创建的选择框同样拿到了实例委托。
- **未能确认（仍是开放验收项）**：`onPromptUpdate`。脚本在对话框打开期间把该 `<select>` 的 options 换成 `Option(9)`（事后读取该元素确认已变成 `9`，见 `06`→`07`），但对话框前后都停留在 `1`/`2`（`04`、`05`）。这一点**无法区分**是 GeckoView 根本没有为该次程序化改动发出 `Prompt:Update`（上游行为），还是发出了而我们的重建没有生效；因此不把它写成"修复有效"，也不写成"回调有 bug"。可确定的是 `show()`/`answer()` 这套对话框记账本身是好的：初次弹出与 Cancel 关闭都正常。
- **未执行**：`onPromptDismiss`（需要 iframe 被移除/重载，而非仅仅改元素；本轮没有构造出该场景）。
- 另有一条**未定性的观察**，记录以免丢失：在一个已经挂载并使用过的 host 页面上，通过面板启用脚本后脚本没有执行（`#status` 无报错、也没有任何 DOM 效果）；重启应用后的新页面上同一脚本正常执行。首猜与 `host.js` 里 `closing` 置位后 `renderScripts`/`refreshFromCore` 直接早退的路径有关，但本轮**没有**验证该因果，也未确认它是否只由「离开页面时的 flush 屏障」触发；作为线索记录，不当作结论，也不属于本次复核范围。
- 测试用的 5 个「New script」条目已从会话脚本树移除（面板没有删除入口，按上一轮的先例经公开数据恢复）：面板与数据库都已确认只剩原有的 `Script integration fixture`（`08_cleanup_scripts_removed.png`）。App 数据、会话、世界书均未改动。

**边界（其余部分同样没有设备证据）**. R1/R2/R3 的设备表现未验证（本轮只跑了 Node 回归与探针）；`onPromptDismiss`/`onPromptUpdate` 如上未确认。R1 也留有上文所述的残余等待；**该残余已在 2026-09-12 的第三次复核中消除，见下一节**。

### 2026-09-12（三次复核）：`/trigger` 的公开等待与提示词阶段边界

针对 `83bf157e9887c3fca5a6e9a7d8d99062eb7344cb` 的定向复核（随附隔离探针目录，`KEVERA_REPO=<checkout> node probes.cjs` 可复跑）确认守卫泄漏、数组元素身份与世界书草稿三项已关闭，同时指出两个取消边界仍未闭环：`/trigger await=true` 的公开 Promise 在监听器挂起时仍不结算（R1a，P2），`completePrompt` 在第一阶段监听器里被取消后仍启动第二阶段（R1b，P2）。两项均已修复。

**已修复**.

- **公开命令的等待不再挂在被挂起的准备上（R1a，P2）**. 终态回执与断连此前只置 `settled` 并 resolve 回执，`execute` 却仍阻塞在 `prepareHistory`：调用方把 busy 清理放在 `try/finally` 时会被一个可能永不返回的用户监听器一直吊住。上一节把它记成"JS 不能放弃已运行 promise"的必然残余，但**不能中止任意用户代码**与**不能停止等待它**是两回事。现在任务的终态 Promise 与准备的 Promise **一次性 race**：终态（取消回执或断连）先到即以该回执结算公开命令——`activeTriggers()`、历史门与刷新守卫都已由终态释放，任务清理（`endTask` 与命令 `finally`）幂等，因此终态、断连与命令自身三条路径重复清理是安全的。迟到的准备只剩"无事可做"的续体：它不再派发 `trigger`（任务身份检查；`() => false` 的既有语义保持不变——准备自己的事务仍提交已应用的变量写入），也不再让命令做普通快照读取。两处刻意的例外写在代码里：**回执点名的消息仍然渲染**（触发消息在 Web realm 的唯一副本），但不再被命令 await，因为宿主每次读取都从 `variables.flush()` 开始、而失效的准备可能仍持有那条队列；**断连的桥不再收到任何读取**（点名消息的渲染与 `finally` 的普通刷新都跳过）。
- **提示词阶段之间的终态检查（R1b，P2）**. `completePrompt` 此前只在入口与 `send('completePrompt')` 前检查 stopped，"第一阶段监听器 await 时被取消"因此仍会进入 `chat_completion_settings_ready`：过期任务的用户监听器被启动，它们做的变量写入再由随后的 flush 提交。现在每个异步阶段返回后、进入下一个有副作用的阶段前都检查同一任务句柄——`generate_after_data` 之后与 `chat_completion_settings_ready` 之后各一处，后者同时挡住那次 flush 与对 Core 的应答。

**验证**. Tavern Web 75 passed / 0 failed（`test/tavern_runtime_test.mjs` 43 项）。取消与断连两个既有用例改为**不释放挂起监听器**就断言公开 Promise 已拒绝、调用方 `finally` 已执行，并断言此后不再出现任何宿主阶段或 RPC；新增两项固定 R1b 的两个阶段边界（第一阶段内结束不再进入第二阶段；设置阶段内结束既不应答也不 flush）；`trigger keeps a terminal arriving before preparation acknowledgement ...` 按新契约更新——命令在回执到达时即结算，它点名的 partial 消息仍被渲染，但那次普通快照读取不再属于这个任务。`tavern && npm run build` 重建的 `runtime.js` 与源码重新构建逐字节一致，`node --check` 通过；本轮未改 Dart/Kotlin/Rust，未跑 APK。

**用复核方的探针回验**. 在 `/tmp` 的探针副本上（复核目录原件未改动，按它声明的 `npm install --ignore-scripts` 与 TypeScript 5.8.3）以 `KEVERA_REPO=<本工作树> node probes.cjs` 复跑：五个用例全部 **FIX_CONFIRMED**，`--regression` 退出码 0。R1a 两项此前为 `publicPromiseSettled:false`（手动释放监听器后才结算，`refreshCalls:2`），现在终态到达即为 `true`、`refreshCalls:0`；R1b 的 `order` 不再出现 `settings_listener:started_after_cancel`。

**边界**. 本轮仍**没有**设备/APK 证据：复现与回归都跑在 Node VM 的 runtime bundle 上，`host.js` 的刷新接线只做了源码级核对。上一轮未确认的 `onPromptUpdate`/`onPromptDismiss`（Gecko 是否发出回调、iframe 移除场景）与 F08 流式成本保持原状，本轮未测量、未修改。**前两项已于 2026-09-12 在真实 Gecko 上补验，见下一节**；F08 与设备证据的其余空白项仍保持原状。

### 2026-09-12：真实 Gecko / 模拟器联合验收

本轮把此前只有 Node VM 与源码级核对的改动放到真实 GeckoView 上执行，**只做验收，未改产品代码**（Rust/Dart/Kotlin/TS 均未修改，工作树只多出本文这一节）。

**环境与身份**. `codex_tavern_api37`（API 37 / x86_64 / 16 KB 页镜像），`emulator-5554`；安装的 x64 debug APK 为 813,610,359 bytes，SHA-256 `01d7a8f3a49d1f67889f3076c60b67f9cfd1003f0faabfc0ac78210f6ecb40d6`，与 `60fe813` 源码构建出的包逐字节相同（包内 `runtime.js` 与 `npm run build --prefix tavern` 重新构建的结果一致）。会话为专用验收入口 `5a78272f-ece1-4a20-8e29-98e4f44f0127`（绑定 `PresetDepthAudit` 的 4 条常驻条目，模型带 128000/4096 预算）。

**探针通道换了**：不再用「面板脚本 loader + `fetch().then(eval)`」，而是走 2026-09-11 更正的 DevTools RDP（`adb forward tcp:6000 localabstract:com.ss.kevera_next/firefox-debugger-socket` → `evaluateJSAsync`）。它对宿主页 realm 直接求值，因此**不需要在脚本树里留下任何探针脚本**，也不必靠按钮模拟点击；真实触摸仍用 `adb shell input`（AVD 的 CSS→屏幕映射实测为 `dpr 2.6087`、平台视图原点 `y=275`）。证据在 `/home/ss/.cache/kevera-tavern-validation/joint-acceptance/`（`evidence.json` 为汇总，另有 `rdp.py`、`tap_element.py`、`db-*` 与本轮截图）。所有测试 Provider 均未被使用（本轮改动不需要 Provider），应用里的 Provider 配置**未被修改**。

**R1a（取消时公开等待必须结算）**：注册一个 `world_info_activated` 监听器并让它停在探针持有的 Promise 上。RPC 轨迹为 `historyContext → trigger → prompt（宿主的提示词回调停在历史门上）`。此时用 Flutter 的 Stop 取消，Core 立即发出 `trigger_result / generation_cancelled`（142660 ms），公开的 `/trigger await=true` Promise 在 **16299 ms** 后以 `generation_cancelled` 拒绝——**监听器仍在挂起**，日志里没有 `activation:resumed`。随后释放监听器，迟到的准备只写出 `activation:resumed`，**零条新 RPC**（没有第二个 `trigger`、没有刷新、没有 `completePrompt`）。第二轮做了 A/B：任务存活期间合成的刷新请求（以及 126411 ms 那次**不是本次探测合成**的刷新请求，出现在 `prompt` 事件之后约 29 ms）都**没有**产生 `bootstrap`（守卫在起作用），终态之后同一请求立刻产生 `bootstrap`（守卫已释放，计数 3→4）。

**R1b（取消后不得进入第二阶段）**：`generate_after_data` 监听器停在探针的 Promise 上（`world_info_activated` 放行），取消时公开 Promise 以 `generation_cancelled` 在 8707 ms 结算；释放第一阶段后日志为 `phase1:resumed` 且**没有 `phase2:start`**，`newRpc` 为空——即没有 flush、也没有 `completePrompt` 到达 Core。

**Gecko 提示词委托（补齐 F07 与上一轮未确认的实例生命周期）**：`alert` 弹窗后 OK 让页面继续执行；`confirm` 的 OK/Cancel 分别返回 `true`/`false`；文本 `prompt` 的 OK 返回 **输入框里的文本**（`prompt=JOINT TEXT`），Cancel 返回 `null`；`<select>` 弹出 `alpha,beta` 并可选中。**`onPromptUpdate` 已确认真实有效**：在 picker 打开期间向同一个 `<select>` 追加一个 `<option>`，对话框重建为 `alpha,beta,gamma`，选中新项后页面收到 `select:changed=gamma`——即委托换成了新实例并用它作答。依据锁定 AAR 内的 `modules/GeckoViewPrompt.sys.mjs`：`_handleSelect` 对元素挂 `MutationObserver`（`childList/subtree/attributes`），任何变动都会 `prompt.update({type:'choice',...})`；上一轮「换了 options 但对话框不变」到底观察到了什么，本轮证据**不能判定**（他们那次是替换 option 元素、属于 childList，本应在覆盖范围内），因此不再给出推测原因，只记录本轮稳定复现的结果。**`onPromptDismiss` 也已确认**：在 picker 打开时由页面侧 `select.blur()` 触发收起（子进程 `dismissPrompt` → `GeckoView:Prompt:Dismiss`），对话框关闭且**宿主页仍然挂载**（`#joint-probe-box` 仍在、`TavernHelper` 可用），说明关闭来自委托的 `onPromptDismiss` 而不是视图拆卸。文件选择：`ACTION_OPEN_DOCUMENT` 正常打开、取消后 `filePending` 被清（下一次 Browse 仍能打开 picker）；从设备存储根选 `ui2.xml` 时文件真正送达（`files=['ui2.xml']`、`file:changed=ui2.xml`）。

**由此暴露的一处 GeckoView 自身限制（不是本仓库缺陷）**：从「下载」提供者（`com.android.providers.downloads.documents`，文档 id 形如 `msf:…`）选中的文件会让 Gecko 在**它自己的**文件解析阶段失败——`W GeckoViewFilePickerDelegate: Error resolving files … NS_ERROR_FILE_UNRECOGNIZED_PATH`。锁定 AAR 反编译确认原因：`FilePrompt.confirm(Context, Uri)` → `FilePrompt.getFile` → `IntentUtils.resolveDocumentUri` 只处理 `com.android.externalstorage.documents`（`primary:`/设备存储），其他 authority 直接返回 null，于是 JS 的 `File.createFromFileName(null)` 失败。我们调用的是官方 API（与 Mozilla 示例一致），因此这条对用户的实际含义是：**在 Files 里从「下载」根选文件会得到空 input**；要确认这条是否需要在宿主侧规避，需要真实设备上确认 HyperOS 的文件提供者行为。

**最小联合验收清单**（审计 AUDIT.md 第 339 行起，逐项与设备证据对应）：

| 项 | 结果 | 设备证据 |
| --- | --- | --- |
| 1 `/trigger` 失败/取消后活动记录归零、Web 刷新恢复 | 通过（成功路径未重跑） | R1a：守卫在任务存活时拦住刷新（含一次不是本次探针合成的请求），终态后同一请求立即产生 `bootstrap` |
| 2 激活监听器未完成时提示词绝不回传 | 通过 | R1a：挂起期间 `generate_after_data`/`chat_completion_settings_ready` 两个监听器都未被触发 |
| 3 设置子对象引用跨刷新后可持久化 | 通过 | 真实刷新（`bootstrap` 1→2）后 `nested`/数组元素引用仍 `===`，只经保留引用改成 `value=2`/`n=2`，强停后 SQLite 中为 `{"nested":{"value":2},"list":[{"n":2}]}` |
| 4 改绑 A→B / 解绑后卡片宏来自当前绑定 | **未覆盖** | 该会话没有绑定角色，本轮没有构造改绑；仍是自动化回归证据 |
| 5 世界书未保存草稿不被不相关刷新覆盖 | 通过 | 真实键入草稿 → 两次不相关刷新（`bootstrap` 4→5、5→6）后草稿都不变，其中第二次同时断言编辑器节点未被重建；再用真实书改动强制重建，旧节点被替换而草稿被还原；`getWorldbook` 始终是 `Depth one,Depth zero` |
| 6 失败不返回虚假成功、显式放弃路径可用 | 部分通过 | 见下「失败可见性」：checkpoint 报错并保留「放弃」入口，放弃后正常离开；**真实的桥断连场景未构造** |
| 7 select/confirm/prompt/文件选择确认与取消 | 通过 | 见上「提示词委托」，含 `onPromptUpdate`/`onPromptDismiss` |
| 8 流式 payload 与队列上限 | **未测** | 与 F08 相同，仍是有依据的未修项 |
| 9 离开/重进不重复、待确认写入有确定结果 | 通过 | 页面 A 里 3 次真实点击 `jointClicks` 1→2→3；离开后重进仍是 1 个脚本 frame/1 个按钮，`jointLoads=2`、`jointUnloaded=2`（pagehide 写入已落库），再点一次为 `7`（恰好 +1，无重复监听器） |
| 10 creator notes 副作用对照 | **未做** | 仍是 2026-09-11 记录的顺序偏差，未构造依赖型 fixture |

另外，上一轮「在已挂载页面上启用脚本没有执行」的未定性观察**本轮不可复现为缺陷**：在这张已经长时间挂载并使用过的页面上，通过面板勾选脚本会立即创建 frame 并执行（`#script-runtimes iframe` 0→1、chat `jointLoads` +1）。唯一「什么都没发生」的情形是同一面板里的**作用域开关**处于关闭状态（我当时误触了它）——那是有意的门控，不是缺陷。

**失败可见性与一处新观察**：

- 我的一次无效写入（在 host settings 根上写了 `mvu_settings` 之外的键）被 Core 以 `tavern_unsupported` 拒绝。可见后果与文档契约一致：`#status` 显示本地化文案；面板关闭时 checkpoint **不返回假成功**，而是显示「Script changes could not be saved. Keep this panel open and retry.」并给出「Close and discard unsaved assistant changes」，走该入口后正常离开聊天页。同一失败还会**静默停掉后续 `refreshFromCore`**（不再发 `bootstrap`）并让脚本树读写抛出同一个被闩住的错误——这条爆炸半径此前只以「失败阻止后续依赖操作」一句带过，本轮实测确认，值得在后续设计里重新权衡（用户只会看到 #status 一行字）。
- **新观察（未修，需要判断）**：在 **Core 仍停在提示词回调**（Provider 尚未被调用）时取消，持久化结果是 `failed` 而不是 `cancelled`——三条 `trigger/failed` generation 与三条 `failed` 的 assistant 消息（position 11-13），而 Web 侧收到的是 `trigger_result / generation_cancelled`、取消瞬间界面显示「Generation was cancelled.」。本轮之前的数据里，进入 Provider 阶段后的取消是 `trigger/cancelled`（3 条）与 `normal/cancelled`（2 条）。也就是说**取消与失败在「重启后」的呈现不一致**：取消瞬间是 cancelled，重启后变成 failed。这条属于 2026-09-10 已记录的「从不回答的宿主由原生取消释放等待 ⇒ 终结为 failed」，本轮只是第一次在设备上看到它对消息状态的影响；是否要把提示词阶段的取消归类为 cancelled，留给下一步决定。

**副作用与清理**（写入前已复制 `db-before`，清理后复制 `db-clean`，`quick_check` 均为 ok）：本轮探针在 `5a78272f` 追加了 3 条**空的** assistant 消息（position 11-13，即上面三次取消的真实结果），**未删除**；探针脚本 `Joint acceptance`、host settings 里的 `JointIdentity`、世界书里临时加的条目、`/sdcard/ui.xml`、`ui2.xml` 均已删除，脚本树与 `APK Worldbook` 条目恢复为原值。一处必须说明：我最初误用 `replaceVariables`（上游语义是**整表替换**，`upstream/variables.ts` 的 `chat` 分支就是 `_.set(chat_metadata,'variables',variables)`）写入了部分表，清空了该会话的 chat 变量；随后按 `db-before` 的 7 个键原值恢复并已在 SQLite 中确认。最终表计数差异只有 `messages 52→55`、`generations 57→60`（即上面三次取消），`tavern_variables/tavern_scripts/tavern_worldbooks/conversations/business_settings` 计数不变。

**仍未验收**：HyperOS 4 / Android 17 真机；真实模型服务（本轮未使用任何 Provider）；清单第 4 与第 10 项的设备证据；F08 流式成本；真实的桥断连（第 6 项只覆盖了写入失败路径）。专用模拟器本轮结束时保持运行，本地 fixture Provider 已停止。

### 2026-09-13：GEN-06 端口失效修复与后续验收

本节以较新的设备证据覆盖上一节中“真实桥断连未构造”和“F08 未测”的历史状态；旧记录仍保留，不能作为当前结论。

**候选身份**. 修复前为 `37afe558d08338aa9a4adea2ee4a3d5792615868`，修复后受测源码为 `6ed7a9602be00312363bb5332c3a21d7b87ce2ef`，x86_64 debug APK SHA-256 为 `9ff7c2b7af903e2e6c81491f06dc94dffd0e8d7bc8e3cfc02e8a2d7b09246548`。证据根目录是 `/home/ss/kevera-tavern-acceptance-evidence/20260912T092244Z-6ed7a96/`。本轮仍是 API 37 模拟器，不是 HyperOS 真机。

**GEN-06 重新定性与修复**. 页面向真实扩展端口发送畸形 envelope 后，端口确实断开、宿主页和应用进程仍存活，故这是有效故障注入，不要求由应用外部触发。`37afe55` 上，协议校验直接调用 `source.disconnect()`，却依赖同一端口随后回调本地 `PortDelegate.onDisconnect` 才清空端口、失败 flush 并通知 Flutter；实际 Core generation 仍为 `generating`，因此旧候选记 FAIL，而非 BLOCKED。锁定的 GeckoView `155.0.20260903215306` AAR 字节码确认：本地 `Port.disconnect()` 关闭内部 dispatcher，但不会调用应用的 PortDelegate。

`6ed7a96` 将本地主动关闭与远端断连统一到同一个幂等 `invalidatePort` 路径，同时保留 `port !== source` 身份校验和畸形协议拒绝。修复没有增加 debug 关闭入口，也没有引入自动重连。复用同一注入后，Web 公开调用以 `tavern_disconnected` 拒绝，Flutter 收到断连并取消，Core 在路由销毁前转为 `cancelled / generation_cancelled`，Provider 请求为 0；保存屏障给出显式放弃路径，同一 PID 重新进入后新端口与新生成成功。两次结果见 `cases/GEN-06g/attempt-1`、`attempt-2`。正常 Stop 取消的 `generate` 与 `/trigger await=true` 也保持 PASS。本轮没有重跑已闭环的 GEN-05、PRM-08。

**GEN-07 口径**. 阶段阻断、取消回执和取消后不再提交 `completePrompt` 的结果保留。裸 helper 场景没有脏变量，当前 trace 不能证明本地 `flush()` 是否被调用；该点单列未取证，不能把“跨桥 flush 请求为 0”写成本地调用为 0，也不再保留重复的 trace 待办。

**后续设备结果**. NAT-08 的应用内返回、通知返回和通知取消均通过；GEO-02 与 GEO-04 通过。GEO-05 为 FAIL：iframe 销毁后旧原生 prompt 对话框残留。GEO-06 为 FAIL：锁定 Gecko 把 document URI 解析成应用 UID 无权读取的外部存储路径，真实文件没有交付给 Web input；取消、旧结果隔离和 Flutter picker 子项通过。LIF-08/09/10 分别覆盖持久化、覆盖升级、有效/损坏备份、生成中恢复屏障和迟到流隔离，均通过。NAT-02 的 Chat Completions、Responses 与 Gemini 本地协议路径通过。APP-01 与 APP-08 通过；APP-02/03/04/05/07 只通过已取证子项，APP-06 未执行。具体证据边界以 `docs/tavern_emulator_test_report.md` 第 5 轮为准。

**F08 测量**. 公开 `generate()` 的 8 分片和 256 分片最终都得到同一份 32768 字节输出，SHA-256 均为 `a5cd59b9d4804318c3dd856e8f35ebea3552e738b09b4e82e4187cee3c4b9c9a`。真实 Web→native trace 的 prepare 次数为 9/257，累计 `text` 字符为 180224/4243456，增量 `delta` 总量都为 32768；256 分片累计文本搬运约为 8 分片的 23.5 倍，确认当前累计 payload 的 O(N²) 风险。这里没有测到 Rust→Flutter 队列峰值、跨桥队列长度或积压时取消延迟，Provider 的 10/258 次线级写入也不能替代这些指标。F08 测量用例通过，但更大的性能验收仍为 PARTIAL / NOT_EVIDENCED。

**统计纠正**. 旧报告写“已执行 17 / 90”时，剩余应为 73，不是 72。本轮新增结果尚未重新映射到原 286 子断言账本，因此没有编造新的全局总数。

### 2026-09-13：交付收敛（取消终态、文件选择与流式搬运）

`604aaad` 关闭了上一轮留下的三个已证实问题，且没有改变 Flutter/Rust/Kotlin 的职责边界。

- Core 将提示词回调返回的结构化 `Cancelled` 送入既有 `finish_cancelled` 事务，不再走失败终态。API 37 上分别停在 `generate_after_data` 与 `chat_completion_settings_ready` 时点击真实 Stop，两次公开调用均为 `generation_cancelled`、Provider 请求为 0；SQLite 最新两条 `tavern` generation 均为 `cancelled`。对应 Rust 回归固定 event、消息状态与 generation 行三层结果。
- Android 文件提示把用户通过 DocumentsUI 选择的 content URI 流式复制到当前 `TavernPromptDelegate` 独占的私有缓存目录，再把 Gecko 可读的 file URI 交给锁定的 GeckoView 155；释放视图时删除该目录。真实 `GEO06.txt` 在应用 UID 直接访问下载路径仍被拒绝时，页面 `File` 仍得到正确的 17 字节内容和 `c21dd92b` 哈希；取消、旧 frame 结果隔离、Flutter picker 独立性和缓存清理也通过。
- Web 输出 prepare 在增量阶段只携带 `delta`，只在 final 阶段携带累计全文。8/256 分片的真实 32 KiB 输出与 SHA 保持一致，prepare 次数仍为 9/257，跨桥累计 `text` 从 180224/4243456 降为两组各 32768；公开 full/incremental/end 事件和最终返回文本不变。

GEO-05 没有伪造关闭：DevTools 在嵌套 iframe 的同步 `confirm()` 未返回时从页面外部销毁该 frame，Gecko actor 会 abort，却不发送 `Prompt:Dismiss`；同步模态框又阻塞页面事件循环，所以 Web 观察器和 bridge 请求都来不及执行。无效的尝试已从产品差异中移除。正常整页退出仍由现有 `release()` 关闭提示；不为外部调试销毁引入固定超时、轮询或 Gecko 私有 API。详细设备结果与完整门禁见 `docs/tavern_emulator_test_report.md` 第六轮。

最终 debug APK SHA-256 为 `ef3dc6b4ca798c080bddaf1afb35f7100f47d91fa9a6d9f36db31ceb8489adb7`。单 arm64 release 分包为 243741265 bytes，SHA-256 `e4e696ae174bdd201c521c61c460c05b185345faa3dea8de8621999171a95640`；17 个原生库全部满足 16 KB ELF LOAD 与 ZIP 对齐，许可证仍随包携带。Rust 583 passed / 8 ignored、Tavern Web 75 passed、Flutter 284 passed 且 analyze 无问题、Android Kotlin 编译与单测通过。release 仍沿用项目 debug 签名，未把 API 37 模拟器证据当成 HyperOS 真机验收。

### 2026-09-17：酒馆显示的渲染热点（容器扫描、消息窗口化、隐藏时间线）

启用显示正则后聊天页的卡顿来自三处可测量的重复工作，本轮逐一处理，没有禁用正则/HTML/JS，也没有降低刷新率。

**1. 容器扫描的平方级开销**。`_HtmlContainerSyntax` 原先每读一行就把已累积的全部行 `join` 后从头正则重扫，容器覆盖整条消息时是 O(行数²)。现改为增量扫描：只保留仍可能续接成 token 的尾部文本，未闭合注释只留可组成 `-->` 的尾部 `--`，未闭合 `script`/`style` 用同一终止符正则继续搜索，深度判定仍是整段总和（不是首个归零，即原语义）。与旧实现做 32 个形状的差分（嵌套、跨行/未闭合注释、注释内 `</div>`、script 内伪标签、跨行属性、大小写、缩进、code fence、表格、同层容器等）结果一致。

`benchmark/tavern_message_parse.dart` 记录同一组 fixture（Linux x64 `dart run`，warm-up 后取三次平均），`before` 用 `HEAD` 的旧实现同 fixture 对照：

| fixture | 字符/行 | 旧实现 | 本轮 |
| --- | ---: | ---: | ---: |
| preset draft | 1219 / 28 | 0.48 ms | 0.15 ms |
| 单容器包裹（300 行） | 15818 / 302 | 55.99 ms | 0.76 ms |
| 单容器包裹（1500 行） | 79918 / 1502 | 1264.40 ms | 3.06 ms |
| 单容器包裹（4000 行） | 214918 / 4002 | 8634.41 ms | 6.54 ms |
| 纯散文（无容器） | 21089 / 400 | 0.25 ms | 0.25 ms |
| 未闭合注释 | 31726 / 603 | 111.47 ms | 0.44 ms |

行数 302 → 1502 → 4002 对应 0.76 → 3.06 → 6.54 ms，即线性；旧实现在同一组上是平方级（4000 行需要数秒）。

这是宿主 Dart VM 的解析耗时，不是设备帧时间，也不是 HyperOS 证据。

**2. 解析移出 UI isolate**。显示转换原先在 MethodChannel 回调（UI isolate）里同步执行整段 Markdown/HTML 解析。现在由 `MessageHtmlWorker` 承担：首次使用创建一个 worker isolate 并复用整个页面生命周期，请求按到达顺序处理，`dispose` 时销毁；worker 异常退出会让挂起请求立即失败并可重新创建，不会悬挂。

**3. 消息 iframe 窗口化**。原先启动即给全部历史消息创建真实 iframe（每个 iframe 是完整 Gecko realm）。现在只给可视区 ± 半屏缓冲内的消息挂 iframe，窗口外的消息面板保留高度占位：先用消息文本估算，进入窗口渲染后写回实测高度。滚动位置、消息索引、`formatAsTavernRegexedString` 的 depth、`TavernHelper` 全量 API 与聊天数据都不截断；扩展脚本 iframe（`#script-runtimes`）常驻，不参与窗口化。回收 iframe 前先测量高度并 `unloadFrames`（等待真实 `pagehide` 与写入队列），再恢复占位高度。窗口几何由 `window_planner.js` 的纯函数计算（按帧合并、可单测），宿主只负责 DOM。

**4. 合并的测量与跟随滚动调度**。每个 iframe 原先各自 `requestAnimationFrame`、各自 `followLatest()`、各自注册 `resize` 监听并各自写 `--TH-viewport-height`。现在一个宿主级帧回调统一 flush 全部待测帧、一次跟随滚动/位置恢复、一次窗口更新；`resize` 只有一个宿主监听。

**5. 隐藏的原生时间线**。酒馆接管聊天显示时，ChatPage 原先只把时间线放进 `Offstage`，它仍然每次 setState 重建消息体、仍然跑完整布局，`_scrollAfterLayout` 也仍会安排跟随滚动。现在该分支直接不构建时间线、不安排跟随滚动；会话状态、生成监听与后台生成生命周期不变，返回原生时间线时按进入前的偏移恢复（贴底时仍跟随最新）。

**宿主浏览器实跑（非设备）**。`benchmark/tavern_window/` 的诊断页把真实 `host.js` 接入伪造的 native bridge，在 Chromium DOM 里跑同一份 60 条消息的 fixture，两个变体（`before` = `ee592dd`，`after` = 本轮）用相同 viewport（1280×720）：

| | before | after |
| --- | ---: | ---: |
| 滚动过程中的消息 iframe | 60（每条消息） | 6–8 |
| 底部活跃消息 | 0..59 | 54..59 |
| 聊天中部活跃消息 | 0..59 | 32..39 |
| 面板高度 最小/中位/最大 | 82 / 198 / 354 px | 82 / 198 / 396 px |
| 文档总高（测量收敛后） | 12912 px | 13032 px（+0.9%） |
| 最后一条消息下方空隙 | 0 px | 0 px |
| 高度细化时可见消息的位移 | 0 px | 0 px |
| 宿主错误 / status | 无 | 无 |
| 首个 iframe 出现 | 100 ms | 439 ms |

窗口化后总高先按文本估算（18242 px），消息首次渲染后收敛到 13032 px；遍历过的消息保留实测高度。after 的首个 iframe 更晚，是因为它先为全部消息建占位面板再渲染窗口——60 个轻量 section 换 60 个 Gecko realm，而且该数字包含伪造 `renderMarkdown` 的一次消息往返，不能当作设备启动耗时。这是宿主浏览器 DOM 的机制证据，**不是** Gecko/HyperOS 帧时间，也不是真机验收。

**未做：正则渲染结果缓存**。`render()` 依赖宏变量与规则作用域，而变量投影只有写入序号（`sequence` 仅 `enqueue` 递增，`replaceSnapshots` 不递增），没有可判定的失效 stamp；缓存会把 `{{getvar}}` 一类的旧值显示出来。窗口化已经把每条消息的重渲染收敛到“进入窗口时一次”，收益不足，故不引入。

**验证**：Node 28 项通过（含新增 `window_planner` 5 项）；`flutter analyze` 无问题；受影响 Flutter 测试通过（tavern 8 项、聊天页 71 项）；宿主浏览器实跑见上表（含两个由该实跑发现的缺陷：窗口化后 `planner` 从未被填充、以及渲染中被回收的面板高度被清零）。**未验证**：本轮没有重跑 APK、没有真机或模拟器采样，因此 Gecko 侧活跃 iframe 的实际创建/销毁耗时、滚动与缩放的真实帧时间、Gecko 高度估算的收敛速度、以及 HyperOS 上的表现都未取证。已知残留风险：(a) 未测量消息的高度是估算值，首次进入窗口时高度会修正（依赖 Gecko 滚动锚定稳定画面）；(b) `{{random}}`/`{{roll}}` 等非确定性宏会在消息重新进入窗口时再次求值，与旧实现“每次刷新渲染”不同；(c) 脚本若在 `*_message_rendered` 之外访问窗口外消息的 DOM，只会看到占位面板，该事件现在在消息真正物化时触发（同一事件在消息重新进入窗口时会再次触发）；(d) 消息 iframe 的 DOM 状态（展开的 `details` 等）随回收丢失，变量写入已在 `pagehide` 前提交。

### 2026-09-17（后续）：窗口化回收与重挂载的正确性

上一轮的窗口化把 iframe 数量降下来了，但回收/重挂载路径带来了四类正确性与退化问题，本轮逐一修复，保留上一轮的收益，未扩展无关范围。

**1. 回收顺序**。上一轮 `deactivate()` 先 `content.replaceChildren()` 移除 iframe，之后才 `unloadFrames()`；而 `unloadFrames` 是在移除**之后**才注册 `pagehide` 监听。Gecko 的 `pagehide` 只在拆卸时投递一次，移除后注册永远收不到，唯一兜底是 3 s 超时；同时 `unloadFrames` 在滚动路径上被 `void` 掉，`refreshFromCore` 的写入校验和 `checkpoint`/`flush` 屏障都不观察它，页面卸载（`pagehide`）期间入队的最后一批变量写入可能落在屏障之后。现在：注册与拆卸分离（`beginUnload` 在仍连接时注册，`detachFrames` 负责移除），回收本身 `trackReclaim` 到集合，`checkpoint`/`flush`/`refreshFromCore` 都 `awaitReclaims()`；重挂载前 `awaitReclaim(index)`，避免新实例读到旧实例还在写的变量。滚动路径仍然只注册、不等待，不阻塞帧循环。

**2. Worker 启动与销毁**。`MessageHtmlWorker` 之前有三处漏洞：`Isolate.spawn` 抛错时 `_startup` 已缓存失败 future，pending 请求悬挂且后续无法重试；`_spawn` 在 `await Isolate.spawn` 之后才发现 `_disposed`，此时局部 `ReceivePort` 未关闭、已 spawn 的 isolate 泄漏；握手等待期间 dispose 也只关掉 `_events`/`_control`，未保证启动协程自身清理。现在每个 worker 是一个带 `dead` 标记的实例，端口注册在实例上；spawn 失败即 `_abandon` 关闭端口、失败挂起请求并允许下次重试；dispose 会等待仍在飞行中的 spawn 完成（或失败）后才返回，因此 dispose 返回即端口已关闭；旧实例的回调因 `worker.dead` 不会影响新实例。

**3. 容器扫描的尾部保留**。上一轮的增量扫描修好了“普通长容器”，但未闭合 token 的尾部（`_tail` / `_fromLastTag`）仍会在以下形状下无限增长并反复扫描：`<script>` / `<style>` 中出现一次 `a < b` 后跟大量普通行、跨多行的未闭合属性引号、未闭合标签。实测 2000 行时旧实现 227 / 1505 / 2325 / 2886 ms，且随行数平方增长。现在改为逐字符状态机：只保留能续接 `-->` 的有限 `-` 串（且换行即失效，因为正则的注释/终止符不允许跨行）、能续接 `</script`/`</style` 的有限名字前缀、以及未闭合起始标签的「引号 + 待补 `>`」状态（用栈容纳嵌套候选），不再保留任意长度文本。同一批量 2000 行 0.5–4.5 ms，且随行数线性。

**4. 逻辑更新 vs 窗口重挂载**。上一轮把 `activate()` 直接接到 `*_message_rendered` 事件，于是滚出再滚入会无条件重新求值显示正则与宏（`{{random}}`/`{{roll}}` 等每次不同），并重复触发带副作用的渲染事件。现在 display 结果按 message id 缓存，失效条件为：文本、状态、role、depth、变量 `sequence` 变化，或显示投影（正则、`macro_environment`、greeting/creator notes 等）变化；纯窗口重挂载走 `remountMessage`，只重建 iframe，不重新求值、不重新触发事件；显式逻辑更新（`updateMessage`、脚本 emit `*_message_rendered`、`refreshRegexes`）才重新求值。

**兼容策略（不是“保存 HTML 就能恢复”）**：保存 HTML 无法恢复 JavaScript 运行时状态，因此不假装可以，也不粗暴禁用脚本或事件。需要跨回收保留 JS 状态的前端可调用新的 `keepMessageAlive()`（消息 iframe 内，设置该消息面板的 `data-ke-keep-alive`），该消息即不参与窗口化回收。真实前端卡尚未使用该接口，属于明确的兼容入口而非已验证的卡行为。

**实测（Chromium，ZCode 内嵌浏览器，1280×720，30 条消息；`before` = `3199f7c`）**：

| 检查 | before | after |
| --- | --- | --- |
| 拆卸前已注册 teardown 监听 | 2 个监听（未注册 teardown） | 3 个监听（已注册） |
| 回收后重挂载导致的显示重求值 | +6 | 0 |
| 4 轮来回滚动导致的显示重求值 | 0 | 0 |
| 在 `pagehide` 中写入变量的回收帧 | 21 | 21 |
| 屏障返回时仍有回收在拆卸 | 无 | 无 |
| 宿主错误 | 无 | 无 |

`keepAlive=3` 变体 15/15 通过：被固定的消息离开窗口后仍物化。Chromium 对已拆卸 iframe 静默处理且仍向已拆卸 window 投递事件，与 Gecko 不同，因此 harness 主动合成 `pagehide`（并**异步**投递，模拟真实拆卸时序），并且不靠事件投递判断顺序，而是在拆卸瞬间统计该 window 上已注册的 `pagehide` 监听数（基线 2 个：fixture 自身的写入监听 + 宿主的 observer 清理）。

**验证**：`dart format --output=none --set-exit-if-changed lib/ test/` 通过；`flutter analyze lib test` 无问题；`flutter test` 355 项全部通过（含新增 worker 4 项、容器退化形状 5 项与线性度 1 项）；Node 84 项通过；宿主浏览器 lifecycle harness 见上表。**未验证**：未重跑 APK，未在模拟器或真机采样；Gecko 的 `pagehide` 实际时序、回收/重建 iframe 的真实耗时、滚动与缩放的帧时间、HyperOS 表现均未取证，`keepMessageAlive()` 也未被任何真实前端卡调用过。已知残留风险：(a) 窗口外消息的高度仍是估算值，首次进入窗口时修正（依赖 Gecko 滚动锚定）；(b) 消息 iframe 的 DOM 状态（展开的 `details` 等）随回收丢失，除非该消息调用 `keepMessageAlive()`；脚本若在 `*_message_rendered` 之外访问窗口外消息的 DOM，只会看到占位面板，该事件在消息真正物化时触发，但纯滚动重挂载不再重复触发。

### 2026-09-24：正则跨范围移动保留原始字段

无指定类型的 `replaceTavernRegexes` 可以把规则从全局范围移到角色范围，或反向移动。旧转换只在目标范围按 ID 查原规则，导致移动后未暴露在公共 API 中的 `substituteRegex`、未知 placement 和导入扩展字段被默认值覆盖。现在目标范围无同 ID 规则时，从另一范围按 ID 继承这些原始字段；目标已有同 ID 规则时仍以目标记录为准。指定 `type` 的范围内替换不跨范围继承。
