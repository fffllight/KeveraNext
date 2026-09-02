# HyperOS 4 Display Capability & High Refresh Rate Audit

## 1. Background & Scope

Kevera Next is an Android 17 (API 37) application running on Xiaomi HyperOS 4.
Phase 9A establishes the baseline for display capability discovery and high refresh rate hints for the Flutter UI surface.

This audit evaluates available display and refresh rate interfaces across the Android framework and Xiaomi HyperOS platform to determine the optimal, reliable integration path.

---

## 2. Evaluated Candidate Interfaces

### Candidate A: Android 16+ / 17 Adaptive Refresh Rate (ARR) + Surface Frame-Rate Hint (Adopted Baseline)
* **APIs**:
  * `android.view.Display.hasArrSupport()`
  * `android.view.Display.getSuggestedFrameRate(Display.FRAME_RATE_CATEGORY_HIGH)`
  * `android.view.Display.getSupportedRefreshRates()`
  * `android.view.Surface.setFrameRate(float, int, int)` with `FRAME_RATE_COMPATIBILITY_DEFAULT` and `CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS`
* **Privilege / Permissions**: None required (standard Android public framework API).
* **Official Status**: Officially recommended by Xiaomi HyperOS Developer Platform in the Android 15/16/17 adaptation guides for dynamic refresh rate control.
* **Behavior & Safety**:
  * Provides the exact system-suggested target rate for the `HIGH` category (e.g., 90 Hz, 120 Hz, or 144 Hz depending on display hardware and system policy).
  * Applied directly to the underlying `Surface` of `FlutterSurfaceView`.
  * Preserves system ARR: the OS retains full authority to scale down panel refresh rate during idle periods, thermal throttling, or battery saver mode.
* **Decision**: **Adopted as primary baseline.**

### Candidate B: Xiaomi Application Accelerator (MiBridge / `setScene`)
* **APIs**: `MiBridge.setScene(uid, pkgName, sceneId)` / `checkDebugPermission()`.
* **Privilege / Permissions**: Requires Xiaomi enterprise developer qualification, private authentication token, and proprietary vendor SDK binding.
* **Behavior & Safety**: Designed for authorized partner games and commercial benchmark suites. Ordinary third-party or self-use applications fail authentication at runtime.
* **Decision**: **Rejected.** Inappropriate for a standalone self-use app baseline.

### Candidate C: QuickApp / MiniGame Runtime APIs
* **APIs**: `device.getInfo.screenRefreshRate`, `MiBridge.Instance.SetScreenFPS(fps)`.
* **Context**: QuickApp JS runtime and Unity-exported mini-games.
* **Decision**: **Rejected.** Irrelevant to native Android / Flutter apps.

### Candidate D: Stylus Handwriting Prediction Engine
* **APIs**: `MiuiStrokeEstimate.setRefreshRate()`.
* **Context**: Low-latency stylus path prediction.
* **Decision**: **Rejected.** Not a general display rendering interface.

### Candidate E: Camera Ecosystem Engine
* **APIs**: `setPreviewFpsRange()`, `getSupportedPreviewFpsRange()`.
* **Context**: Camera sensor frame capture range.
* **Decision**: **Rejected.** Dedicated to camera streams.

### Candidate F: Window Mode Forcing (`preferredDisplayModeId`)
* **APIs**: `window.attributes.preferredDisplayModeId = modeId`.
* **Context**: Forces WindowManager to lock into a specific display mode ID.
* **Disadvantages**: Highly invasive, disables system ARR, risks visual mode-switch flickering/black frames, and overrides user power profiles.
* **Decision**: **Rejected for default behavior.** Only considered as an extreme fallback if `Surface.setFrameRate` is completely ignored by a specific ROM build.

### Candidate G: Root / System Settings Mutation (`settings put system peak_refresh_rate`)
* **Context**: Shell or KernelSU scripts modifying global system settings.
* **Disadvantages**: Outside app boundary, modifies global OS state, violates self-contained app architecture.
* **Decision**: **Explicit Non-Goal.** Phase 9A baseline relies strictly on app-owned Surface hints.

---

## 3. Decision Matrix & Fallback Hierarchy

```text
Display Initialization / Surface Available
                 ↓
      Display.hasArrSupport()?
        ├── YES → Display.getSuggestedFrameRate(HIGH) valid (>0, finite)?
        │           ├── YES → Apply suggested rate to Surface
        │           └── NO  → Fallback to Mode Inspection
        └── NO  → Fallback to Mode Inspection
                           ↓
              Display.supportedModes matching
                current physical resolution?
                    ├── YES → Apply highest refresh rate for current resolution
                    └── NO  → Fallback to current display refresh rate / 60 Hz baseline
```

---

## 4. Key Invariants

1. **No hard-coded 120 Hz**: Targets are discovered dynamically from hardware and system hints.
2. **Never switch physical resolution**: Fallback mode selection strictly preserves `currentModeWidth` and `currentModeHeight`.
3. **Seamless only**: Uses `CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS` to prevent black screens or mode interruptions.
4. **ARR preservation**: `setFrameRate` conveys intent for the active UI; the system remains free to adjust actual panel refresh rate based on thermals and battery state.
5. **Clean lifecycle cleanup**: Surface references and callbacks are detached and reset on `surfaceDestroyed` and `onDestroy`. Control is yielded back (`0 Hz`) on `onPause`.
