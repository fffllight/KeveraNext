package com.ss.kevera_next

import android.app.Activity
import android.content.Intent
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.util.UUID
import java.util.concurrent.Executors

internal fun copyDocument(
    openInput: () -> InputStream?,
    openOutput: () -> OutputStream?,
    maxBytes: Long? = null
) {
    val input = openInput() ?: throw IOException("Could not open source document")
    input.use {
        val output = openOutput() ?: throw IOException("Could not open destination document")
        output.use {
            val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
            var copied = 0L
            while (true) {
                // Read at most one byte beyond the cap, even for unknown-size providers.
                val size = maxBytes?.let { minOf(buffer.size.toLong(), it - copied + 1).toInt() }
                    ?: buffer.size
                val count = input.read(buffer, 0, size)
                if (count < 0) break
                if (maxBytes != null && count > maxBytes - copied) {
                    throw IOException("Document exceeds size limit")
                }
                output.write(buffer, 0, count)
                copied += count
            }
        }
    }
}

internal fun importCacheFileName(
    displayName: String?,
    uniqueId: String = UUID.randomUUID().toString()
): String {
    val safeName = displayName.orEmpty()
        .replace(Regex("[\\p{Cntrl}/\\\\]"), "_")
        .take(60)
        .ifBlank { "document" }
    return "import_${uniqueId}__$safeName"
}

