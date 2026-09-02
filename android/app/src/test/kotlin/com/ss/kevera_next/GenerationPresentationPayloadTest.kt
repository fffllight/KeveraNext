package com.ss.kevera_next

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GenerationPresentationPayloadTest {

    @Test
    fun testFromMap_validPayload() {
        val map = mapOf(
            "version" to 1,
            "generationId" to "gen-123",
            "phase" to "generating",
            "title" to "Assistant Chat",
            "subtitle" to "Generating…",
            "detail" to "Generating response…",
            "progressMode" to "indeterminate",
            "progress" to null,
            "terminal" to false
        )

        val payload = GenerationPresentationPayload.fromMap(map)
        assertNotNull(payload)
        assertEquals(1, payload!!.version)
        assertEquals("gen-123", payload.generationId)
        assertEquals("generating", payload.phase)
        assertEquals("Assistant Chat", payload.title)
        assertEquals("Generating…", payload.subtitle)
        assertEquals("Generating response…", payload.detail)
        assertEquals("indeterminate", payload.progressMode)
        assertNull(payload.progress)
        assertFalse(payload.terminal)
    }

    @Test
    fun testFromMap_unknownPhaseFallsBackToGenerating() {
        val map = mapOf(
            "version" to 1,
            "generationId" to "gen-456",
            "phase" to "some_unknown_future_phase",
            "title" to "Chat",
            "subtitle" to "Working…",
            "detail" to "Working…",
            "progressMode" to "none",
            "terminal" to false
        )

        val payload = GenerationPresentationPayload.fromMap(map)
        assertNotNull(payload)
        assertEquals("generating", payload!!.phase)
    }

    @Test
    fun testFromMap_missingGenerationIdReturnsNull() {
        val map = mapOf(
            "version" to 1,
            "phase" to "generating",
            "title" to "Chat"
        )

        val payload = GenerationPresentationPayload.fromMap(map)
        assertNull(payload)
    }

    @Test
    fun testFromMap_terminalCompleted() {
        val map = mapOf(
            "version" to 1,
            "generationId" to "gen-789",
            "phase" to "completed",
            "title" to "Chat",
            "subtitle" to "Completed",
            "detail" to "Completed",
            "progressMode" to "none",
            "terminal" to true
        )

        val payload = GenerationPresentationPayload.fromMap(map)
        assertNotNull(payload)
        assertEquals("completed", payload!!.phase)
        assertTrue(payload.terminal)
    }
}
