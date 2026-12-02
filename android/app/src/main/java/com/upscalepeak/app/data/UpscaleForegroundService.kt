package com.upscalepeak.app.data

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import com.upscalepeak.app.ui.MainActivity

class UpscaleForegroundService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_UPDATE -> {
                val pct = intent.getIntExtra(EXTRA_PROGRESS, 0).coerceIn(0, 100)
                val label = intent.getStringExtra(EXTRA_LABEL) ?: "Upscaling..."
                val nm = getSystemService(NotificationManager::class.java)
                nm.notify(NOTIFICATION_ID, buildNotification(label, pct))
                return START_NOT_STICKY
            }
            else -> {
                ensureChannel()
                val label = intent?.getStringExtra(EXTRA_LABEL) ?: "Upscaling image..."
                val notification = buildNotification(label, 0)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    startForeground(
                        NOTIFICATION_ID,
                        notification,
                        ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC,
                    )
                } else {
                    startForeground(NOTIFICATION_ID, notification)
                }
                return START_NOT_STICKY
            }
        }
    }

    private fun ensureChannel() {
        val nm = getSystemService(NotificationManager::class.java)
        if (nm.getNotificationChannel(CHANNEL_ID) == null) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "UpscalePeak Processing",
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                description = "Shows progress during local AI image upscaling"
            }
            nm.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(label: String, progressPct: Int): Notification {
        val openIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP
            },
            PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.ic_menu_gallery)
            .setContentTitle("UpscalePeak")
            .setContentText(label)
            .setContentIntent(openIntent)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setProgress(100, progressPct, progressPct == 0)
            .build()
    }

    companion object {
        private const val CHANNEL_ID = "upscalepeak_jobs"
        private const val NOTIFICATION_ID = 4041
        const val ACTION_START = "com.upscalepeak.app.ACTION_START"
        const val ACTION_UPDATE = "com.upscalepeak.app.ACTION_UPDATE"
        const val ACTION_STOP = "com.upscalepeak.app.ACTION_STOP"
        const val EXTRA_LABEL = "extra_label"
        const val EXTRA_PROGRESS = "extra_progress"

        fun start(context: Context, label: String) {
            val intent = Intent(context, UpscaleForegroundService::class.java).apply {
                action = ACTION_START
                putExtra(EXTRA_LABEL, label)
            }
            context.startForegroundService(intent)
        }

        fun update(context: Context, label: String, progress: Int) {
            val intent = Intent(context, UpscaleForegroundService::class.java).apply {
                action = ACTION_UPDATE
                putExtra(EXTRA_LABEL, label)
                putExtra(EXTRA_PROGRESS, progress)
            }
            context.startService(intent)
        }

        fun stop(context: Context) {
            val intent = Intent(context, UpscaleForegroundService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }
    }
}
