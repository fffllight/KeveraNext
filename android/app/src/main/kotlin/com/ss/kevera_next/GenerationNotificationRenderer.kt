package com.ss.kevera_next

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat

object GenerationNotificationRenderer {
    const val CHANNEL_ID = "kevera_generation"

    data class NotificationSpec(
        val channelId: String,
        val title: String,
        val text: String,
        val isOngoing: Boolean,
        val isIndeterminate: Boolean,
        val hasCancelAction: Boolean,
        val autoCancel: Boolean
    )

    fun createSpec(payload: GenerationPresentationPayload): NotificationSpec {
        return NotificationSpec(
            channelId = CHANNEL_ID,
            title = payload.title,
            text = payload.detail,
            isOngoing = !payload.terminal,
            isIndeterminate = payload.progressMode == "indeterminate",
            hasCancelAction = !payload.terminal,
            autoCancel = payload.terminal
        )
    }

    fun createNotificationChannel(context: Context) {
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
            ?: return

        val channel = NotificationChannel(
            CHANNEL_ID,
            context.getString(R.string.generation_channel_name),
            NotificationManager.IMPORTANCE_LOW
        ).apply {
            description = context.getString(R.string.generation_channel_description)
            setShowBadge(false)
        }
        manager.createNotificationChannel(channel)
    }

    /**
     * Notification used only to satisfy the startForegroundService() contract on
     * a start that turns out to have nothing to show.
     *
     * It is posted and removed within the same main-thread turn by
     * GenerationForegroundService, so it is not meant to be seen; the content is
     * deliberately neutral rather than a real generation state.
     */
    fun buildContractNotification(context: Context): Notification {
        createNotificationChannel(context)
        val tapIntent = Intent(context, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val tapPendingIntent = PendingIntent.getActivity(
            context,
            0,
            tapIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        return NotificationCompat.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(context.getString(R.string.app_name))
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setOnlyAlertOnce(true)
            .setOngoing(true)
            .setContentIntent(tapPendingIntent)
            .build()
    }

    fun buildNotification(context: Context, payload: GenerationPresentationPayload): Notification {
        createNotificationChannel(context)
        val localizedPayload = payload.copy(
            title = payload.title.ifBlank { context.getString(R.string.app_name) },
            subtitle = payload.subtitle.ifBlank {
                context.getString(R.string.generation_generating)
            },
            detail = payload.detail.ifBlank {
                context.getString(R.string.generation_generating_detail)
            }
        )
        val spec = createSpec(localizedPayload)

        val tapIntent = Intent(context, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val tapPendingIntent = PendingIntent.getActivity(
            context,
            0,
            tapIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val builder = NotificationCompat.Builder(context, spec.channelId)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(spec.title)
            .setContentText(spec.text)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setOnlyAlertOnce(true)
            .setOngoing(spec.isOngoing)
            .setAutoCancel(spec.autoCancel)
            .setContentIntent(tapPendingIntent)

        if (spec.isIndeterminate) {
            builder.setProgress(0, 0, true)
        } else {
            builder.setProgress(0, 0, false)
        }

        if (spec.hasCancelAction) {
            val cancelIntent = Intent(context, GenerationForegroundService::class.java).apply {
                action = GenerationForegroundService.ACTION_CANCEL
                putExtra(GenerationForegroundService.EXTRA_GENERATION_ID, payload.generationId)
            }
            val cancelPendingIntent = PendingIntent.getService(
                context,
                1,
                cancelIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            builder.addAction(
                NotificationCompat.Action.Builder(
                    0,
                    context.getString(R.string.generation_cancel),
                    cancelPendingIntent
                ).build()
            )
        }

        return builder.build()
    }
}
