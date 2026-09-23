package com.ss.kevera_next

import android.content.Context
import android.app.Activity
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.View
import android.widget.FrameLayout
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
import java.util.concurrent.Executors
import java.util.concurrent.Future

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
        private var engineLinkageFailure: LinkageError? = null
        private var active: TavernPlatformView? = null
        private val assetWorker = Executors.newSingleThreadExecutor()
        private const val EXTENSION_ID = "tavern-bridge@kevera.local"
    }

    private val appContext = context.applicationContext
    private val view = FrameLayout(context)
    private var geckoView: GeckoView? = null
    private var session: GeckoSession? = null
    private var startupFailure: Throwable? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private var preparation: Future<*>? = null
    // Content prompts (<select>, confirm, prompt, file input) need a dialog host;
    // GeckoView provides the engine only.
    private val prompts = TavernPromptDelegate(activity)
    private val channel = MethodChannel(messenger, "kevera/tavern/$viewId")
    private var port: WebExtension.Port? = null
    private var hostUri: String? = null
    private var started = false
    private var pendingStart: MethodChannel.Result? = null
    private var disposed = false
    private var hostNavigationConsumed = false
    private val flushes = mutableMapOf<String, MethodChannel.Result>()

    init { channel.setMethodCallHandler(this) }

    override fun getView(): View = view

    // The native port requires an object, but GeckoBundle cannot encode mixed arrays.
    private fun encodePayload(payload: JSONObject) = JSONObject().put("json", payload.toString())

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (call.method != "start" && call.method != "dismissPrompts" && startupFailure != null) {
            result.error("tavern_engine_failed", null, null)
            return
        }
        when (call.method) {
            "start" -> start(result)
            "notify" -> {
                try {
                    val current = port
                    if (current == null) {
                        result.error("tavern_disconnected", null, null)
                        return
                    }
                    current.postMessage(encodePayload(JSONObject(call.arguments as String)))
                    result.success(null)
                } catch (_: Exception) {
                    result.error("tavern_protocol_error", null, null)
                }
            }
            "stopBound" -> {
                val current = port
                if (current == null) {
                    result.error("tavern_disconnected", null, null)
                    return
                }
                current.postMessage(encodePayload(JSONObject().put("stopBound", true)))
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
                    try {
                        current.postMessage(encodePayload(JSONObject().put("flush", id).put("operation", call.method)))
                    } catch (_: RuntimeException) {
                        flushes.remove(id)
                        result.error("tavern_flush_failed", null, null)
                        return
                    }
                    mainHandler.postDelayed({
                        flushes.remove(id)?.error("tavern_flush_failed", null, null)
                    }, 10_000)
                }
            }
            else -> result.notImplemented()
        }
    }

    private fun start(result: MethodChannel.Result) {
        engineLinkageFailure?.let {
            Log.e("TavernPlatformView", "Engine unavailable after linkage failure", it)
            result.error("tavern_engine_failed", null, null)
            return
        }
        if (disposed || started || active != null) {
            result.error("tavern_busy", null, null)
            return
        }
        startupFailure = null
        pendingStart = result
        started = true
        active = this
        try {
            preparation = assetWorker.submit {
                try {
                    val manifest = appContext.assets.open("tavern-assets.manifest").bufferedReader().use { it.readText() }
                    val directory = TavernAssets.prepare(File(appContext.filesDir, "tavern-bundles"), manifest) {
                        appContext.assets.open(it)
                    }
                    mainHandler.post {
                        if (!disposed && pendingStart === result) startPrepared(result, directory)
                    }
                } catch (error: LinkageError) {
                    mainHandler.post {
                        if (!disposed && pendingStart === result) failStart(error)
                    }
                } catch (error: Exception) {
                    mainHandler.post {
                        if (!disposed && pendingStart === result) failStart(error)
                    }
                }
            }
        } catch (error: LinkageError) {
            failStart(error)
        } catch (error: Exception) {
            failStart(error)
        }
    }

    private fun startPrepared(result: MethodChannel.Result, directory: File) {
        preparation = null
        try {
            val browser = GeckoView(view.context).also { geckoView = it }
            val session = GeckoSession().also { this.session = it }
            view.addView(browser, FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT,
            ))
            // The bridge is restricted to this immutable, fully prepared bundle.
            hostUri = Uri.fromFile(File(directory, "tavern-host/index.html")).toString()
            val configuration = File(directory, "tavern-gecko.yaml")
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
            browser.setSession(session)
            engine.webExtensionController.ensureBuiltIn(
                "resource://android/assets/tavern-bridge/", EXTENSION_ID,
            ).accept({ extension ->
                if (pendingStart !== result) return@accept
                try {
                    if (extension == null) {
                        failStart(IllegalStateException("Built-in extension missing"))
                    } else {
                        session.webExtensionController.setMessageDelegate(extension, messages, "kevera")
                        session.loadUri(hostUri!!)
                        completeStart(null)
                    }
                } catch (error: LinkageError) {
                    failStart(error)
                } catch (error: Exception) {
                    failStart(error)
                }
            }, { error ->
                if (pendingStart === result) failStart(error ?: IllegalStateException("Built-in extension installation failed"))
            })
        } catch (error: LinkageError) {
            failStart(error)
        } catch (error: Exception) {
            failStart(error)
        }
    }

    private fun completeStart(code: String?) {
        val result = pendingStart ?: return
        pendingStart = null
        if (code == null) result.success(null) else result.error(code, null, null)
    }

    private fun failStart(error: Throwable) {
        startupFailure = error
        Log.e("TavernPlatformView", "Engine startup failed", error)
        if (error is LinkageError) engineLinkageFailure = error
        val result = pendingStart
        pendingStart = null
        releaseResources()
        result?.error("tavern_engine_failed", null, null)
    }

    // Cleanup must continue even when the engine is only partially initialized.
    private fun cleanup(action: () -> Unit) {
        try {
            action()
        } catch (error: LinkageError) {
            engineLinkageFailure = error
            Log.e("TavernPlatformView", "Engine cleanup failed", error)
        } catch (error: Exception) {
            Log.e("TavernPlatformView", "Engine cleanup failed", error)
        }
    }

    private fun releaseResources() {
        preparation?.cancel(true)
        preparation = null
        started = false
        if (active === this) active = null
        hostUri = null
        hostNavigationConsumed = false
        cleanup { prompts.dismissPending() }
        cleanup { failFlushes() }
        val previousPort = port
        port = null
        cleanup { previousPort?.disconnect() }
        val previousView = geckoView
        geckoView = null
        val previousSession = session
        session = null
        cleanup { previousView?.releaseSession() }
        cleanup { if (previousSession?.isOpen == true) previousSession.close() }
        cleanup { view.removeAllViews() }
    }

    private val messages = object : WebExtension.MessageDelegate {
        override fun onConnect(candidate: WebExtension.Port) {
            val sender = candidate.sender
            if (disposed || !started || port != null || sender.session !== session ||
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
        releaseResources()
        cleanup { prompts.release() }
        completeStart("tavern_disconnected")
    }
}
