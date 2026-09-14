package com.ss.kevera_next

import android.content.Context
import android.widget.Toast
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

class ToastPlatformChannel(
    context: Context,
    messenger: BinaryMessenger
) : MethodChannel.MethodCallHandler {

    private val applicationContext = context.applicationContext
    // The default channel task queue dispatches calls on the Android main thread.
    private val channel = MethodChannel(messenger, "kevera/platform/toast")

    init {
        channel.setMethodCallHandler(this)
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (call.method != "show") {
            result.notImplemented()
            return
        }
        val arguments = call.arguments as? Map<*, *>
        val message = arguments?.get("message") as? String
        val duration = when (arguments?.get("duration")) {
            "short" -> Toast.LENGTH_SHORT
            "long" -> Toast.LENGTH_LONG
            else -> null
        }
        if (message == null || message.isBlank() || duration == null) {
            result.error("INVALID_TOAST", "Invalid toast arguments", null)
            return
        }
        try {
            Toast.makeText(applicationContext, message, duration).show()
            result.success(null)
        } catch (_: RuntimeException) {
            result.error("TOAST_FAILED", "System toast could not be submitted", null)
        }
    }

    fun cleanUp() {
        channel.setMethodCallHandler(null)
    }
}
