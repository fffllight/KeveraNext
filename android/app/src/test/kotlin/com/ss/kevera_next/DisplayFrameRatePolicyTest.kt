package com.ss.kevera_next

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DisplayFrameRatePolicyTest {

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
