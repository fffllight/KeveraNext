package com.ss.kevera_next

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

class GenerationPlatformChannel(
    private val activity: Activity,
    messenger: BinaryMessenger
) : MethodChannel.MethodCallHandler {

    private val channel: MethodChannel = MethodChannel(messenger, CHANNEL_NAME)
    private val mainHandler = Handler(Looper.getMainLooper())
    private var pendingPermissionResult: MethodChannel.Result? = null

    init {
        channel.setMethodCallHandler(this)
        instance = this
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "updatePresentation" -> {
                val map = call.arguments as? Map<*, *>
                val payload = GenerationPresentationPayload.fromMap(map)
                if (payload != null) {
                    val intent = Intent(activity, GenerationForegroundService::class.java).apply {
                        action = GenerationForegroundService.ACTION_UPDATE
                        putExtras(payload.toBundle())
                    }
                    try {
                        ContextCompat.startForegroundService(activity, intent)
                        result.success(null)
                    } catch (e: Exception) {
                        DiagnosticJournal.error("GenerationPlatformChannel", "Platform operation failed", e)
                        result.error("SERVICE_START_FAILED", e.message, null)
                    }
                } else {
                    result.error("INVALID_PAYLOAD", "Could not parse presentation payload", null)
                }
            }
            "clearPresentation" -> {
                val map = call.arguments as? Map<*, *>
                val generationId = map?.get("generationId") as? String
                val intent = Intent(activity, GenerationForegroundService::class.java).apply {
                    action = GenerationForegroundService.ACTION_STOP
                    if (generationId != null) {
                        putExtra(GenerationForegroundService.EXTRA_GENERATION_ID, generationId)
                    }
                }
                try {
                    activity.startService(intent)
                    result.success(null)
                } catch (e: Exception) {
                        DiagnosticJournal.error("GenerationPlatformChannel", "Platform operation failed", e)
                    result.error("SERVICE_STOP_FAILED", e.message, null)
                }
            }
            "requestNotificationPermission" -> {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    val granted = ContextCompat.checkSelfPermission(
                        activity,
                        Manifest.permission.POST_NOTIFICATIONS
                    ) == PackageManager.PERMISSION_GRANTED

                    if (granted) {
                        result.success(true)
                    } else {
                        if (pendingPermissionResult != null) {
                            result.error("OPERATION_IN_PROGRESS", "A permission request is already in progress", null)
                            return
                        }
                        pendingPermissionResult = result
                        ActivityCompat.requestPermissions(
                            activity,
                            arrayOf(Manifest.permission.POST_NOTIFICATIONS),
                            REQUEST_CODE_POST_NOTIFICATIONS
                        )
                    }
                } else {
                    result.success(true)
                }
            }
            else -> result.notImplemented()
        }
    }

    fun dispatchCancel(generationId: String) {
        mainHandler.post {
            channel.invokeMethod(
                "cancelGeneration",
                mapOf("generationId" to generationId)
            )
        }
    }

    fun handleRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ): Boolean {
        if (requestCode == REQUEST_CODE_POST_NOTIFICATIONS) {
            val granted = grantResults.isNotEmpty() &&
                grantResults[0] == PackageManager.PERMISSION_GRANTED
            pendingPermissionResult?.success(granted)
            pendingPermissionResult = null
            return true
        }
        return false
    }

    fun cleanUp() {
        channel.setMethodCallHandler(null)
        mainHandler.removeCallbacksAndMessages(null)
        pendingPermissionResult?.error("CHANNEL_CLOSED", "Permission request was closed", null)
        pendingPermissionResult = null
        if (instance === this) {
            instance = null
        }
    }

    companion object {
        const val CHANNEL_NAME = "kevera/platform/generation_presentation"
        const val REQUEST_CODE_POST_NOTIFICATIONS = 10101

        @Volatile
        var instance: GenerationPlatformChannel? = null
    }
}
