package com.ss.kevera_next

import android.content.BroadcastReceiver
import android.content.Intent
import android.content.IntentFilter
import android.hardware.display.DisplayManager
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.content.Context
import android.content.pm.ApplicationInfo
import android.util.Log
import android.view.Display
import android.view.Surface
import android.view.SurfaceHolder
import io.flutter.embedding.android.FlutterSurfaceView

class DisplayFrameRateController(private val context: Context) {

    companion object {
        private const val TAG = "DisplayFrameRateCtrl"
    }

    private val handler = Handler(Looper.getMainLooper())
    private val power = context.getSystemService(PowerManager::class.java)
    private val displays = context.getSystemService(DisplayManager::class.java)
    private val activity = DisplayActivityState()
    private var balanced = false
    private var listening = false
    private val release = Runnable {
        applyFrameRateHint("idle")
    }
    private val powerReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) = systemChanged()
    }
    private val thermalListener = PowerManager.OnThermalStatusChangedListener { systemChanged() }
    private val displayListener = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(id: Int) = Unit
        override fun onDisplayRemoved(id: Int) = Unit
        override fun onDisplayChanged(id: Int) {
            if (surfaceView?.display?.displayId == id) systemChanged()
        }
    }

    fun setActivity(value: Boolean) {
        handler.removeCallbacks(release)
        if (!isActivityResumed) return
        activity.update(value, SystemClock.uptimeMillis())
        if (value) {
            applyFrameRateHint("activity")
        } else {
            handler.postDelayed(release, DisplayActivityState.IDLE_DELAY_MS)
        }
    }

    fun setMode(mode: String) {
        balanced = mode == "balanced"
        applyFrameRateHint("mode")
    }

    private fun systemChanged() {
        // Restrictions end any pending idle grace period.
        if (power.isPowerSaveMode || power.currentThermalStatus >= PowerManager.THERMAL_STATUS_MODERATE) {
            if (handler.hasCallbacks(release)) {
                handler.removeCallbacks(release)
                activity.clearGrace()
            }
        }
        applyFrameRateHint("system")
    }

    private var surfaceView: FlutterSurfaceView? = null
    private var isActivityResumed = false
    private var appliedFrameRate: Float? = null
    private var lastApplySuccessful = false

    private val surfaceCallback = object : SurfaceHolder.Callback {
        override fun surfaceCreated(holder: SurfaceHolder) {
            logDebug("surfaceCreated")
            if (isActivityResumed) {
                applyFrameRateHint(source = "surfaceCreated")
            }
        }

        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
            logDebug("surfaceChanged: format=$format, ${width}x${height}")
            if (isActivityResumed) {
                applyFrameRateHint(source = "surfaceChanged")
            }
        }

        override fun surfaceDestroyed(holder: SurfaceHolder) {
            logDebug("surfaceDestroyed")
            clearSurfaceState()
        }
    }

    fun attach(view: FlutterSurfaceView) {
        if (surfaceView === view) {
            return
        }
        detachCurrentSurfaceView()
        surfaceView = view
        view.holder.addCallback(surfaceCallback)
        logDebug("attached to FlutterSurfaceView")

        if (isActivityResumed && view.holder.surface?.isValid == true) {
            applyFrameRateHint(source = "attach")
        }
    }

    fun onResume() {
        isActivityResumed = true
        activity.clear()
        if (!listening) {
            context.registerReceiver(powerReceiver, IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED), Context.RECEIVER_NOT_EXPORTED)
            power.addThermalStatusListener(context.mainExecutor, thermalListener)
            displays.registerDisplayListener(displayListener, handler)
            listening = true
        }
        applyFrameRateHint("resume")
    }

    fun onPause() {
        activity.clear()
        handler.removeCallbacks(release)
        applyFrameRateHint("pause")
        isActivityResumed = false
        if (listening) {
            context.unregisterReceiver(powerReceiver)
            power.removeThermalStatusListener(thermalListener)
            displays.unregisterDisplayListener(displayListener)
            listening = false
        }
    }

    fun onDestroy() {
        onPause()
        detachCurrentSurfaceView()
    }

    private fun detachCurrentSurfaceView() {
        surfaceView?.let { view ->
            try {
                view.holder.removeCallback(surfaceCallback)
            } catch (e: Exception) {
                logWarning("Failed to remove SurfaceHolder callback: ${e.message}", e)
            }
        }
        surfaceView = null
        clearSurfaceState()
    }

    private fun clearSurfaceState() {
        appliedFrameRate = null
        lastApplySuccessful = false
    }

    private fun applyFrameRateHint(source: String) {
        if (!isActivityResumed) {
            logDebug("applyFrameRateHint ($source): skipped, activity not resumed")
            return
        }

        val view = surfaceView
        if (view == null) {
            logDebug("applyFrameRateHint ($source): skipped, surfaceView is null")
            return
        }

        val surface = view.holder.surface
        if (surface == null || !surface.isValid) {
            logDebug("applyFrameRateHint ($source): skipped, surface null or invalid")
            return
        }

        val display = view.display
        if (display == null) {
            logDebug("applyFrameRateHint ($source): skipped, display is null")
            return
        }

        val hasArr = try {
            display.hasArrSupport()
        } catch (e: Exception) {
            logWarning("Failed to query hasArrSupport: ${e.message}", e)
            false
        }

        val suggestedHigh = try {
            val rate = display.getSuggestedFrameRate(Display.FRAME_RATE_CATEGORY_HIGH)
            if (rate > 0f && rate.isFinite()) rate else null
        } catch (e: Exception) {
            logWarning("Failed to query getSuggestedFrameRate: ${e.message}", e)
            null
        }

        val supportedRates = try {
            display.supportedRefreshRates.toList()
        } catch (e: Exception) {
            logWarning("Failed to query supportedRefreshRates: ${e.message}", e)
            emptyList()
        }

        val currentMode = display.mode
        val supportedModes = display.supportedModes.map { mode ->
            DisplayModeSnapshot(
                modeId = mode.modeId,
                physicalWidth = mode.physicalWidth,
                physicalHeight = mode.physicalHeight,
                refreshRate = mode.refreshRate
            )
        }

        val snapshot = DisplayCapabilitySnapshot(
            hasArrSupport = hasArr,
            suggestedHighRate = suggestedHigh,
            supportedRefreshRates = supportedRates,
            currentModeWidth = currentMode.physicalWidth,
            currentModeHeight = currentMode.physicalHeight,
            currentModeRefreshRate = display.refreshRate,
            supportedModes = supportedModes
        )

        val decision = DisplayFrameRatePolicy.decideTargetFrameRate(
            snapshot, activity.requested(SystemClock.uptimeMillis()), balanced, power.isPowerSaveMode,
            power.currentThermalStatus >= PowerManager.THERMAL_STATUS_MODERATE
        )

        // Idempotency check: don't re-apply identical rate if already successful
        if (appliedFrameRate == decision.targetFrameRate && lastApplySuccessful) {
            logDebug("applyFrameRateHint ($source): already applied ${decision.targetFrameRate} Hz")
            return
        }

        var success = false
        try {
            surface.setFrameRate(
                decision.targetFrameRate,
                Surface.FRAME_RATE_COMPATIBILITY_DEFAULT,
                Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS
            )
            appliedFrameRate = decision.targetFrameRate
            success = true
            logDebug(
                "applyFrameRateHint ($source): requested ${decision.targetFrameRate} Hz on Surface " +
                    "(current panel: ${display.refreshRate} Hz, reason: ${decision.reason})"
            )
        } catch (e: IllegalArgumentException) {
            logWarning("setFrameRate failed with IllegalArgumentException: ${e.message}", e)
        } catch (e: IllegalStateException) {
            logWarning("setFrameRate failed with IllegalStateException: ${e.message}", e)
        } catch (e: SecurityException) {
            logWarning("setFrameRate failed with SecurityException: ${e.message}", e)
        } catch (e: UnsupportedOperationException) {
            logWarning("setFrameRate failed with UnsupportedOperationException: ${e.message}", e)
        } catch (e: Exception) {
            logWarning("setFrameRate failed with unexpected exception: ${e.message}", e)
        }

        lastApplySuccessful = success
    }

    private fun isDebuggable(): Boolean {
        return (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
    }

    private fun logDebug(message: String) {
        if (isDebuggable()) {
            Log.d(TAG, message)
        }
    }

    private fun logWarning(message: String, error: Throwable? = null) {
        DiagnosticJournal.error(TAG, message, error, "warning")
    }
}
