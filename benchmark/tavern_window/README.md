# Tavern windowing harness

Standalone diagnostic entrypoint; the shipping app never loads it. It runs the
real `android/app/src/main/assets/tavern-host/host.js` against a fabricated
native bridge in a browser DOM, then reports how many message frontends stay
alive, how the placeholder geometry behaves, and whether the scroll position
survives reclaiming an iframe. It exists because the windowing decision
(which messages hold a real Gecko realm) cannot be observed from the host-side
unit tests: the planner has no DOM, and `host.js` needs layout.

It is a browser DOM harness, not a device measurement. It says nothing about
HyperOS frame times, Gecko iframe creation cost, or real chat content. Treat
it as mechanism evidence for the windowing and placeholder math only.

## Prepare

```sh
cd benchmark/tavern_window
for f in ../../android/app/src/main/assets/tavern-host/*; do ln -sf "$(realpath "$f")" "$(basename "$f")"; done
# The baseline host, from before windowing existed, for the before/after run.
git show ee592dd:android/app/src/main/assets/tavern-host/host.js > host-before.js
# The baseline host for the lifecycle run: the windowing commit before the
# reclaim-order and remount fixes.
git show 3199f7c:android/app/src/main/assets/tavern-host/host.js > host-before-lifecycle.js
python3 -m http.server 8731 &
```

`harness.js` answers the host's `bootstrap`, `renderMarkdown`, `displayEnabled`
and `reportError` requests, so the host runs its real startup path: 60 synthetic
messages, one render block each, deterministic per-message heights. Both
variants receive the identical transcript and viewport.

## Run

Open `http://127.0.0.1:8731/harness.html?host=after&messages=60` and read
`window.__harnessResult` (or the `#harness-result` block) once the run stops.
Use `host=before` for the baseline. The harness follows the chat to the latest
message, announces a `wheel` gesture so the host stops following (a real reader
scroll does the same), then walks 12 scroll positions and records the live
message indices, the iframe count and the document height at each one.

## Lifecycle harness

`lifecycle.html` + `lifecycle.js` answer the same bridge methods with a counting
fixture: every message body carries a macro, and the bridge counts how many
bodies were converted, so a message re-derived twice is a message whose macros
ran twice. Both frontends write from their own `pagehide` handler, the way a
card flushes variables on unload.

Open `http://127.0.0.1:8731/lifecycle.html?messages=30` and read
`window.__lifecycleResult`. `host=before` runs `host-before-lifecycle.js`, and
`keepAlive=<index>` makes that message call `keepMessageAlive()`.

The checks cover reclaim-then-reactivate, the teardown ordering, a write barrier
racing an in-flight reclaim, a logical update, repeated scrolling, and the
keep-alive escape hatch.

Two things this harness has to fake deliberately:

* Chromium detaches an iframe silently, while Gecko fires `pagehide`. The harness
  synthesizes that callback, and **asynchronously**, because a real teardown
  callback arrives after the element is gone -- which is exactly why registering
  the listener before detaching matters.
* Chromium keeps delivering events to a detached window, unlike Gecko. So the
  ordering is not observable from event delivery alone. Instead each frontend
  counts the `pagehide` listeners on its own window at the moment of detach: two
  are baseline (the fixture's write listener and the host's observer cleanup),
  and a reclaim that registers its teardown listener before detaching brings it
  to three.

### Measured on 2026-09-17 (reclaim order, remount reuse)

Chromium (ZCode in-app browser), viewport 1280 × 720, 30 messages. `before` is
`3199f7c`, `after` is this change.

| check | before | after |
| --- | --- | --- |
| teardown listener registered before detach | 2 listeners: no | 3 listeners: yes |
| display re-derivations on reclaim + remount | +6 | 0 |
| display re-derivations over 4 scroll cycles | 0 | 0 |
| reclaims whose `pagehide` wrote a variable | 21 | 21 |
| barrier reply with a reclaim still unloading | none | none |
| host errors | none | none |

The `before` run re-derived six messages just for scrolling a band out and back,
because the windowed path treated every re-entry as a new message; the `after`
run reuses the cached markup and re-derives only on a logical change (one
conversion for a rewritten body, unchanged for a pure scroll). With
`keepAlive=3`, the pinned message survives leaving the window (15/15 checks).

Both runs are browser DOM mechanism evidence for the reclaim/remount logic. They
are **not** Gecko or HyperOS evidence: real `pagehide` delivery, iframe
creation/destruction cost and frame timing on the target device are unmeasured.

## Measured on 2026-09-17

Chromium (ZCode in-app browser), viewport 1280 × 720, 60 messages, same fixture
for both variants. `before` is `ee592dd`, `after` is this change.

| | before | after |
| --- | ---: | ---: |
| message iframes while scrolling | 60 (every message) | 6–8 |
| live messages at the bottom | 0..59 | 54..59 |
| live messages mid-chat | 0..59 | 32..39 |
| smallest / median / largest panel | 82 / 198 / 354 px | 82 / 198 / 396 px |
| document height after refinement | 12912 px | 13032 px |
| gap below the last message | 0 px | 0 px |
| visible messages moved while heights refined | 0 px | 0 px |
| host errors / status text | none | none |
| first iframe visible | 100 ms | 439 ms |

The after variant started at 18242 px because placeholder heights come from the
message text and only become real heights when a message first renders; the
total converged to 13032 px, 0.9 % above the fully measured baseline. When the
fixture is scrolled through, every visited message keeps its measured height.

The after variant reaches its first iframe later because it first creates a
placeholder panel for every message and only then renders the window. That is
60 lightweight sections instead of 60 Gecko realms, and the harness number
includes a fabricated `renderMarkdown` reply that costs one message hop, so it
is not a device startup timing. The iframe reduction and the geometry
convergence are the parts this harness is evidence for.
