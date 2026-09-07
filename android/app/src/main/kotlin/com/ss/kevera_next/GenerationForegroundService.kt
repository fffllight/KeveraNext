package com.ss.kevera_next

import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import android.util.Log
import androidx.core.app.ServiceCompat

class GenerationForegroundService : Service() {

    private var activeGenerationId: String? = null
    private var isForeground = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent == null || intent.action == null) {
            if (!isForeground) {
                stopSelf()
            }
            return START_NOT_STICKY
        }

        when (intent.action) {
            ACTION_CANCEL -> {
                val generationId = intent.getStringExtra(EXTRA_GENERATION_ID) ?: activeGenerationId
                if (generationId != null && (activeGenerationId == null || generationId == activeGenerationId)) {
                    GenerationPlatformChannel.instance?.dispatchCancel(generationId)
                }
                // The service can be (re)created just to deliver a stale cancel
                // request from a detached notification; never leave an idle
                // started service behind when nothing is generating.
                if (!isForeground && activeGenerationId == null) {
                    stopSelf()
                }
            }
            ACTION_STOP -> {
                val generationId = intent.getStringExtra(EXTRA_GENERATION_ID)
                if (generationId == null || generationId == activeGenerationId) {
                    stopForegroundSafely(removeNotification = true)
                    stopSelf()
                } else if (!isForeground && activeGenerationId == null) {
                    // Stale stop request for an already-finished generation: the
                    // service was restarted solely to deliver this intent (a
                    // stopSelf() earlier raced with the pending delivery), so
                    // stop it again instead of leaving an idle started service.
                    stopSelf()
                }
            }
            ACTION_UPDATE -> {
                val payload = GenerationPresentationPayload.fromBundle(intent.extras)
                if (payload == null) {
                    if (!isForeground) {
                        stopSelf()
                    }
                    return START_NOT_STICKY
                }

                if (!shouldAcceptPayload(activeGenerationId, payload)) {
                    Log.d(
                        TAG,
                        "Ignoring payload for ${payload.generationId} " +
                            "(active: $activeGenerationId, terminal: ${payload.terminal})"
                    )
                    if (!isForeground && activeGenerationId == null) {
                        stopSelf()
                    }
                    return START_NOT_STICKY
                }

                activeGenerationId = payload.generationId
                val notification = GenerationNotificationRenderer.buildNotification(this, payload)

                if (!isForeground) {
                    try {
                        ServiceCompat.startForeground(
                            this,
                            NOTIFICATION_ID,
                            notification,
                            ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
                        )
                        isForeground = true
                    } catch (e: Exception) {
                        DiagnosticJournal.error(TAG, "Could not promote to foreground service", e)
                        stopSelf()
                        return START_NOT_STICKY
                    }
                } else {
                    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                    manager?.notify(NOTIFICATION_ID, notification)
                }

                if (payload.terminal) {
                    if (payload.phase == "cancelled") {
                        stopForegroundSafely(removeNotification = true)
                        stopSelf()
                    } else {
                        stopForegroundSafely(removeNotification = false)
                        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                        manager?.notify(NOTIFICATION_ID, notification)
                        stopSelf()
                    }
                    activeGenerationId = null
                }
            }
        }

        return START_NOT_STICKY
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        DiagnosticJournal.error(TAG, "dataSync Foreground Service reached system timeout (startId=$startId, fgsType=$fgsType)", level = "warning")
        val generationId = activeGenerationId
        if (generationId != null) {
            GenerationPlatformChannel.instance?.dispatchCancel(generationId)
        }
        stopForegroundSafely(removeNotification = true)
        stopSelf()
    }

    private fun stopForegroundSafely(removeNotification: Boolean) {
        if (removeNotification) {
            ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
            val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
            manager?.cancel(NOTIFICATION_ID)
        } else {
            ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_DETACH)
        }
        isForeground = false
    }

    override fun onDestroy() {
        isForeground = false
        activeGenerationId = null
        super.onDestroy()
    }

    companion object {
        private const val TAG = "GenerationFGS"

        const val ACTION_UPDATE = "com.ss.kevera_next.action.UPDATE_PRESENTATION"
        const val ACTION_CANCEL = "com.ss.kevera_next.action.CANCEL_GENERATION"
        const val ACTION_STOP = "com.ss.kevera_next.action.STOP_SERVICE"

        const val EXTRA_GENERATION_ID = "extra_generation_id"
        const val NOTIFICATION_ID = 1001

        fun shouldAcceptPayload(
            activeGenerationId: String?,
            payload: GenerationPresentationPayload
        ): Boolean {
            return if (payload.terminal) {
                payload.generationId == activeGenerationId
            } else {
                true
            }
        }

        fun teardown(context: Context) {
            try {
                val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                manager?.cancel(NOTIFICATION_ID)
                val stopIntent = Intent(context, GenerationForegroundService::class.java)
                context.stopService(stopIntent)
            } catch (_: Exception) {
            }
        }
    }
}
