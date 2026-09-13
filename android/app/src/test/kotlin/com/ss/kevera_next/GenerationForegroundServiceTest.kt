package com.ss.kevera_next

import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GenerationForegroundServiceTest {

    @Test
    fun contractNotificationCannotReplaceARealGenerationNotification() {
        assertNotEquals(
            GenerationForegroundService.NOTIFICATION_ID,
            GenerationForegroundService.CONTRACT_NOTIFICATION_ID,
        )
    }

    private fun createPayload(generationId: String, terminal: Boolean, phase: String = "generating"): GenerationPresentationPayload {
        return GenerationPresentationPayload(
            version = 1,
            generationId = generationId,
            phase = phase,
            title = "Test Conversation",
            subtitle = if (terminal) "Finished" else "Generating…",
            detail = if (terminal) "Done" else "Tokens…",
            progressMode = "indeterminate",
            progress = null,
            terminal = terminal
        )
    }

    @Test
    fun testNullActiveGeneration_acceptsNonTerminalPayload() {
        val payload = createPayload("gen-B", terminal = false)
        assertTrue(
            "New non-terminal payload should be accepted when active generation is null",
            GenerationForegroundService.shouldAcceptPayload(null, payload)
        )
    }

    @Test
    fun testNullActiveGeneration_ignoresLateTerminalPayload() {
        val payload = createPayload("gen-A", terminal = true, phase = "completed")
        assertFalse(
            "Late terminal payload for inactive generation must not establish active generation or start service",
            GenerationForegroundService.shouldAcceptPayload(null, payload)
        )
    }

    @Test
    fun testActiveB_acceptsCoordinatorSwitchToNonTerminalA() {
        val activeGenerationId = "gen-B"
        val payloadA = createPayload("gen-A", terminal = false)
        assertTrue(
            "The coordinator must be able to switch the foreground lane",
            GenerationForegroundService.shouldAcceptPayload(activeGenerationId, payloadA)
        )
    }

    @Test
    fun testActiveB_ignoresLateTerminalA() {
        val activeGenerationId = "gen-B"
        val payloadA = createPayload("gen-A", terminal = true, phase = "completed")
        assertFalse(
            "Active generation B must ignore late terminal payload A",
            GenerationForegroundService.shouldAcceptPayload(activeGenerationId, payloadA)
        )
    }

    @Test
    fun testActiveB_acceptsMatchingNonTerminalB() {
        val activeGenerationId = "gen-B"
        val payloadB = createPayload("gen-B", terminal = false)
        assertTrue(
            "Active generation B must accept updates matching gen-B",
            GenerationForegroundService.shouldAcceptPayload(activeGenerationId, payloadB)
        )
    }

    @Test
    fun testActiveB_acceptsMatchingTerminalB() {
        val activeGenerationId = "gen-B"
        val payloadB = createPayload("gen-B", terminal = true, phase = "completed")
        assertTrue(
            "Active generation B must accept terminal payload matching gen-B to complete normally",
            GenerationForegroundService.shouldAcceptPayload(activeGenerationId, payloadB)
        )
    }
}
