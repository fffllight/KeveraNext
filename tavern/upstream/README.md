# Selected Tavern Helper sources

Source: https://github.com/N0VI028/JS-Slash-Runner
Revision: 8e0f4324e7d051025a333831411f03bd3145fac8 (4.9.5)
License: the exact upstream LICENSE is included here and in the APK assets.

- `event.ts`: copied from `src/function/event.ts`; modified 2026-09-08 for KeveraNext
  to replace host imports with `../host` and fix stop handles to use the original
  listener identity. Once listeners are removable through the host boundary.
- `script.ts`: `src/function/script.ts` with host imports replaced by `../script_host`.
- `scripts.ts`: `src/type/scripts.ts`, retaining the upstream Zod schema with explicit
  Zod imports and platform UUID/theme defaults.
- `script_iframe.ts`: `src/panel/script/iframe.ts`, retaining the module wrapper and
  fenced-source handling; ST predefine/remote diagnostic scripts replaced by fixed
  local bootstrap and browser libraries. These three files were adapted 2026-09-08.
- `global.ts`: `src/function/global.ts` with host imports replaced and MVU message
  variables read from the canonical Web projection. The bounded initialization wait
  uses the upstream pinned async-wait-until 2.0.31 (MIT), with its license bundled.
- General extension installation/update/management sources are deliberately excluded.
- `lorebook_entry.ts`: selected `toLorebookEntry` converter from
  `src/function/lorebook_entry.ts`, exported separately on 2026-09-08 for the
  legacy read API. Bindings and settings remain in the existing Core stores.
- `iframe.ts`: the unchanged `replaceVhInContent` function from
  `src/panel/render/iframe.ts`, exported separately on 2026-09-08. The host supplies
  `--TH-viewport-height` before card execution and on native viewport resize,
  matching `src/iframe/adjust_viewport.js`; sizing uses ResizeObserver and the
  next animation frame with teardown, following `adjust_iframe_height.js`.

`st/macros.js` adapts the classic variable-macro pass order and coercions from
SillyTavern `public/scripts/macros.js` and `public/scripts/variables.js`, revision
`8172dcd0ee672d3cd9a5e5f7af134f91a45cd2b8`, modified 2026-09-08. It accepts an
explicit environment and variable snapshot, with no ST UI or persistence imports.
The included ST `LICENSE` is AGPL-3.0. Known unsupported/nested macro syntax and
non-finite numeric writes fail explicitly; they are not swallowed or serialized
as null. Standalone macro substitution applies only a successful result to the
Kevera write queue; generation preparation also preserves effects from earlier
completed phases when a later phase fails.
Unregistered expressions remain literal, matching ST and preserving frontend
templates such as Vue interpolations.

`st/regex.js` adapts ST's regex execution and legacy slash/flag parser at the same
revision. Invalid compiled expressions report an error instead of being ignored.
`tavern_regex.ts` retains the helper's public/raw rule conversions;
`macro_like.ts` retains its variable JSON/YAML formatting and registration cleanup,
with host reads replaced by `regex_host.ts`. Its `demacroOnPrompt` listener is
adapted from `src/panel/render/macro_like.ts` (2026-09-08), preserving role context,
text-array handling, regex reset and awaited event order. The latter uses upstream versions
yaml 2.9.0 (ISC), lodash-omitdeep 1.10.1 (MIT) and Lodash 4.18.1 (MIT), with licenses
bundled in the APK. YAML is also provided as the actual iframe browser global.

Build from the repository's `tavern` directory with `npm ci` then `npm run build`.
The generated `runtime.js` and `helper.LICENSE` ship as fixed APK assets.
Current limitations and engine configuration are in `docs/tavern_helper.md`.

Other bundled libraries: jQuery 4.0.0 (`jquery.min.js`, `jquery.LICENSE`) and
Lodash 4.18.1 (`lodash.min.js`, `lodash.LICENSE`), obtained from their respective
npm packages. These are actual libraries, not API placeholders. The upstream
frontend template currently loads unpinned jQuery from jsDelivr; Kevera pins it
inside the APK for offline initialization.

Zod 4.4.3 is bundled from the same exact version pinned by upstream, with its MIT
license. Vue 3.5.42 and Vue Router 5.3.1 are vendored from their official npm package
browser distributions, with their licenses. Only their global browser artifacts
are shipped; the router's Vite/Node build dependencies are not needed by this build.
SHA-256: `vue.runtime.global.prod.js`
`6ebafd50404dd9072085d908647c7cd6559718a2b641ec692806185456c0f35b`,
`vue-router.global.prod.js`
`7e8fe59f3bae259c46017c7798f4c8b75fa87cbbe9120fc16243d9b447ca68de`.
Button IDs use bryc's public-domain cyrb53 algorithm, matching the ST helper.