class DocumentPlatformChannel(
    private val activity: Activity,
    messenger: BinaryMessenger
) : MethodChannel.MethodCallHandler {

    private val channel: MethodChannel = MethodChannel(messenger, CHANNEL_NAME)
    private var pendingSaveResult: MethodChannel.Result? = null
    private var pendingSaveSourceFile: File? = null
    private var pendingOpenResult: MethodChannel.Result? = null
    private var pendingOpenMaxBytes: Long? = null
    private val ioExecutor = Executors.newSingleThreadExecutor()
    private val mainHandler = Handler(Looper.getMainLooper())
    private var ioBusy = false

    private fun runDocumentIo(result: MethodChannel.Result, errorCode: String, operation: () -> Any?) {
        if (ioBusy) {
            result.error("OPERATION_IN_PROGRESS", "Another file operation is in progress", null)
            return
        }
        ioBusy = true
        ioExecutor.execute {
            val outcome = runCatching(operation)
            mainHandler.post {
                ioBusy = false
                outcome.fold(
                    onSuccess = { result.success(it) },
                    onFailure = { result.error(errorCode, it.message, null) }
                )
            }
        }
    }

    init {
        channel.setMethodCallHandler(this)
        instance = this
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "saveDocument" -> {
                val sourcePath = call.argument<String>("sourcePath")
                val suggestedName = call.argument<String>("suggestedName") ?: "document"
                val mimeType = call.argument<String>("mimeType") ?: "*/*"

                if (sourcePath == null) {
                    result.error("INVALID_ARGUMENT", "sourcePath cannot be null", null)
                    return
                }

                val sourceFile = File(sourcePath)
                if (!sourceFile.exists() || !sourceFile.isFile) {
                    result.error("FILE_NOT_FOUND", "Prepared source file does not exist: $sourcePath", null)
                    return
                }

                if (pendingSaveResult != null) {
                    result.error("OPERATION_IN_PROGRESS", "Another save operation is currently in progress", null)
                    return
                }

                pendingSaveSourceFile = sourceFile
                pendingSaveResult = result

                val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                    addCategory(Intent.CATEGORY_OPENABLE)
                    type = mimeType
                    putExtra(Intent.EXTRA_TITLE, suggestedName)
                }

                try {
                    activity.startActivityForResult(intent, REQUEST_CODE_CREATE_DOCUMENT)
                } catch (e: Exception) {
                        DiagnosticJournal.error("DocumentPlatformChannel", "Platform operation failed", e)
                    pendingSaveSourceFile = null
                    pendingSaveResult = null
                    result.error("INTENT_LAUNCH_FAILED", e.message, null)
                }
            }
            "saveImageToGallery" -> {
                val sourcePath = call.argument<String>("sourcePath")
                val filename = call.argument<String>("filename") ?: "image_${System.currentTimeMillis()}.png"
                val mimeType = call.argument<String>("mimeType") ?: "image/png"

                if (sourcePath == null) {
                    result.error("INVALID_ARGUMENT", "sourcePath cannot be null", null)
                    return
                }

                val sourceFile = File(sourcePath)
                if (!sourceFile.exists() || !sourceFile.isFile) {
                    result.error("FILE_NOT_FOUND", "Source file does not exist: $sourcePath", null)
                    return
                }

                runDocumentIo(result, "GALLERY_SAVE_FAILED") {
                    val resolver = activity.contentResolver
                    val values = android.content.ContentValues().apply {
                        put(android.provider.MediaStore.Images.Media.DISPLAY_NAME, filename)
                        put(android.provider.MediaStore.Images.Media.MIME_TYPE, mimeType)
                        put(
                            android.provider.MediaStore.Images.Media.RELATIVE_PATH,
                            android.os.Environment.DIRECTORY_PICTURES + "/Kevera"
                        )
                        put(android.provider.MediaStore.Images.Media.IS_PENDING, 1)
                    }
                    val collection = android.provider.MediaStore.Images.Media.getContentUri(
                        android.provider.MediaStore.VOLUME_EXTERNAL_PRIMARY
                    )
                    val uri = resolver.insert(collection, values)
                        ?: throw IOException("Failed to create MediaStore entry")
                    try {
                        copyDocument(
                            { FileInputStream(sourceFile) },
                            { resolver.openOutputStream(uri) }
                        )
                        values.clear()
                        values.put(android.provider.MediaStore.Images.Media.IS_PENDING, 0)
                        if (resolver.update(uri, values, null, null) != 1) {
                            throw IOException("Failed to publish MediaStore entry")
                        }
                    } catch (error: Exception) {
                        DiagnosticJournal.error("DocumentPlatformChannel", "Platform operation failed", error)
                        try {
                            resolver.delete(uri, null, null)
                        } catch (cleanupError: Exception) {
                        DiagnosticJournal.error("DocumentPlatformChannel", "Platform operation failed", cleanupError)
                            error.addSuppressed(cleanupError)
                        }
                        throw error
                    }
                    true
                }
            }
            "openDocument" -> {
                val mimeTypes = call.argument<List<String>>("mimeTypes")
                val maxBytes = call.argument<Number>("maxBytes")?.toLong()
                if (maxBytes != null && (maxBytes <= 0 || maxBytes == Long.MAX_VALUE)) {
                    result.error("INVALID_ARGUMENT", "maxBytes must be a positive bounded integer", null)
                    return
                }

                if (pendingOpenResult != null) {
                    result.error("OPERATION_IN_PROGRESS", "Another open operation is currently in progress", null)
                    return
                }

                pendingOpenResult = result
                pendingOpenMaxBytes = maxBytes

                val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                    addCategory(Intent.CATEGORY_OPENABLE)
                    type = "*/*"
                    if (!mimeTypes.isNullOrEmpty()) {
                        putExtra(Intent.EXTRA_MIME_TYPES, mimeTypes.toTypedArray())
                    }
                }

                try {
                    activity.startActivityForResult(intent, REQUEST_CODE_OPEN_DOCUMENT)
                } catch (e: Exception) {
                        DiagnosticJournal.error("DocumentPlatformChannel", "Platform operation failed", e)
                    pendingOpenResult = null
                    result.error("INTENT_LAUNCH_FAILED", e.message, null)
                }
            }
            else -> result.notImplemented()
        }
    }

    fun handleActivityResult(requestCode: Int, resultCode: Int, data: Intent?): Boolean {
        return when (requestCode) {
            REQUEST_CODE_CREATE_DOCUMENT -> {
                val res = pendingSaveResult
                val source = pendingSaveSourceFile
                pendingSaveResult = null
                pendingSaveSourceFile = null

                if (res == null) return false

                if (resultCode == Activity.RESULT_OK && data?.data != null && source != null) {
                    val uri = data.data!!
                    runDocumentIo(res, "SAVE_FAILED") {
                        copyDocument(
                            { FileInputStream(source) },
                            { activity.contentResolver.openOutputStream(uri) }
                        )
                        true
                    }
                } else {
                    // Cancelled by user
                    res.success(false)
                }
                true
            }
            REQUEST_CODE_OPEN_DOCUMENT -> {
                val res = pendingOpenResult
                val maxBytes = pendingOpenMaxBytes
                pendingOpenResult = null
                pendingOpenMaxBytes = null

                if (res == null) return false

                if (resultCode == Activity.RESULT_OK && data?.data != null) {
                    val uri = data.data!!
                    runDocumentIo(res, "OPEN_FAILED") {
                        val importDir = File(activity.cacheDir, "imports").apply { mkdirs() }
                        val displayName = runCatching { activity.contentResolver.query(
                            uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null
                        )?.use { cursor ->
                            if (cursor.moveToFirst()) cursor.getString(0) else null
                        } }.getOrNull()
                        val tempFile = File(importDir, importCacheFileName(displayName))
                        try {
                            copyDocument(
                                { activity.contentResolver.openInputStream(uri) },
                                { FileOutputStream(tempFile) },
                                maxBytes
                            )
                            tempFile.absolutePath
                        } catch (error: Exception) {
                        DiagnosticJournal.error("DocumentPlatformChannel", "Platform operation failed", error)
                            tempFile.delete()
                            throw error
                        }
                    }
                } else {
                    // Cancelled by user
                    res.success(null)
                }
                true
            }
            else -> false
        }
    }

    fun cleanUp() {
        channel.setMethodCallHandler(null)
        pendingSaveResult?.error("CHANNEL_CLOSED", "Document picker was closed", null)
        pendingSaveResult = null
        pendingSaveSourceFile = null
        pendingOpenResult?.error("CHANNEL_CLOSED", "Document picker was closed", null)
        pendingOpenResult = null
        // Finish accepted copies so callers can release their prepared source files.
        ioExecutor.shutdown()
        if (instance === this) {
            instance = null
        }
    }

    companion object {
        const val CHANNEL_NAME = "kevera/platform/document"
        const val REQUEST_CODE_CREATE_DOCUMENT = 20201
        const val REQUEST_CODE_OPEN_DOCUMENT = 20202

        @Volatile
        var instance: DocumentPlatformChannel? = null
    }
}
