package com.ss.kevera_next

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GenerationNotificationRendererTest {

    @Test
    fun testCreateSpec_activeReasoning() {
        val payload = GenerationPresentationPayload(
            version = 1,
            generationId = "gen-1",
            phase = "reasoning",
            title = "Test Conversation",
            subtitle = "Thinking…",
            detail = "Thinking…",
            progressMode = "indeterminate",
            progress = null,
            terminal = false
        )

        val spec = GenerationNotificationRenderer.createSpec(payload)
        assertEquals(GenerationNotificationRenderer.CHANNEL_ID, spec.channelId)
        assertEquals("Test Conversation", spec.title)
        assertEquals("Thinking…", spec.text)
        assertTrue(spec.isOngoing)
        assertTrue(spec.isIndeterminate)
        assertTrue(spec.hasCancelAction)
        assertFalse(spec.autoCancel)
    }

    @Test
    fun testCreateSpec_activeToolRunning() {
        val payload = GenerationPresentationPayload(
            version = 1,
            generationId = "gen-2",
            phase = "toolRunning",
            title = "Agent Conversation",
            subtitle = "Using echo…",
            detail = "Using echo…",
            progressMode = "indeterminate",
            progress = null,
            terminal = false
        )

        val spec = GenerationNotificationRenderer.createSpec(payload)
        assertEquals("Using echo…", spec.text)
        assertTrue(spec.isOngoing)
        assertTrue(spec.hasCancelAction)
        assertTrue(spec.isIndeterminate)
    }

    @Test
    fun testCreateSpec_terminalCompleted() {
        val payload = GenerationPresentationPayload(
            version = 1,
            generationId = "gen-3",
            phase = "completed",
            title = "Agent Conversation",
            subtitle = "Completed",
            detail = "Completed",
            progressMode = "none",
            progress = null,
            terminal = true
        )

        val spec = GenerationNotificationRenderer.createSpec(payload)
        assertEquals("Completed", spec.text)
        assertFalse(spec.isOngoing)
        assertFalse(spec.hasCancelAction)
        assertFalse(spec.isIndeterminate)
        assertTrue(spec.autoCancel)
    }

    @Test
    fun testCreateSpec_terminalFailed() {
        val payload = GenerationPresentationPayload(
            version = 1,
            generationId = "gen-4",
            phase = "failed",
            title = "Agent Conversation",
            subtitle = "Generation failed",
            detail = "Rate limit reached",
            progressMode = "none",
            progress = null,
            terminal = true
        )

        val spec = GenerationNotificationRenderer.createSpec(payload)
        assertEquals("Rate limit reached", spec.text)
        assertFalse(spec.isOngoing)
        assertFalse(spec.hasCancelAction)
        assertTrue(spec.autoCancel)
    }
}
