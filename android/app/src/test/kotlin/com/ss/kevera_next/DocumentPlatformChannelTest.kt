package com.ss.kevera_next

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DocumentPlatformChannelTest {

    @Test
    fun testChannelConstants() {
        assertEquals("kevera/platform/document", DocumentPlatformChannel.CHANNEL_NAME)
        assertEquals(20201, DocumentPlatformChannel.REQUEST_CODE_CREATE_DOCUMENT)
        assertEquals(20202, DocumentPlatformChannel.REQUEST_CODE_OPEN_DOCUMENT)
    }
}
