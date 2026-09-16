package com.ss.kevera_next

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

class ExternalLinkPlatformChannel(
    private val activity: Activity,
    messenger: BinaryMessenger
) : MethodChannel.MethodCallHandler {

    private val channel = MethodChannel(messenger, "kevera/platform/external_link")

    init {
        channel.setMethodCallHandler(this)
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (call.method != "openHttpsUrl") {
            result.notImplemented()
            return
        }
        val url = (call.arguments as? Map<*, *>)?.get("url") as? String
        val uri = url?.let(Uri::parse)
        if (uri == null || uri.scheme != "https" || uri.host.isNullOrBlank()) {
            result.error("INVALID_URL", null, null)
            return
        }
        try {
            activity.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE))
            result.success(null)
        } catch (_: ActivityNotFoundException) {
            result.error("LINK_OPEN_FAILED", null, null)
        } catch (_: SecurityException) {
            result.error("LINK_OPEN_FAILED", null, null)
        }
    }

    fun cleanUp() {
        channel.setMethodCallHandler(null)
    }
}
