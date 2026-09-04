package com.ss.kevera_next

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertThrows
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import org.junit.Test

class DocumentPlatformChannelTest {

    @Test
    fun testChannelConstants() {
        assertEquals("kevera/platform/document", DocumentPlatformChannel.CHANNEL_NAME)
        assertEquals(20201, DocumentPlatformChannel.REQUEST_CODE_CREATE_DOCUMENT)
        assertEquals(20202, DocumentPlatformChannel.REQUEST_CODE_OPEN_DOCUMENT)
    }

    @Test
    fun copiesBytesAndClosesBothStreams() {
        val bytes = byteArrayOf(0, 1, 2, -1)
        var inputClosed = false
        var outputClosed = false
        val input = object : ByteArrayInputStream(bytes) {
            override fun close() { inputClosed = true; super.close() }
        }
        val output = object : ByteArrayOutputStream() {
            override fun close() { outputClosed = true; super.close() }
        }
        copyDocument({ input }, { output })
        assertArrayEquals(bytes, output.toByteArray())
        assertTrue(inputClosed)
        assertTrue(outputClosed)
    }

    @Test
    fun nullStreamsAreFailures() {
        assertThrows(IOException::class.java) {
            copyDocument({ null }, { ByteArrayOutputStream() })
        }
        var inputClosed = false
        val input = object : ByteArrayInputStream(byteArrayOf(1)) {
            override fun close() { inputClosed = true; super.close() }
        }
        assertThrows(IOException::class.java) { copyDocument({ input }, { null }) }
        assertTrue(inputClosed)
    }

    @Test
    fun failedCopyClosesStreams() {
        var inputClosed = false
        var outputClosed = false
        val input = object : java.io.InputStream() {
            override fun read(): Int = throw IOException("read failed")
            override fun close() { inputClosed = true }
        }
        val output = object : ByteArrayOutputStream() {
            override fun close() { outputClosed = true; super.close() }
        }
        assertThrows(IOException::class.java) { copyDocument({ input }, { output }) }
        assertTrue(inputClosed)
        assertTrue(outputClosed)
    }
}
