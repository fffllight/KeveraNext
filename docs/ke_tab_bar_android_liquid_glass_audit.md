# KeTabBar V4: AndroidLiquidGlass `LiquidBottomTabs` audit

## 2026-09-05 HyperOS device-reference adjustment

The later user-supplied 1200 × 2608 clock screenshots supersede the static geometry and press-scale decisions below. The resting outer capsule is approximately `(72, 2370)–(1128, 2536)` px; the selected stopwatch capsule is approximately `(584, 2380)–(868, 2526)` px. Matching the existing 24 dp horizontal inset implies a 3 px/dp reference scale; device density was not queried.

`KeTabBar` now uses a 56 dp expanded height, at least 24 dp bottom clearance (or the runtime bottom inset plus 6 dp, whichever is larger), and 8 dp inner horizontal padding. The lens spans one slot plus 10 dp at 48 dp high: 94 × 48 dp on the inferred 400 dp viewport. Scroll minimization remains, with a 44.8 dp panel and 38.4 dp lens height. Icons/labels use 24/11 dp when expanded.

Tap feedback preserves capsule/content scale and adds a roughly 1 dp damped horizontal wobble on settlement; drag retains spring following and velocity deformation and now includes movement from pointer down. Wobble timing follows the user's requested behavior, not motion reconstructed from static screenshots. Material, shader parameters, Paper/Wine colors and tint-through-lens composition remain unchanged. Geometry, tap motion, drag displacement, RTL, fallback and shell navigation pass focused widget checks; these checks do not establish physical-device animation or shader fidelity.

## Audit identity and scope

This audit was completed before production implementation.

