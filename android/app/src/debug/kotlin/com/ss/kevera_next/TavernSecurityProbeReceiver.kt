package com.ss.kevera_next

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import org.json.JSONObject
import org.mozilla.geckoview.GeckoRuntime
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.WebExtension
import java.io.File

/** Debug-only fault injector for the native bridge identity gate. */
class TavernSecurityProbeReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val pending = goAsync()
        try {
            val viewClass = Class.forName("com.ss.kevera_next.TavernPlatformView")
            val active = viewClass.field("active").get(null)
                ?: error("no active TavernPlatformView")
            val session = viewClass.field("session").get(active) as GeckoSession
            val hostUri = viewClass.field("hostUri").get(active) as String
            val accepted = viewClass.field("port").get(active) as WebExtension.Port
            val messages = viewClass.field("messages").get(active) as WebExtension.MessageDelegate
            val extension = accepted.sender.webExtension

            val wrongSession = GeckoSession()
            val sessionCandidate = port(
                extension = extension,
                session = wrongSession,
                hostUri = hostUri,
            )
            messages.onConnect(sessionCandidate)

            val runtime = viewClass.field("runtime").get(null) as GeckoRuntime
            runtime.webExtensionController.ensureBuiltIn(
                "resource://android/assets/tavern-bridge-probe/",
                PROBE_EXTENSION_ID,
            ).accept({ wrongExtension ->
                try {
                    checkNotNull(wrongExtension)
                    val extensionCandidate = port(
                        extension = wrongExtension,
                        session = session,
                        hostUri = hostUri,
                    )
                    messages.onConnect(extensionCandidate)
                    writeResult(
                        context,
                        JSONObject()
                            .put("wrong_session_disconnected", sessionCandidate.rejected)
                            .put("wrong_extension_disconnected", extensionCandidate.rejected)
                            .put("accepted_port_unchanged", viewClass.field("port").get(active) === accepted)
                            .put("accepted_port_disconnected", disconnected(accepted))
                            .put("wrong_extension_id", wrongExtension.id)
                            .put("expected_extension_id", extension.id),
                    )
                } catch (error: Throwable) {
                    writeError(context, error)
                } finally {
                    pending.finish()
                }
            }, { error ->
                writeError(context, error ?: IllegalStateException("extension probe failed"))
                pending.finish()
            })
        } catch (error: Throwable) {
            writeError(context, error)
            pending.finish()
        }
    }

    private fun port(
        extension: WebExtension,
        session: GeckoSession,
        hostUri: String,
    ): ProbePort {
        val senderConstructor = WebExtension.MessageSender::class.java.getDeclaredConstructor(
            WebExtension::class.java,
            GeckoSession::class.java,
            String::class.java,
            Int::class.javaPrimitiveType,
            Boolean::class.javaPrimitiveType,
        ).apply { isAccessible = true }
        val sender = senderConstructor.newInstance(
            extension,
            session,
            hostUri,
            WebExtension.MessageSender.ENV_TYPE_CONTENT_SCRIPT,
            true,
        )
        return ProbePort().also { candidate ->
            WebExtension.Port::class.java.getDeclaredField("sender")
                .apply { isAccessible = true }
                .set(candidate, sender)
        }
    }

    private fun disconnected(port: WebExtension.Port): Boolean =
        WebExtension.Port::class.java.getDeclaredField("disconnected")
            .apply { isAccessible = true }
            .getBoolean(port)

    private fun Class<*>.field(name: String) =
        getDeclaredField(name).apply { isAccessible = true }

    private fun writeError(context: Context, error: Throwable) {
        writeResult(
            context,
            JSONObject()
                .put("error", error.javaClass.name)
                .put("message", error.message),
        )
    }

    private fun writeResult(context: Context, result: JSONObject) {
        File(context.filesDir, RESULT_FILE).writeText(result.toString())
    }

    private class ProbePort : WebExtension.Port() {
        var rejected = false

        override fun disconnect() {
            rejected = true
        }
    }

    private companion object {
        const val PROBE_EXTENSION_ID = "tavern-bridge-probe@kevera.local"
        const val RESULT_FILE = "sec03-native-probe.json"
    }
}
