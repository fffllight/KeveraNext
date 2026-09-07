package com.ss.kevera_next

import java.nio.file.Files
import java.util.UUID
import org.junit.Assert.*
import org.junit.Test

class DiagnosticJournalTest {
    @Test
    fun commitsCompleteLargeRecordAndLeavesNoPartialFile() {
        val directory = Files.createTempDirectory("diagnostics").toFile()
        try {
            val id = UUID.randomUUID().toString()
            val text = "frame\n".repeat(100_000) + "FINAL FRAME"
            val bytes = text.toByteArray(Charsets.UTF_8)
            commitDiagnosticRecord(directory, id, bytes)
            assertArrayEquals(bytes, directory.resolve("$id.json").readBytes())
            assertFalse(directory.resolve("$id.pending").exists())
            assertThrows(IllegalArgumentException::class.java) {
                commitDiagnosticRecord(directory, "../escape", bytes)
            }
        } finally {
            directory.deleteRecursively()
        }
    }

    @Test
    fun masksCredentialsAndKeepsStackDetails() {
        val raw = "https://alice:pass@example.com/v1?api_key=plainKey&mode=test\n" +
            "Authorization: Bearer arbitraryToken\npassword='localPassword'\n" +
            "Cookie: first=sessionOne; second=sessionTwo\nX-API-Key: customHeaderSecret\n" +
            "data:image/png;base64,cHJpdmF0ZQ==\nsk-secretValue\nCaused by: failure\nFINAL FRAME"
        val result = redactDiagnosticText(raw)
        for (secret in listOf("alice", "pass@", "plainKey", "arbitraryToken", "localPassword", "sk-secretValue", "sessionOne", "sessionTwo", "customHeaderSecret", "cHJpdmF0ZQ==")) {
            assertFalse(result.contains(secret))
        }
        assertTrue(result.contains("&mode=test"))
        assertTrue(result.contains("Caused by: failure"))
        assertTrue(result.endsWith("FINAL FRAME"))
        assertEquals(result, redactDiagnosticText(result))
    }
}
