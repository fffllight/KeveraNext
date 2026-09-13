package com.ss.kevera_next

import android.app.Activity
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.InterruptedIOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TavernPromptDelegateTest {

    @Test
    fun outputStreamOpenFailureClosesInput() {
        val input = TrackingInputStream(byteArrayOf(1))

        val failure = runCatching {
            copyPromptDocument(input, ::openFailingOutput, { false })
        }.exceptionOrNull()

        assertTrue(failure is IOException)
        assertTrue("input remained open after output creation failed", input.closed)
    }

    @Test
    fun normalCopyClosesBothStreamsAndPreservesContent() {
        val bytes = ByteArray(DEFAULT_BUFFER_SIZE + 17) { index -> (index % 251).toByte() }
        val input = TrackingInputStream(bytes)
        val output = TrackingOutputStream()

        copyPromptDocument(input, { output }, { false })

        assertTrue(input.closed)
        assertTrue(output.closed)
        assertTrue(bytes.contentEquals(output.toByteArray()))
    }

    @Test
    fun controlledSlowCopyStopsWithoutWritingAfterPromptRelease() {
        val readStarted = CountDownLatch(1)
        val allowRead = CountDownLatch(1)
        val finished = CountDownLatch(1)
        val cancelled = AtomicBoolean(false)
        val failure = AtomicReference<Throwable?>()
        val input = BlockingInputStream(readStarted, allowRead)
        val output = TrackingOutputStream()
        val executor = Executors.newSingleThreadExecutor()
        executor.execute {
            try {
                copyPromptDocument(
                    input,
                    { output },
                    cancelled::get,
                )
            } catch (error: Throwable) {
                failure.set(error)
            } finally {
                finished.countDown()
            }
        }

        try {
            assertTrue("copy did not start", readStarted.await(2, TimeUnit.SECONDS))
            cancelled.set(true)
            allowRead.countDown()
            assertTrue("copy did not stop", finished.await(2, TimeUnit.SECONDS))
            assertTrue(failure.get() is InterruptedIOException)
            assertEquals(0, output.size())
            assertTrue(input.closed)
            assertTrue(output.closed)
        } finally {
            allowRead.countDown()
            executor.shutdownNow()
        }
    }

    @Test
    fun filePromptRequestCodeDoesNotCollideWithTheDocumentChannel() {
        assertEquals(20203, TavernPromptDelegate.REQUEST_CODE_FILES)
        assertFalse(
            TavernPromptDelegate.REQUEST_CODE_FILES == DocumentPlatformChannel.REQUEST_CODE_CREATE_DOCUMENT ||
                TavernPromptDelegate.REQUEST_CODE_FILES == DocumentPlatformChannel.REQUEST_CODE_OPEN_DOCUMENT
        )
    }

    @Test
    fun anotherChannelsResultIsNotClaimed() {
        // Forwarding order in MainActivity relies on this staying false, or the
        // backup importer would lose its own document.
        assertFalse(
            TavernPromptDelegate.handleActivityResult(
                DocumentPlatformChannel.REQUEST_CODE_OPEN_DOCUMENT,
                Activity.RESULT_OK,
                null
            )
        )
        assertFalse(TavernPromptDelegate.handleActivityResult(0, Activity.RESULT_OK, null))
    }

    private class BlockingInputStream(
        private val readStarted: CountDownLatch,
        private val allowRead: CountDownLatch,
    ) : InputStream() {
        private var delivered = false
        var closed = false
            private set

        override fun read(): Int {
            val oneByte = ByteArray(1)
            return if (read(oneByte, 0, 1) < 0) -1 else oneByte[0].toInt()
        }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
            readStarted.countDown()
            if (!allowRead.await(2, TimeUnit.SECONDS)) {
                throw IOException("test read was not released")
            }
            if (delivered) return -1
            delivered = true
            buffer[offset] = 1
            return 1
        }

        override fun close() {
            closed = true
        }
    }

    private class TrackingInputStream(private val bytes: ByteArray) : InputStream() {
        private var index = 0
        var closed = false
            private set

        override fun read(): Int = if (index < bytes.size) bytes[index++].toInt() and 0xff else -1

        override fun close() {
            closed = true
        }
    }

    private class TrackingOutputStream : ByteArrayOutputStream() {
        var closed = false
            private set

        override fun close() {
            closed = true
            super.close()
        }
    }

    private fun openFailingOutput(): ByteArrayOutputStream =
        throw IOException("output open failed")
}
