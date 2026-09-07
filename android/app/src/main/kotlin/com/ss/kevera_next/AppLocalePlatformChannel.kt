package com.ss.kevera_next

import android.app.Activity
import android.app.LocaleManager
import android.content.Context
import android.os.Build
import android.os.LocaleList
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

class AppLocalePlatformChannel(
    private val activity: Activity,
    messenger: BinaryMessenger
) : MethodChannel.MethodCallHandler {

    private val channel = MethodChannel(messenger, CHANNEL_NAME)

    init {
        channel.setMethodCallHandler(this)
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (call.method != "setLocale") {
            result.notImplemented()
            return
        }

        val locale = call.argument<String>("locale")
        val languageTags = when (locale) {
            "zh_Hans" -> "zh-Hans-CN"
            "en" -> "en"
            "system" -> ""
            else -> {
                result.error("INVALID_LOCALE", "Unsupported locale code", null)
                return
            }
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val manager = activity.getSystemService(Context.LOCALE_SERVICE) as LocaleManager
            val locales = LocaleList.forLanguageTags(languageTags)
            if (manager.applicationLocales != locales) {
                manager.applicationLocales = locales
            }
        }
        result.success(null)
    }

    fun cleanUp() {
        channel.setMethodCallHandler(null)
    }

    companion object {
        const val CHANNEL_NAME = "kevera/platform/app_locale"
    }
}
