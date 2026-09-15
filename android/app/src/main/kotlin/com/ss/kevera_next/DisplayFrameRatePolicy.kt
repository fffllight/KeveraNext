package com.ss.kevera_next

data class DisplayCapabilitySnapshot(
    val hasArrSupport: Boolean,
    val suggestedHighRate: Float?,
    val supportedRefreshRates: List<Float>,
    val currentModeWidth: Int,
    val currentModeHeight: Int,
    val currentModeRefreshRate: Float,
    val supportedModes: List<DisplayModeSnapshot>
)

data class DisplayModeSnapshot(
    val modeId: Int,
    val physicalWidth: Int,
    val physicalHeight: Int,
    val refreshRate: Float
)

data class FrameRateDecision(
    val targetFrameRate: Float,
    val reason: String,
    val isHighRateApplied: Boolean
)

object DisplayFrameRatePolicy {
    private const val BASELINE_FRAME_RATE = 60f

    fun decideTargetFrameRate(
        snapshot: DisplayCapabilitySnapshot,
        active: Boolean = true,
        balanced: Boolean = false,
        powerSave: Boolean = false,
        thermalRestricted: Boolean = false
    ): FrameRateDecision {
        if (!active || balanced || powerSave || thermalRestricted) {
            return FrameRateDecision(0f, "System choice", false)
        }
        // 1. ARR (Adaptive Refresh Rate) path - prefer system suggestion for HIGH category
        if (snapshot.hasArrSupport) {
            val suggested = snapshot.suggestedHighRate
            if (suggested != null && suggested > 0f && suggested.isFinite()) {
                return FrameRateDecision(
                    targetFrameRate = suggested,
                    reason = "ARR suggested high frame rate: $suggested Hz",
                    isHighRateApplied = suggested > BASELINE_FRAME_RATE
                )
            }
        }

        // 2. Fallback: select highest refresh rate among modes matching current physical resolution
        val matchingModes = snapshot.supportedModes.filter { mode ->
            mode.physicalWidth == snapshot.currentModeWidth &&
                mode.physicalHeight == snapshot.currentModeHeight &&
                mode.refreshRate.isFinite() &&
                mode.refreshRate > 0f
        }

        val highestMatchingRate = matchingModes.maxOfOrNull { it.refreshRate }
        if (highestMatchingRate != null && highestMatchingRate > 0f) {
            return FrameRateDecision(
                targetFrameRate = highestMatchingRate,
                reason = "Fallback matching physical resolution (${snapshot.currentModeWidth}x${snapshot.currentModeHeight}) highest rate: $highestMatchingRate Hz",
                isHighRateApplied = highestMatchingRate > BASELINE_FRAME_RATE
            )
        }

        // 3. Last-resort fallback: use current display refresh rate or 60 Hz baseline
        val fallbackRate = if (snapshot.currentModeRefreshRate.isFinite() && snapshot.currentModeRefreshRate > 0f) {
            snapshot.currentModeRefreshRate
        } else {
            BASELINE_FRAME_RATE
        }

        return FrameRateDecision(
            targetFrameRate = fallbackRate,
            reason = "Fallback to current display refresh rate: $fallbackRate Hz",
            isHighRateApplied = fallbackRate > BASELINE_FRAME_RATE
        )
    }
}

/** Activity grace period, independent of Android so lifecycle timing is testable. */
class DisplayActivityState {
    companion object {
        const val IDLE_DELAY_MS = 300L
    }

    private var moving = false
    private var idleDeadline: Long? = null

    fun update(active: Boolean, now: Long) {
        if (active) {
            moving = true
            idleDeadline = null
        } else if (moving) {
            moving = false
            idleDeadline = now + IDLE_DELAY_MS
        }
    }

    fun requested(now: Long): Boolean = moving || (idleDeadline?.let { now < it } == true)

    fun clearGrace() { idleDeadline = null }

    fun clear() {
        moving = false
        idleDeadline = null
    }
}
