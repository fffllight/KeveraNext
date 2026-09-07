package com.ss.kevera_next

import android.app.ActivityManager
import android.app.Application
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMethodCodec
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.UUID

// A recovery journal for errors that occur before Flutter/Rust can accept them.
// Rust imports committed files by ID and deletes them only after durable storage.
object DiagnosticJournal {
    private lateinit var directory: File
    private lateinit var exports: File
    @Volatile private var lastFailure: String? = null
    private lateinit var preferences: android.content.SharedPreferences
    private var channel: MethodChannel? = null
    private val mainHandler by lazy { Handler(Looper.getMainLooper()) }
    @Volatile private var enabled = true

    fun initialize(context: Context) {
        directory = File(context.noBackupFilesDir, "diagnostics")
        exports = File(context.cacheDir, "diagnostics_exports")
        preferences = context.getSharedPreferences("native_diagnostics", Context.MODE_PRIVATE)
        enabled = preferences.getBoolean("enabled", true)
        directory.mkdirs()
        val original = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            DiagnosticJournal.error("Android uncaught: ${thread.name}", "Uncaught exception", error)
            original?.uncaughtException(thread, error)
        }
        recoverProcessExits(context)
    }

    fun bind(messenger: BinaryMessenger) {
        channel = MethodChannel(messenger, "kevera/platform/diagnostics", StandardMethodCodec.INSTANCE, messenger.makeBackgroundTaskQueue()).also { current ->
            current.setMethodCallHandler { call, result ->
                try {
                    when (call.method) {
                        "directory" -> result.success(directory.absolutePath)
                        "status" -> result.success(lastFailure)
                        "prepareExport" -> result.success(prepareExport().absolutePath)
                        "cleanupExport" -> {
                            val path = File(call.argument<String>("path") ?: "")
                            require(path.canonicalFile.parentFile == exports.canonicalFile && path.extension == "jsonl")
                            check(!path.exists() || path.delete())
                            result.success(null)
                        }
                        "clear" -> {
                            synchronized(this) {
                                checkNotNull(directory.listFiles()).filter { it.extension == "json" }.forEach { check(!it.exists() || it.delete()) }
                            }
                            result.success(null)
                        }
                        "record" -> {
                            write("error", call.argument<String>("source") ?: "Dart", call.argument<String>("message") ?: "")
                            result.success(null)
                        }
                        "configure" -> {
                            val nextEnabled = call.argument<Boolean>("enabled") ?: true
                            check(preferences.edit()
                                .putBoolean("enabled", nextEnabled)
                                .putInt("retention_days", call.argument<Int>("retentionDays") ?: 7)
                                .putInt("max_total_size_mb", call.argument<Int>("maxTotalSizeMb") ?: 50)
                                .commit()) { "Could not persist native diagnostic settings" }
                            enabled = nextEnabled
                            synchronized(this) {
                                cleanup()
                            }
                            result.success(null)
                        }
                        else -> result.notImplemented()
                    }
                } catch (error: Exception) {
                    lastFailure = "A native diagnostic operation failed. Check available storage."
                    result.error("DIAGNOSTICS_FAILED", "Could not persist native diagnostics", null)
                }
            }
        }
    }

    fun unbind() {
        channel?.setMethodCallHandler(null)
        channel = null
    }

    fun error(source: String, message: String, error: Throwable? = null, level: String = "error") {
        val details = if (error == null) message else "$message\n${error.stackTraceToString()}"
        try {
            write(level, source, details)
        } catch (_: Exception) {
            // Do not log raw exception text here: it may include credentials.
            lastFailure = "Some Android diagnostics could not be saved. Check available storage."
            Log.e("KeveraDiagnostics", "Could not persist native diagnostic record")
        }
    }

    @Synchronized
    private fun write(level: String, source: String, message: String, timestamp: Long = System.currentTimeMillis(), id: String = UUID.randomUUID().toString()) {
        if (!enabled || !::directory.isInitialized) return
        val details = redactDiagnosticText(message)
        val record = JSONObject()
            .put("id", id)
            .put("category", "application")
            .put("timestamp_ms", timestamp)
            .put("level", level)
            .put("title", redactDiagnosticText(source))
            .put("summary", details.lineSequence().firstOrNull().orEmpty().take(4096))
            .put("details", details)
        commitDiagnosticRecord(directory, id, record.toString().toByteArray(Charsets.UTF_8))
        cleanup()
        mainHandler.post { channel?.invokeMethod("pending", null) }
    }

    private fun cleanup() {
        val retention = preferences.getInt("retention_days", 7)
        val limit = preferences.getInt("max_total_size_mb", 50).toLong() * 1024 * 1024
        val files = directory.listFiles()?.filter { it.extension == "json" }?.sortedBy { it.lastModified() }.orEmpty()
        var size = files.sumOf { it.length() }
        val cutoff = System.currentTimeMillis() - retention.toLong() * 86400000
        for (file in files) {
            if ((retention > 0 && file.lastModified() < cutoff) || (limit > 0 && size > limit)) {
                val bytes = file.length()
                if (file.delete()) size -= bytes
            }
        }
    }

    private fun recoverProcessExits(context: Context) {
        try {
            val manager = context.getSystemService(ActivityManager::class.java)
            val since = preferences.getLong("last_exit_timestamp", 0)
            val exits = manager.getHistoricalProcessExitReasons(context.packageName, 0, 0)
            for (exit in exits.filter { it.timestamp > since }.sortedBy { it.timestamp }) {
                if (exit.reason in setOf(ApplicationExitInfo.REASON_CRASH, ApplicationExitInfo.REASON_CRASH_NATIVE, ApplicationExitInfo.REASON_ANR, ApplicationExitInfo.REASON_LOW_MEMORY)) {
                    val trace = if (exit.reason == ApplicationExitInfo.REASON_ANR) {
                        exit.traceInputStream?.bufferedReader()?.use { it.readText() }.orEmpty()
                    } else ""
                    write("error", "Android process exit", "reason=${exit.reason}, status=${exit.status}, pid=${exit.pid}\n${exit.description.orEmpty()}\n$trace", exit.timestamp, UUID.nameUUIDFromBytes("exit:${exit.pid}:${exit.timestamp}:${exit.reason}".toByteArray()).toString())
                }
                check(preferences.edit().putLong("last_exit_timestamp", exit.timestamp).commit())
            }
        } catch (error: Exception) {
            lastFailure = "Previous Android process diagnostics could not be fully recovered."
            DiagnosticJournal.error("Android exit recovery", "Could not recover previous process diagnostics", error)
        }
    }

    @Synchronized
    private fun prepareExport(): File {
        check(exports.isDirectory || exports.mkdirs())
        val output = File(exports, "startup_${UUID.randomUUID()}.jsonl")
        try {
            FileOutputStream(output).use { stream ->
                checkNotNull(directory.listFiles()).filter { it.extension == "json" }.sortedBy { it.lastModified() }.forEach { file ->
                    file.inputStream().use { it.copyTo(stream) }
                    stream.write('\n'.code)
                }
                stream.fd.sync()
            }
            return output
        } catch (error: Exception) {
            output.delete()
            throw error
        }
    }
}

class KeveraApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        DiagnosticJournal.initialize(this)
    }
}

internal fun commitDiagnosticRecord(directory: File, id: String, bytes: ByteArray) {
    require(UUID.fromString(id).toString() == id)
    check(directory.isDirectory || directory.mkdirs())
    val pending = File(directory, "$id.pending")
    try {
        FileOutputStream(pending).use { output -> output.write(bytes); output.fd.sync() }
        check(pending.renameTo(File(directory, "$id.json"))) { "Could not commit diagnostic record" }
    } finally {
        pending.delete()
    }
}

internal fun redactDiagnosticText(input: String): String {
    var text = input.replace(Regex("(?i)(https?://)[^/\\s@]+@"), "$1")
    text = text.replace(Regex("(?i)([?&](?:key|api_key|apikey|access_token|token|sig|signature|password|x-amz-signature|x-amz-credential)=)[^&\\s#\\\"']+"), "$1<redacted>")
    text = text.replace(Regex("(?:sk-ant-|sk-|AIza|xai-|gsk_|hf_|AKIA)[A-Za-z0-9_-]*"), "<redacted>")
    text = text.replace(Regex("(?i)\\b(Bearer|Basic)\\s+[A-Za-z0-9._~+/=-]+"), "$1 <redacted>")
    text = text.replace(Regex("(?i)(\\b(?:authorization|cookie|set[-_]cookie|(?:x[-_])?api[-_]?key|access[-_]token|refresh[-_]token|password|secret|token|[a-z0-9_-]+[-_](?:token|secret))[\\\"']?\\s*[:=]\\s*)(\\\"[^\\\"]*\\\"|'[^']*'|[^\\s,;}&<>]+)")) { match ->
        val value = match.groupValues[2]
        val replacement = if (value.startsWith("\"")) "\"<redacted>\"" else if (value.startsWith("'")) "'<redacted>'" else "<redacted>"
        match.groupValues[1] + replacement
    }
    text = text.replace(Regex("(?im)^([ \\t]*(?:cookie|set-cookie)[ \\t]*:[ \\t]*)[^\\r\\n]*"), "$1<redacted>")
    text = text.replace(Regex("(?i)(data:[^;,\\s]+;base64,)[a-z0-9+/=]+"), "$1<binary omitted>")
    return text
}
