package com.ss.kevera_next

import android.content.Context
import android.app.Activity
import android.net.Uri
import android.view.View
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory
import org.json.JSONObject
import org.mozilla.geckoview.AllowOrDeny
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoRuntime
import org.mozilla.geckoview.GeckoRuntimeSettings
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoView
import org.mozilla.geckoview.WebExtension
import java.io.File
import java.util.UUID

/** One real browser realm owns the assistant UI and its child iframes. */
class TavernPlatformViewFactory(private val activity: Activity, private val messenger: BinaryMessenger) :
    PlatformViewFactory(StandardMessageCodec.INSTANCE) {
    override fun create(context: Context, viewId: Int, args: Any?): PlatformView =
        TavernPlatformView(activity, context, viewId, messenger)
}

private class TavernPlatformView(
    private val activity: Activity,
    context: Context,
    viewId: Int,
    messenger: BinaryMessenger,
) : PlatformView, MethodChannel.MethodCallHandler {
    companion object {
        private var runtime: GeckoRuntime? = null
        private var active: TavernPlatformView? = null
        private const val EXTENSION_ID = "tavern-bridge@kevera.local"
    }

    private val appContext = context.applicationContext
    private val view = GeckoView(context)
    private val session = GeckoSession()
    // Content prompts (<select>, confirm, prompt, file input) need a dialog host;
    // GeckoView provides the engine only.
    private val prompts = TavernPromptDelegate(activity)
    private val channel = MethodChannel(messenger, "kevera/tavern/$viewId")
    private var port: WebExtension.Port? = null
    private var hostUri: String? = null
    private var started = false
    private var disposed = false
    private var hostNavigationConsumed = false
    private val flushes = mutableMapOf<String, MethodChannel.Result>()

    init { channel.setMethodCallHandler(this) }

    override fun getView(): View = view

    // The native port requires an object, but GeckoBundle cannot encode mixed arrays.
    private fun encodePayload(payload: JSONObject) = JSONObject().put("json", payload.toString())

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "start" -> start(result)
            "notify" -> {
                try {
                    port?.postMessage(encodePayload(JSONObject(call.arguments as String)))
                    result.success(null)
                } catch (_: Exception) {
                    result.error("tavern_protocol_error", null, null)
                }
            }
            "stopBound" -> {
                port?.postMessage(encodePayload(JSONObject().put("stopBound", true)))
                result.success(null)
            }
            "dismissPrompts" -> {
                prompts.dismissPending()
                result.success(null)
            }
            "flush", "checkpoint", "refresh" -> {
                val current = port
                if (current == null) {
                    result.error("tavern_disconnected", null, null)
                } else {
                    val id = UUID.randomUUID().toString()
                    flushes[id] = result
                    current.postMessage(encodePayload(JSONObject().put("flush", id).put("operation", call.method)))
                    view.postDelayed({
                        flushes.remove(id)?.error("tavern_flush_failed", null, null)
                    }, 10_000)
                }
            }
            else -> result.notImplemented()
        }
    }

    private fun start(result: MethodChannel.Result) {
        if (disposed || started || active != null) {
            result.error("tavern_busy", null, null)
            return
        }
        started = true
        active = this
        try {
            // resource:// supports APK assets but not WebExtension content-script matching.
            // Extract only the bundled host, then grant the bridge to that exact file/session.
            val directory = File(appContext.filesDir, "tavern-host")
            directory.mkdirs()
            for (name in appContext.assets.list("tavern-host").orEmpty()) {
                appContext.assets.open("tavern-host/$name").use { input ->
                    File(directory, name).outputStream().use { output -> input.copyTo(output) }
                }
            }
            hostUri = Uri.fromFile(File(directory, "index.html")).toString()
            val configuration = File(appContext.filesDir, "tavern-gecko.yaml")
            appContext.assets.open("tavern-gecko.yaml").use { input ->
                configuration.outputStream().use { output -> input.copyTo(output) }
            }
            val debug = appContext.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE != 0
            val engine = runtime ?: GeckoRuntime.create(appContext,
                GeckoRuntimeSettings.Builder()
                    .configFilePath(configuration.absolutePath)
                    .remoteDebuggingEnabled(debug)
                    .build()
            ).also { runtime = it }
            session.contentDelegate = object : GeckoSession.ContentDelegate {}
            session.promptDelegate = prompts
            session.navigationDelegate = object : GeckoSession.NavigationDelegate {
                override fun onLoadRequest(
                    session: GeckoSession,
                    request: GeckoSession.NavigationDelegate.LoadRequest,
                ): GeckoResult<AllowOrDeny> {
                    if (request.uri == hostUri && !hostNavigationConsumed) {
                        hostNavigationConsumed = true
                        return GeckoResult.allow()
                    }
                    // A top-level reload would discard queued synchronous variable writes.
                    // The native route owns this realm; iframe navigation remains ordinary web content.
                    if (!disposed) channel.invokeMethod("navigationBlocked", null)
                    return GeckoResult.deny()
                }
            }
            session.open(engine)
            view.setSession(session)
            engine.webExtensionController.ensureBuiltIn(
                "resource://android/assets/tavern-bridge/", EXTENSION_ID,
            ).accept({ extension ->
                if (extension == null) {
                    result.error("tavern_engine_failed", null, null)
                } else if (!disposed) {
                    session.webExtensionController.setMessageDelegate(extension, messages, "kevera")
                    session.loadUri(hostUri!!)
                    result.success(null)
                } else {
                    result.error("tavern_disconnected", null, null)
                }
            }, {
                result.error("tavern_engine_failed", null, null)
            })
        } catch (_: Exception) {
            result.error("tavern_engine_failed", null, null)
        }
    }

    private val messages = object : WebExtension.MessageDelegate {
        override fun onConnect(candidate: WebExtension.Port) {
            val sender = candidate.sender
            if (disposed || port != null || sender.session !== session ||
                !sender.isTopLevel || sender.url != hostUri || sender.webExtension.id != EXTENSION_ID
            ) {
                candidate.disconnect()
                return
            }
            port = candidate
            candidate.setDelegate(object : WebExtension.PortDelegate {
                override fun onPortMessage(payload: Any, source: WebExtension.Port) {
                    if (disposed || source !== port) return
                    val message = try { JSONObject((payload as JSONObject).getString("json")) } catch (_: Exception) {
                        invalidatePort(source, disconnect = true)
                        return
                    }
                    val flushed = message.optString("flushed")
                    if (flushed.isNotEmpty()) {
                        val pending = flushes.remove(flushed) ?: return
                        if (message.has("error")) pending.error("tavern_flush_failed", null, null)
                        else pending.success(null)
                        return
                    }
                    val id = message.optString("id")
                    if (id.isEmpty()) return
                    channel.invokeMethod("request", message.toString(), object : MethodChannel.Result {
                        private fun reply(value: JSONObject) {
                            if (!disposed && port === source) source.postMessage(encodePayload(value.put("id", id)))
                        }
                        override fun success(result: Any?) {
                            try {
                                reply(JSONObject().put("result", JSONObject(result as String)))
                            } catch (_: Exception) {
                                reply(JSONObject().put("error", "tavern_protocol_error"))
                            }
                        }
                        override fun error(code: String, message: String?, details: Any?) {
                            reply(JSONObject().put("error", code).put("message", message))
                        }
                        override fun notImplemented() {
                            reply(JSONObject().put("error", "tavern_unsupported"))
                        }
                    })
                }

                override fun onDisconnect(source: WebExtension.Port) {
                    invalidatePort(source, disconnect = false)
                }
            })
        }
    }

    private fun invalidatePort(source: WebExtension.Port, disconnect: Boolean) {
        if (port !== source) return
        port = null
        failFlushes()
        // GeckoView 155 does not invoke the local PortDelegate when the app
        // calls disconnect(), so the app-owned invalidation must run here.
        if (disconnect) source.disconnect()
        if (!disposed) channel.invokeMethod("disconnected", null)
    }

    private fun failFlushes() {
        val pending = flushes.values.toList()
        flushes.clear()
        pending.forEach { it.error("tavern_disconnected", null, null) }
    }

    override fun dispose() {
        disposed = true
        channel.setMethodCallHandler(null)
        // A prompt left unresolved parks the page, so release it with the view.
        prompts.release()
        failFlushes()
        port?.disconnect()
        port = null
        if (session.isOpen) {
            view.releaseSession()
            session.close()
        }
        if (active === this) active = null
    }
}
