package com.ss.kevera_next

import android.app.Activity
import android.content.Intent
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.UUID

class DocumentPlatformChannel(
    private val activity: Activity,
    messenger: BinaryMessenger
) : MethodChannel.MethodCallHandler {

    private val channel: MethodChannel = MethodChannel(messenger, CHANNEL_NAME)
    private var pendingSaveResult: MethodChannel.Result? = null
    private var pendingSaveSourceFile: File? = null
    private var pendingOpenResult: MethodChannel.Result? = null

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

                try {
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
                    val uri = activity.contentResolver.insert(collection, values)
                    if (uri == null) {
                        result.error("INSERT_FAILED", "Failed to create MediaStore entry", null)
                        return
                    }

                    activity.contentResolver.openOutputStream(uri)?.use { output ->
                        FileInputStream(sourceFile).use { input ->
                            input.copyTo(output)
                        }
                    }

                    values.clear()
                    values.put(android.provider.MediaStore.Images.Media.IS_PENDING, 0)
                    activity.contentResolver.update(uri, values, null, null)

                    result.success(true)
                } catch (e: Exception) {
                    result.error("GALLERY_SAVE_FAILED", "Failed to save image to gallery: ${e.message}", null)
                }
            }
            "openDocument" -> {
                val mimeTypes = call.argument<List<String>>("mimeTypes")

                if (pendingOpenResult != null) {
                    result.error("OPERATION_IN_PROGRESS", "Another open operation is currently in progress", null)
                    return
                }

                pendingOpenResult = result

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
                    try {
                        activity.contentResolver.openOutputStream(data.data!!)?.use { output ->
                            FileInputStream(source).use { input ->
                                input.copyTo(output)
                            }
                        }
                        res.success(true)
                    } catch (e: Exception) {
                        res.error("SAVE_FAILED", "Could not write to destination document: ${e.message}", null)
                    }
                } else {
                    // Cancelled by user
                    res.success(false)
                }
                true
            }
            REQUEST_CODE_OPEN_DOCUMENT -> {
                val res = pendingOpenResult
                pendingOpenResult = null

                if (res == null) return false

                if (resultCode == Activity.RESULT_OK && data?.data != null) {
                    try {
                        val importDir = File(activity.cacheDir, "imports").apply { mkdirs() }
                        val tempFile = File(importDir, "import_${UUID.randomUUID()}.kevera-backup")
                        activity.contentResolver.openInputStream(data.data!!)?.use { input ->
                            FileOutputStream(tempFile).use { output ->
                                input.copyTo(output)
                            }
                        }
                        res.success(tempFile.absolutePath)
                    } catch (e: Exception) {
                        res.error("OPEN_FAILED", "Could not copy source document: ${e.message}", null)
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
