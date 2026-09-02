package com.ss.kevera_next

import android.content.Context
import android.content.pm.ApplicationInfo
import android.os.Build
import android.util.Log
import android.view.Display
import android.view.Surface
import android.view.SurfaceHolder
import io.flutter.embedding.android.FlutterSurfaceView

data class FrameRateDiagnostics(
    val arrSupported: Boolean,
    val suggestedHighRate: Float?,
    val supportedRates: List<Float>,
    val currentDisplayRate: Float,
    val requestedSurfaceRate: Float,
    val surfaceValid: Boolean,
    val activityResumed: Boolean,
    val decisionReason: String,
    val lastRequestSuccessful: Boolean
)

class DisplayFrameRateController(private val context: Context) {

    companion object {
        private const val TAG = "DisplayFrameRateCtrl"
    }

    private var surfaceView: FlutterSurfaceView? = null
    private var isActivityResumed = false
    private var appliedFrameRate: Float? = null
    private var lastApplySuccessful = false
    private var latestDiagnostics: FrameRateDiagnostics? = null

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
        logDebug("onResume: reapplying frame rate hint")
        applyFrameRateHint(source = "onResume")
    }

    fun onPause() {
        isActivityResumed = false
        logDebug("onPause: relinquishing frame rate hint")
        val surface = surfaceView?.holder?.surface
        if (surface != null && surface.isValid) {
            try {
                surface.setFrameRate(
                    0f,
                    Surface.FRAME_RATE_COMPATIBILITY_DEFAULT,
                    Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS
                )
                appliedFrameRate = 0f
                logDebug("onPause: frame rate hint reset to 0 (system choice)")
            } catch (e: Exception) {
                logWarning("Failed to reset frame rate on pause: ${e.message}")
            }
        }
    }

    fun onDestroy() {
        logDebug("onDestroy: cleaning up")
        isActivityResumed = false
        detachCurrentSurfaceView()
        latestDiagnostics = null
    }

    fun getDiagnostics(): FrameRateDiagnostics? = latestDiagnostics

    fun reapply(): Boolean {
        applyFrameRateHint(source = "reapply")
        return lastApplySuccessful
    }

    private fun detachCurrentSurfaceView() {
        surfaceView?.let { view ->
            try {
                view.holder.removeCallback(surfaceCallback)
            } catch (e: Exception) {
                logWarning("Failed to remove SurfaceHolder callback: ${e.message}")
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

        val hasArr = if (Build.VERSION.SDK_INT >= 35) {
            try {
                display.hasArrSupport()
            } catch (e: Exception) {
                logWarning("Failed to query hasArrSupport: ${e.message}")
                false
            }
        } else {
            false
        }

        val suggestedHigh = if (Build.VERSION.SDK_INT >= 35) {
            try {
                val rate = display.getSuggestedFrameRate(Display.FRAME_RATE_CATEGORY_HIGH)
                if (rate > 0f && rate.isFinite()) rate else null
            } catch (e: Exception) {
                logWarning("Failed to query getSuggestedFrameRate: ${e.message}")
                null
            }
        } else {
            null
        }

        val supportedRates = if (Build.VERSION.SDK_INT >= 35) {
            try {
                display.supportedRefreshRates.toList()
            } catch (e: Exception) {
                logWarning("Failed to query supportedRefreshRates: ${e.message}")
                emptyList()
            }
        } else {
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

        val decision = DisplayFrameRatePolicy.decideTargetFrameRate(snapshot)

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
            logWarning("setFrameRate failed with IllegalArgumentException: ${e.message}")
        } catch (e: IllegalStateException) {
            logWarning("setFrameRate failed with IllegalStateException: ${e.message}")
        } catch (e: SecurityException) {
            logWarning("setFrameRate failed with SecurityException: ${e.message}")
        } catch (e: UnsupportedOperationException) {
            logWarning("setFrameRate failed with UnsupportedOperationException: ${e.message}")
        } catch (e: Exception) {
            logWarning("setFrameRate failed with unexpected exception: ${e.message}")
        }

        lastApplySuccessful = success
        latestDiagnostics = FrameRateDiagnostics(
            arrSupported = hasArr,
            suggestedHighRate = suggestedHigh,
            supportedRates = supportedRates,
            currentDisplayRate = display.refreshRate,
            requestedSurfaceRate = decision.targetFrameRate,
            surfaceValid = surface.isValid,
            activityResumed = isActivityResumed,
            decisionReason = decision.reason,
            lastRequestSuccessful = success
        )
    }

    private fun isDebuggable(): Boolean {
        return (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
    }

    private fun logDebug(message: String) {
        if (isDebuggable()) {
            Log.d(TAG, message)
        }
    }

    private fun logWarning(message: String) {
        Log.w(TAG, message)
    }
}
