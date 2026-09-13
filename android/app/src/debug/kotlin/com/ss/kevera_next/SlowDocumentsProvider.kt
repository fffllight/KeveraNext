package com.ss.kevera_next

import android.database.Cursor
import android.database.MatrixCursor
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract.Document
import android.provider.DocumentsContract.Root
import android.provider.DocumentsProvider
import java.io.FileNotFoundException

/** Debug-only fixture whose cooperative stream keeps file-prompt cancellation reproducible. */
class SlowDocumentsProvider : DocumentsProvider() {

    override fun onCreate(): Boolean = true

    override fun queryRoots(projection: Array<out String>?): Cursor =
        MatrixCursor(projection ?: ROOT_COLUMNS).apply {
            newRow()
                .add(Root.COLUMN_ROOT_ID, ROOT_ID)
                .add(Root.COLUMN_DOCUMENT_ID, ROOT_DOCUMENT_ID)
                .add(Root.COLUMN_TITLE, context?.getString(R.string.slow_documents_provider_label))
                .add(Root.COLUMN_FLAGS, Root.FLAG_LOCAL_ONLY)
                .add(Root.COLUMN_MIME_TYPES, MIME_TYPE)
                .add(Root.COLUMN_AVAILABLE_BYTES, FILE_SIZE)
        }

    override fun queryDocument(documentId: String, projection: Array<out String>?): Cursor =
        MatrixCursor(projection ?: DOCUMENT_COLUMNS).apply {
            addDocument(this, documentId)
        }

    override fun queryChildDocuments(
        parentDocumentId: String,
        projection: Array<out String>?,
        sortOrder: String?,
    ): Cursor = MatrixCursor(projection ?: DOCUMENT_COLUMNS).apply {
        if (parentDocumentId == ROOT_DOCUMENT_ID) {
            addDocument(this, FILE_DOCUMENT_ID)
            addDocument(this, FAIL_DOCUMENT_ID)
        }
    }

    override fun openDocument(
        documentId: String,
        mode: String,
        signal: CancellationSignal?,
    ): ParcelFileDescriptor {
        if (documentId != FILE_DOCUMENT_ID && documentId != FAIL_DOCUMENT_ID || mode != "r") {
            throw FileNotFoundException(documentId)
        }
        val pipe = ParcelFileDescriptor.createReliablePipe()
        if (documentId == FAIL_DOCUMENT_ID) {
            pipe[1].closeWithError("controlled fixture read failure")
            return pipe[0]
        }
        val writer = Thread({
            try {
                ParcelFileDescriptor.AutoCloseOutputStream(pipe[1]).use { output ->
                    val buffer = ByteArray(CHUNK_SIZE) { 0x5a }
                    var remaining = FILE_SIZE
                    while (remaining > 0 && signal?.isCanceled != true) {
                        val count = minOf(buffer.size.toLong(), remaining).toInt()
                        output.write(buffer, 0, count)
                        remaining -= count
                        Thread.sleep(CHUNK_DELAY_MILLIS)
                    }
                }
            } catch (_: Exception) {
                // Closing or cancelling the reader is the expected end of a cancelled fixture stream.
            }
        }, "slow-documents-provider")
        signal?.setOnCancelListener {
            writer.interrupt()
            pipe[1].close()
        }
        writer.start()
        return pipe[0]
    }

    private fun addDocument(cursor: MatrixCursor, documentId: String) {
        val isRoot = documentId == ROOT_DOCUMENT_ID
        if (!isRoot && documentId != FILE_DOCUMENT_ID && documentId != FAIL_DOCUMENT_ID) {
            throw FileNotFoundException(documentId)
        }
        val isFailure = documentId == FAIL_DOCUMENT_ID
        cursor.newRow()
            .add(Document.COLUMN_DOCUMENT_ID, documentId)
            .add(
                Document.COLUMN_DISPLAY_NAME,
                when {
                    isRoot -> ROOT_TITLE
                    isFailure -> FAIL_FILE_NAME
                    else -> FILE_NAME
                },
            )
            .add(Document.COLUMN_MIME_TYPE, if (isRoot) Document.MIME_TYPE_DIR else MIME_TYPE)
            .add(Document.COLUMN_FLAGS, 0)
            .add(Document.COLUMN_SIZE, if (isRoot) null else if (isFailure) 0 else FILE_SIZE)
    }

    private companion object {
        const val ROOT_ID = "slow-fixture"
        const val ROOT_DOCUMENT_ID = "root"
        const val FILE_DOCUMENT_ID = "slow-file"
        const val FAIL_DOCUMENT_ID = "failing-file"
        const val ROOT_TITLE = "Slow file fixture"
        const val FILE_NAME = "KEVERA_CONTROLLED_SLOW_32M.bin"
        const val FAIL_FILE_NAME = "KEVERA_CONTROLLED_READ_FAILURE.bin"
        const val MIME_TYPE = "application/octet-stream"
        const val FILE_SIZE = 32L * 1024L * 1024L
        const val CHUNK_SIZE = 16 * 1024
        const val CHUNK_DELAY_MILLIS = 10L

        val ROOT_COLUMNS = arrayOf(
            Root.COLUMN_ROOT_ID,
            Root.COLUMN_DOCUMENT_ID,
            Root.COLUMN_TITLE,
            Root.COLUMN_FLAGS,
            Root.COLUMN_MIME_TYPES,
            Root.COLUMN_AVAILABLE_BYTES,
        )
        val DOCUMENT_COLUMNS = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_FLAGS,
            Document.COLUMN_SIZE,
        )
    }
}
