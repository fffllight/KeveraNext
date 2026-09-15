package com.ss.kevera_next

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DisplayFrameRatePolicyTest {
    @Test
    fun idleGraceIsCancelledByNewMotionAndClearedOnPause() {
        val activity = DisplayActivityState()
        assertFalse(activity.requested(0))
        activity.update(true, 0)
        activity.update(false, 100)
        assertTrue(activity.requested(399))
        assertFalse(activity.requested(400))
        activity.update(true, 400)
        activity.update(false, 500)
        activity.update(true, 600)
        assertTrue(activity.requested(900))
        activity.clear()
        assertFalse(activity.requested(900))
        activity.update(true, 1000)
        activity.update(false, 1100)
        activity.clearGrace()
        assertFalse(activity.requested(1100))
    }

    @Test
    fun activityAndSystemRestrictionsRelinquishTheHint() {
        val snapshot = DisplayCapabilitySnapshot(
            true, 120f, listOf(60f, 120f), 1080, 2400, 60f,
            listOf(DisplayModeSnapshot(1, 1080, 2400, 120f))
        )
        assertEquals(0f, DisplayFrameRatePolicy.decideTargetFrameRate(snapshot, active = false).targetFrameRate)
        assertEquals(0f, DisplayFrameRatePolicy.decideTargetFrameRate(snapshot, balanced = true).targetFrameRate)
        assertEquals(0f, DisplayFrameRatePolicy.decideTargetFrameRate(snapshot, powerSave = true).targetFrameRate)
        assertEquals(0f, DisplayFrameRatePolicy.decideTargetFrameRate(snapshot, thermalRestricted = true).targetFrameRate)
        assertEquals(120f, DisplayFrameRatePolicy.decideTargetFrameRate(snapshot).targetFrameRate)
    }


    @Test
    fun testCaseA_arrSupported_suggestedHigh120() {
        val snapshot = DisplayCapabilitySnapshot(
            hasArrSupport = true,
            suggestedHighRate = 120f,
            supportedRefreshRates = listOf(60f, 90f, 120f),
            currentModeWidth = 2712,
            currentModeHeight = 1220,
            currentModeRefreshRate = 60f,
            supportedModes = listOf(
                DisplayModeSnapshot(1, 2712, 1220, 60f),
                DisplayModeSnapshot(2, 2712, 1220, 120f)
            )
        )

        val decision = DisplayFrameRatePolicy.decideTargetFrameRate(snapshot)
        assertEquals(120f, decision.targetFrameRate, 0.001f)
        assertTrue(decision.isHighRateApplied)
        assertTrue(decision.reason.contains("ARR suggested"))
    }

    @Test
    fun testCaseB_arrSupported_suggestedHigh90_notOverriddenTo120() {
        val snapshot = DisplayCapabilitySnapshot(
            hasArrSupport = true,
            suggestedHighRate = 90f,
            supportedRefreshRates = listOf(60f, 90f, 120f),
            currentModeWidth = 2712,
            currentModeHeight = 1220,
            currentModeRefreshRate = 60f,
            supportedModes = listOf(
                DisplayModeSnapshot(1, 2712, 1220, 60f),
                DisplayModeSnapshot(2, 2712, 1220, 90f),
                DisplayModeSnapshot(3, 2712, 1220, 120f)
            )
        )

        val decision = DisplayFrameRatePolicy.decideTargetFrameRate(snapshot)
        assertEquals(90f, decision.targetFrameRate, 0.001f)
        assertTrue(decision.isHighRateApplied)
        assertTrue(decision.reason.contains("90.0"))
    }

    @Test
    fun testCaseC_arrUnsupported_matchingResolutionHighestRate() {
        val snapshot = DisplayCapabilitySnapshot(
            hasArrSupport = false,
            suggestedHighRate = null,
            supportedRefreshRates = listOf(60f, 120f, 144f),
            currentModeWidth = 2712,
            currentModeHeight = 1220,
            currentModeRefreshRate = 60f,
            supportedModes = listOf(
                DisplayModeSnapshot(1, 2712, 1220, 60f),
                DisplayModeSnapshot(2, 2712, 1220, 120f),
                DisplayModeSnapshot(3, 1080, 2400, 144f) // Different resolution: must NOT be chosen
            )
        )

        val decision = DisplayFrameRatePolicy.decideTargetFrameRate(snapshot)
        assertEquals(120f, decision.targetFrameRate, 0.001f)
        assertTrue(decision.isHighRateApplied)
        assertTrue(decision.reason.contains("matching physical resolution"))
    }

    @Test
    fun testCaseD_60OnlyDisplay() {
        val snapshot = DisplayCapabilitySnapshot(
            hasArrSupport = false,
            suggestedHighRate = null,
            supportedRefreshRates = listOf(60f),
            currentModeWidth = 1080,
            currentModeHeight = 2400,
            currentModeRefreshRate = 60f,
            supportedModes = listOf(
                DisplayModeSnapshot(1, 1080, 2400, 60f)
            )
        )

        val decision = DisplayFrameRatePolicy.decideTargetFrameRate(snapshot)
        assertEquals(60f, decision.targetFrameRate, 0.001f)
        assertFalse(decision.isHighRateApplied)
    }

    @Test
    fun testCaseE_invalidSuggestionsFallBackToMatchingResolution() {
        val invalidRates = listOf(0f, -1f, Float.NaN, Float.POSITIVE_INFINITY)

        for (invalid in invalidRates) {
            val snapshot = DisplayCapabilitySnapshot(
                hasArrSupport = true,
                suggestedHighRate = invalid,
                supportedRefreshRates = listOf(60f, 120f),
                currentModeWidth = 2712,
                currentModeHeight = 1220,
                currentModeRefreshRate = 60f,
                supportedModes = listOf(
                    DisplayModeSnapshot(1, 2712, 1220, 60f),
                    DisplayModeSnapshot(2, 2712, 1220, 120f)
                )
            )

            val decision = DisplayFrameRatePolicy.decideTargetFrameRate(snapshot)
            assertEquals("Failed for invalid suggestion $invalid", 120f, decision.targetFrameRate, 0.001f)
            assertTrue(decision.isHighRateApplied)
            assertTrue(decision.reason.contains("matching physical resolution"))
        }
    }
}
