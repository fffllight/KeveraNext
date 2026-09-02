package com.ss.kevera_next

import android.content.Intent
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.android.FlutterSurfaceView
import io.flutter.embedding.engine.FlutterEngine

class MainActivity : FlutterActivity() {

    private val displayFrameRateController by lazy {
        DisplayFrameRateController(this)
    }

    private var generationPlatformChannel: GenerationPlatformChannel? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        generationPlatformChannel = GenerationPlatformChannel(
            this,
            flutterEngine.dartExecutor.binaryMessenger
        )
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        try {
            val stopIntent = Intent(this, GenerationForegroundService::class.java).apply {
                action = GenerationForegroundService.ACTION_STOP
            }
            startService(stopIntent)
        } catch (e: Exception) {
            // Safeguard against teardown errors
        }
        generationPlatformChannel?.cleanUp()
        generationPlatformChannel = null
        super.cleanUpFlutterEngine(flutterEngine)
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ) {
        if (generationPlatformChannel?.handleRequestPermissionsResult(
                requestCode,
                permissions,
                grantResults
            ) == true
        ) {
            return
        }
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    }

    override fun onFlutterSurfaceViewCreated(flutterSurfaceView: FlutterSurfaceView) {
        super.onFlutterSurfaceViewCreated(flutterSurfaceView)
        displayFrameRateController.attach(flutterSurfaceView)
    }

    override fun onResume() {
        super.onResume()
        displayFrameRateController.onResume()
    }

    override fun onPause() {
        super.onPause()
        displayFrameRateController.onPause()
    }

    override fun onDestroy() {
        displayFrameRateController.onDestroy()
        super.onDestroy()
    }
}
