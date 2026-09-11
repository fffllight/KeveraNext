package com.ss.kevera_next

import android.app.Activity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class TavernPromptDelegateTest {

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
}