- Kevera baseline: `daily_driver_ui_polish` at `e5b39e98abf0f27f895947fd087cd4352d7b5783` (`feat(ui): implement KeTabBar V3 with scroll minimize and refractive selection lens`). The worktree was clean before this document was added.
- Kyant baseline: [`Kyant0/AndroidLiquidGlass`](https://github.com/Kyant0/AndroidLiquidGlass) branch `kmp` at `65ab177e90e5c1d8c62e70cf7755841982da65f6` (2026-08-26).
- Primary source: [`LiquidBottomTabs.kt`](https://github.com/Kyant0/AndroidLiquidGlass/blob/kmp/app/src/commonMain/kotlin/com/kyant/backdrop/catalog/components/LiquidBottomTabs.kt).
- Shape source: `io.github.kyant0:shapes:1.2.1`, `Capsule.kt` at `ad83e4ad9ca6219cb0091fdc75d9b349865bf12b`.
- License: AndroidLiquidGlass is Apache-2.0. Kevera's existing fragment shader already carries Kyant attribution for its rounded-rectangle SDF and edge-refraction math; that attribution must remain.

The Kevera files read in full were `lib/shell/ke_tab_bar.dart`, `lib/shell/kevera_shell_page.dart`, `lib/theme/glass/ke_glass_surface.dart`, `lib/theme/glass/ke_liquid_glass_filter.dart`, `assets/shaders/kevera_liquid_glass.frag`, and the current tab-bar/shell tests. The Kyant audit followed `LiquidBottomTabs` through `LiquidBottomTab`, `DampedDragAnimation`, `DragGestureInspector`, `InteractiveHighlight`, `Backdrop`, `LayerBackdrop`, `CombinedBackdrop`, `drawBackdrop`, `blur`, `vibrancy`, `lens`, `Highlight`, `Shadow`, `InnerShadow`, their drawing modifiers and shaders, and `Capsule`.

## Difference matrix

`Kevera V3` uses only the requested classifications. `Decision` describes the V4 action.

| Capability | Kyant | Kevera V3 | Decision | Evidence and V4 direction |
| --- | --- | --- | --- | --- |
| outer backdrop | Explicit caller-owned `Backdrop`; panel samples it by coordinates | `partial` | ADAPT | `KeGlassSurface` samples already-painted page content with `BackdropFilter`, but has no reusable backdrop object. Keep that native Flutter path and make the later lens see the already-composited panel. |
| local selection lens | One tab-wide, 56 dp moving capsule over a 64 dp panel | `partial` | ADAPT | V3 has a 60 x 40 lens, but it is painted before tab content and is geometrically rigid. Keep V3 geometry initially; change composition and interaction. |
| combined backdrop | `rememberCombinedBackdrop(backdrop, tabsBackdrop)` draws page and recorded accent tab layer into the lens input | `missing` | ADAPT | Flutter has no direct `LayerBackdrop` equivalent. Paint the neutral tab row before the lens so the lens `BackdropFilter` samples page + outer panel + neutral tabs, then reveal a real aligned Wine content replica inside the same moving clip. The Wine replica cannot be folded into the same `BackdropFilter` input without an extra captured texture; record this approximation rather than claim exact equivalence. |
| base blur | 8 dp radius on both panel and hidden accent layer | `equivalent` | KEEP | Kevera already composes Gaussian blur with its Impeller shader. Preserve role-specific V3 tuning rather than copying Kyant's density-specific number. |
| vibrancy | Saturation color matrix at 1.5 | `partial` | ADAPT | Kevera shader has saturation (1.06 outer, 1.08 lens) but a quieter Paper/Wine palette. Preserve Kevera tuning unless device comparison proves it too flat. |
| lens refraction | Panel: 24/24; moving lens: 0 to 10/14 with press progress | `partial` | ADAPT | Existing shader implements the same attributed SDF/edge curve, but the V3 moving lens uses a constant 12/10 and samples the wrong layer order. Drive local refraction coherently from interaction progress; do not add another shader. |
| chromatic aberration | Enabled only on moving lens and multiplied by interaction refraction | `partial` | ADAPT | `u_dispersion` and RGB-separated sampling already exist, but V3 uses a constant 0.8. Make dispersion extremely subtle at rest and interaction-dependent on the local lens only. |
| rim highlight | Directional 0.5 dp blurred additive outline; opacity follows press | `partial` | ADAPT | Kevera has a directional shader edge band plus a static border. Retain the shader cue, drive strength/direction from the unified interaction state, and avoid a thick border. |
| outer shadow | Default 24 dp soft shadow at 10% black; moving-lens opacity follows press | `partial` | ADAPT | V3 has a static soft `BoxShadow`. Keep a soft rest cue and scale it modestly with interaction. |
| inner shadow | Inset black shadow, radius `8 dp * pressProgress`, opacity follows press | `missing` | PORT | Add one semantic inner-shadow strength to the existing shader and use the opposing edge band. No extra renderer or neumorphic treatment. |
| interactive highlight | Shared full-panel additive wash plus a finger-position radial highlight; spring-smoothed position | `missing` | PORT | V3 highlight has a fixed angle and no contact input. Derive lens light direction from contact position and add a bounded panel-local radial wash only while engaged. |
| unified press progress | One spring value drives panel scale, duplicate-layer lens/highlight, moving-lens optics/shadows and deformation | `missing` | PORT | Replace independent item boolean press effects with one normalized tab-bar interaction value. |
| drag following | Target accumulates horizontal deltas; lens animates toward each target | `partial` | ADAPT | V3 assigns the lens directly from absolute finger X. Accumulate logical delta and let a critically damped Flutter spring follow it. |
| drag damping | `Animatable.animateTo` with damping ratio 1 and stiffness 1000 | `missing` | PORT | Use Flutter `SpringSimulation`; no dependency or physics framework. Clamp logical range and retain spring lag rather than allowing lens escape. |
| release spring | Settles to rounded target; press release waits until the value is close to target | `missing` | PORT | V3 uses a 260 ms `easeOutCubic`. Snap to nearest logical tab with a spring and fade press progress only after near-settlement. |
| nearest-tab snapping | Rounds the clamped drag target on release | `partial` | ADAPT | V3 previews by absolute segment/floor. Use nearest logical target (`round`) consistently for preview and release. |
| velocity deformation | Independent spring-smoothed velocity; X stretches and Y compresses with bounded +/-0.2 input | `missing` | PORT | Track logical drag velocity and apply smaller bounded X/Y deformation suitable for Kevera's shorter 40 dp lens. Return exactly to 1 x 1 at rest. |
| pressed deformation | Lens scales from 56 to 78 dp equivalent; hidden selected content scales to 1.2 | `partial` | ADAPT | V3 shrinks individual tab content to 0.98 while the lens remains rigid. Move the response to the lens/selected replica and keep it restrained for Kevera geometry. |
| selected tint masking | Accent content is visible only through the moving lens | `missing` | PORT | Paint the base row neutral and an aligned Wine replica inside the moving lens clip. The visible selected tab stays Wine when settled; dragging reveals Wine under the travelling lens. |
| duplicate selected layer | Full duplicate row, hidden from display/semantics, color-filtered accent and recorded as `LayerBackdrop` | `missing` | PORT | Build one semantics-free, pointer-free Wine replica from the same item data. Do not substitute a Wine rectangle. Avoid duplicating badges. |
| panel translation | Up to 4 dp eased translation derived from accumulated drag, then spring return | `missing` | DO NOT PORT | It adds whole-navigation drift while Kevera's root bar is also resizing from scroll. The selection lens already supplies motion; omit unless real-device comparison shows a material coherence loss. |
| capsule geometry | Continuous-corner capsule with radius = half the minimum dimension | `equivalent` | KEEP | V3 uses circular `BorderRadius` at half height. For this pill silhouette the observable geometry is equivalent; do not restart static dimension tuning. |
| RTL handling | Reverses logical-to-visual lens translation and drag direction | `missing` | PORT | V3's `Row` reverses but lens math does not. Mirror visual index and horizontal delta while preserving logical callback indices. |
| badges | Demo component has no badge behavior | `different by design` | KEEP | Preserve Kevera badges in the neutral/base row, including while dragging and minimized; do not duplicate/tint them in the Wine replica. |
| scroll-driven shrink | Not implemented by Kyant sample | `different by design` | KEEP | Preserve V3's real width/height/lens/icon/text interpolation and shell scroll plumbing. Interaction state must work at both geometries. |
| haptics | No haptic behavior in the audited component | `different by design` | KEEP | Preserve Kevera selection haptics at preview/commit boundaries without adding repeated vibration on every frame. |
| shader fallback | Unsupported render effects no-op; interactive highlight has a flat-color fallback | `equivalent` | KEEP | Kevera already falls back to blur + tint. Wine masking and all input/selection state must remain functional without `ImageFilter.shader`. |

## Kyant layer and interaction model

### 1. Main panel layer

The visible 64 dp panel is a capsule that samples the caller-provided backdrop. Its effect chain is vibrancy, 8 dp blur, then a 24/24 rounded-rectangle lens. A 40%-opaque light/dark container surface is drawn above that backdrop. The panel scales uniformly by an extra 16 dp of width as `pressProgress` rises. `InteractiveHighlight.modifier` then adds a low global white wash plus a radial white contribution whose source follows the moving selection position.

This is not just a clipped blur: backdrop sampling, color amplification, refraction, surface fill and interaction illumination are separate contributions.

Kevera's outer `KeGlassSurface` already combines blur, saturation, SDF refraction, tint, rim light, border and shadow. V4 should keep it as the outer material source and add only the missing interaction illumination; changing its established V3 geometry is not justified by this audit.

### 2. Hidden selected-content layer

Kyant renders the tab row a second time. The second row is:

- removed from semantics;
- hidden from normal display with zero alpha;
- rendered into a `LayerBackdrop` graphics layer;
- filtered with the same page backdrop, panel surface and interaction highlight;
- tinted wholesale with the accent color;
- uniformly scaled from 1.0 to 1.2 with the shared press progress.

`LayerBackdropModifier` draws its content normally and also records the draw into a coordinate-aware `GraphicsLayer`. `CombinedBackdrop` later draws the page backdrop and this recorded accent layer in order. The moving lens therefore refracts a composition that includes selected-colored tab glyphs, rather than merely sitting behind an independently recolored icon.

Flutter does not expose Compose's coordinate-aware reusable `GraphicsLayer` as a backdrop source. The closest bounded implementation is to paint the neutral row before the moving `BackdropFilter`, allowing that filter to sample page + outer glass + neutral content, and paint an aligned duplicate Wine row inside the moving lens clip. This preserves the visible tint-through-lens behavior and a single item source without adding continuous snapshots or a second shader. The Wine replica itself is composited after the backdrop filter, so it is not refracted in exactly the same render pass; this is a known approximation to verify on device.

### 3. Moving lens layer

The moving capsule occupies one tab slot and uses the combined backdrop. At rest its refraction, chromatic aberration, highlight, shadow and inner shadow are zero; a low-contrast surface distinguishes the selected slot. As press progress rises:

- refraction ramps to 10/14 dp;
- chromatic aberration is enabled on this layer only;
- directional rim highlight appears;
- outer and inner shadows appear;
- the rest surface fades into a subtle dark engaged surface;
- the capsule grows;
- horizontal velocity stretches/compresses X while applying the inverse, smaller response to Y.

The content row itself owns clicks. The moving lens owns drag inspection. `DragGestureInspector` observes from initial pointer down, follows pointer replacement, stops if input is consumed, and does not impose a separate drag slop. `DampedDragAnimation` then owns five related animated quantities: logical value, normalized velocity, press progress, X scale and Y scale. The value and press springs are critically damped at stiffness 1000; velocity uses damping ratio 0.5/stiffness 300; X/Y scale use 0.6/250 and 0.7/250. Release waits until the logical value is close to its target before returning press/scale to rest.

Kevera should reproduce the ownership principle, not Compose internals: one local Flutter state object owns logical position, target, velocity, preview index, drag lifecycle and normalized press progress. Flutter's animation controllers and `SpringSimulation` are sufficient.

## Helper findings

- `Backdrop` is a drawing contract, not a blur widget. Coordinate-dependent implementations replay a recorded layer in the receiver's coordinate space.
- `LayerBackdrop` stores a `GraphicsLayer` plus its layout coordinates; its inverse transform keeps backdrop content spatially aligned when the consumer is translated/scaled.
- `CombinedBackdrop` simply draws two or more backdrop sources in order with the same inverse layer transform. This ordering is why the accent replica participates in the moving lens.
- `drawBackdrop` clips through an offscreen graphics layer, applies the ordered render-effect chain, draws optional surface/content/front phases, and composes outer shadow, rim highlight and inner shadow as distinct modifiers.
- `blur` uses clamp edge treatment and tracks padding when needed.
- `vibrancy` is a 1.5-saturation color matrix, not a separate blur.
- `lens` supports rounded shapes only. It uses the rounded-rectangle SDF, an edge-height circular mapping, the SDF gradient and optional depth vector; its dispersion variant samples seven spectral positions.
- `Highlight.Default` is a 0.5 dp, half-width-blurred, directional additive outline at 50% white before caller opacity.
- `Shadow.Default` is a 24 dp black blur at 10%, offset downward by one-sixth radius. It draws and clears the shape interior, so it is a true outer shadow.
- `InnerShadow` clips to the shape, draws the outline, offsets a clear mask and blurs the result. `LiquidBottomTabs` uses an 8 dp maximum radius and black at 15% before caller opacity.
- `InteractiveHighlight` springs both opacity and contact position. It adds 8% white across the surface plus a 15% radial contribution during full press, with a flat 25% fallback when runtime shaders are unavailable.
- `Capsule` uses half the minimum dimension for all corners and Kyant's continuous corner style. Kevera's existing half-height pill is the correct minimal mapping for the fixed tab/lens silhouettes.

## V4 implementation boundary

The production implementation should remain local to Flutter/Impeller:

1. Reorder the tab stack into neutral row, interaction highlight and moving lens so the lens samples the already-painted panel/tab composition.
2. Render one aligned, semantics-free Wine replica inside the lens clip.
3. Replace cubic/direct lens positioning with delta-driven critically damped spring following, nearest-index settlement and RTL-correct logical math.
4. Drive refraction, dispersion, rim strength, inner edge, soft shadow and bounded deformation from one press progress plus tracked velocity/contact position.
5. Add only the missing inner-shadow shader input to the existing attributed shader if the device result needs it.
6. Keep V3 dimensions, scroll-collapse plumbing, Paper/Wine tokens, badges, haptics, diagnostics and blur/tint fallback.

No Rust, FRB, storage, provider, prompt, RP, Moments, Album, new dependency, native view, Compose embedding, secondary renderer or continuous snapshot path is justified.

## Planned validation

- Focused widget tests: tap selection, delta drag and nearest settlement, moving lens position, press-progress engage/release, Wine replica, badges, RTL, minimized geometry integration and forced shader fallback interaction.
- Static gates: `dart format`, focused `flutter test`, then `flutter analyze`.
- Shader/build gate: compile the existing registered fragment shader through an Android debug/release build.
- Real-device gate: verify shader diagnostics and compare outer transparency, lens distortion, Wine reveal, drag/spring response, deformation, rim/inner edge, dispersion, readability and scroll shrink on the Android 17/HyperOS target. Static/widget/build results are not device acceptance.

## Final status

Implementation is complete at the Flutter/Impeller layer. The exact Kyant hidden-layer replay cannot be expressed by Flutter's `BackdropFilter` without capturing and feeding a second texture, so V4 uses the bounded approximation specified above: the lens now samples the already-painted outer panel and neutral row, while a real aligned Wine row is clipped inside the lens as foreground content. This avoids continuous snapshots, a second shader and a second renderer.

| Capability | Result | Implementation result |
| --- | --- | --- |
| outer backdrop | kept Kevera implementation | Retained `KeGlassSurface` and its page backdrop; added force-fallback propagation for an honest full-surface fallback test. |
| local selection lens | adapted | Reordered after neutral content, gained spring state, press optics and deformation while keeping V3 dimensions. |
| combined backdrop | adapted | The lens samples page + outer glass + previously painted neutral tabs. Exact inclusion of the hidden Wine texture is blocked by Flutter/Impeller's lack of a coordinate-aware `LayerBackdrop`; the Wine replica is aligned inside the same lens clip instead. |
| base blur | kept Kevera implementation | Retained the existing composed Gaussian blur and role tuning. |
| vibrancy | kept Kevera implementation | Retained Paper/Wine-appropriate saturation rather than copying Kyant's 1.5 value. |
| lens refraction | adapted | Existing attributed SDF shader now ramps local lens height/amount/depth from unified press progress. |
| chromatic aberration | adapted | Existing `u_dispersion` is local to the selection lens and ramps from 0.04 at rest to 0.75 engaged. |
| rim highlight | adapted | Existing directional band now follows contact-derived angle and press strength. |
| outer shadow | adapted | Soft lens `BoxShadow` remains and responds modestly to press progress. |
| inner shadow | ported | Added `innerShadowAlpha` to the existing spec/shader; the opposing directional edge darkens only with engagement. |
| interactive highlight | ported | A bounded panel-local radial wash follows contact position; the lens rim direction uses the same contact. |
| unified press progress | ported | One critically damped controller drives refraction, dispersion, highlights, inner edge, shadow and scale. |
| drag following | adapted | Drag accumulates logical deltas while the lens follows through a critical spring instead of jumping to absolute finger X. |
| drag damping | ported | Flutter `SpringSimulation`, mass 1/stiffness 1000/damping ratio 1; no dependency. |
| release spring | ported | Release rounds the clamped logical target, settles through the same spring and returns press progress after settlement. |
| nearest-tab snapping | adapted | Preview and final commit now use the rounded logical target. |
| velocity deformation | ported | Controller velocity produces bounded symmetric X stretch/Y compression only while engaged; both return to 1 at rest. |
| pressed deformation | adapted | Lens grows to 1.06; Wine content grows only to 1.02 after emulator screenshots showed 1.06 created distracting neutral/Wine ghosting. |
| selected tint masking | ported | Neutral base content stays neutral; a moving lens clip reveals the Wine replica and its active filled icon. |
| duplicate selected layer | ported | One pointer-free, semantics-free row is generated from the same item data. Badges are deliberately not duplicated. |
| panel translation | intentionally omitted | Kevera's scroll-resizing root navigation stays spatially stable. |
| capsule geometry | kept Kevera implementation | Preserved V3 half-height circular pills and all static dimensions. |
| RTL handling | ported | Logical-to-visual position and drag delta are mirrored; callback indices stay logical. |
| badges | kept Kevera implementation | Single base-layer badge remains visible and is sampled by the lens without duplicate Wine tint. |
| scroll-driven shrink | kept Kevera implementation | Existing shell notifications and real geometry interpolation are unchanged. |
| haptics | kept Kevera implementation | Preview/tap selection clicks remain discrete. |
| shader fallback | kept Kevera implementation | Blur/tint fallback now has a full KeTabBar force path; spring drag and Wine selection remain functional. |

### Validation evidence

- `flutter analyze`: no issues.
- Focused widget tests pass for tap/spring placement, neutral + Wine layer composition, badge singularity, external index changes, full touch allocations, minimized geometry, damped drag/preview/nearest snap, edge constraints, velocity deformation, press lifecycle, RTL and forced fallback.
- Shell/navigation tests pass for back behavior, scroll minimize/expand, Discover navigation and Characters navigation.
- Full Flutter suite: all 160 tests pass.
- Android debug build succeeds and compiles the modified registered shader.
- API 37, 16 KB-page x86_64 emulator: Flutter reports Impeller OpenGLES, shader-filter support `true`, fragment program loaded `true`, fallback `false`; drag commits correctly across tabs. The Kyant catalog APK from the audited repository was installed on the same emulator and its `Bottom tabs` rest composition was compared directly.

### Remaining acceptance boundary

No physical Android/HyperOS device was connected during this run. Emulator screenshots and logs cannot prove HyperOS 4 visual fidelity, 120 Hz frame pacing, touch feel or power cost. The mandatory real-device comparison therefore remains **blocked by device availability**, not silently counted as passed. In particular, the exact Wine-replica foreground approximation, subtle dispersion, inner edge and scroll-shrink interaction still require final tuning on the target display.