The same ST macro/regex sources are loaded as fixed ES modules by the Rust raw
input preparation path through pinned rquickjs 0.12.2 (QuickJS-NG). No user script
code or host IO is exposed there. rquickjs.LICENSE and quickjs.LICENSE are retained
in the Android tavern-host assets. Browser scripts continue to run in Gecko.

`tavern/input.js` also adapts the raw history text phases from helper
`src/function/generate/{dataProcessor,generateRaw}.ts` and ST `setOpenAIMessages`
(same pinned revisions, modified 2026-09-08). Core supplies the canonical active
history and a pure token-estimator function. Raw collection admits messages from
newest to oldest against the remaining budget after Core reserves the current
input. If a depth injection prevents an in-history current input from fitting,
preparation reports a budget error instead of sending a request without it.
Stateful history macros use the existing synchronous projection and ordered
queue; Core re-evaluates the text and checks
source/version identity before committing effects. Web token counts are a preview
of Core's estimator, checked against Core at Unicode/token-budget boundaries.
Character depth notes follow `handleCharDepthPrompt`, `baseChatReplace` and
`filteredGetExtensionPrompt`: delayed card-field expansion, role conversion and
insertion relative to the reverse history (including implicit temporary input).
No ST extension prompt registry is created. Preset generation's depth-note path
remains explicitly unsupported.
The base-data phase evaluates the depth note twice and the creator notes once,
then applies history regexes even when raw order omits history, as upstream does.
Collection macro effects occur only for messages actually visited by its budget
loop. Already-computed effects are committed before a later budget error.

`worldbook.ts` selects the helper's `toWorldbookEntry`, `fromWorldbookEntry` and
UID collision handling from `src/function/worldbook.ts`. Host imports are central;
collision inputs/probes are bounded. `st/worldbook.js` adapts the pinned ST
`world-info.js` keyword, recursive scan, budget and before/after/depth prompt rules.
Global settings feed the same scanner in Gecko and Core. Explicit errors replace
unimplemented activation dependencies, including timed rules. WORLDINFO_UPDATED
is emitted with the saved raw book after the Core receipt, outside the write queue
so awaited listeners may read it. The native CC import/export field mapping also
follows this source. All these changes were made 2026-09-08.

The depth grouping in `st/worldbook.js` and raw insertion in `input.js` follow
ST's final WIDepthEntries and helper `populationInjectionPrompts`: substitute
whole groups before depth/role traversal, combine character notes, splice into
reverse history, then reverse. These use the existing Core macro transaction.

`st/output.js` adapts ST cleanUpMessage, fixMarkdown's non-display branch and
countOccurrences, together with helper StreamingProcessor's incremental balancing.
It uses the pinned Chat Completion host defaults (trim spaces and markdown fixing
on; name display off; no custom stops/bias/group/instruct state). Cleanup runs the
actual AI_OUTPUT source regex path in the shared bounded Core text runtime; Web
previews enqueue the same variable effects. These defaults are explicit Kevera
host behavior; imported ST global power-user settings are not implemented.

`st/character_fields.js` adapts ST's eager getCharacterCardFields/Lazy evaluation
order, single-character example parsing, and the helper's post-evaluation
field overrides (2026-09-08, revisions above). It uses explicit snapshot fields;
no DOM or host singleton is fabricated. All base field effects, including unused
system/jailbreak and greeting fields, run before the raw prompt is assembled.
Selected named examples retain example_user/example_assistant metadata through
the canonical request and generation hook. OpenAI Chat Completions serializes
name; other adapters currently reject named messages explicitly. Named examples
and the new-chat separator are excluded from system-message squashing.


The host also ships unmodified Toastr 2.1.3 JS/CSS from the pinned SillyTavern revision's `public/lib/toastr.min.js` and `public/css/toastr.min.css`. They are needed by actual MVU startup/error notifications, using the existing shared parent jQuery realm. SHA-256: JS `ddb96c25de07962ffbc0243e6e68177ce74aee9fd950cb4f5d8d3c8e6c524a09`, CSS `10d159adb573ca535b8275f1d27dc8d60fffd9678ee3b5f1a0f7b4be4a77342f`. MIT license is bundled as `toastr.LICENSE`, taken from CodeSeven/toastr revision `50092cc604850a16c985520b63df184d3e0b4086`. The host copies ST's notification defaults; ST's dialog-container hooks are not ported because no ST dialog host is present.
