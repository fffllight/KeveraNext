package com.ss.kevera_next

import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.android.FlutterSurfaceView
import io.flutter.embedding.engine.FlutterEngine

class MainActivity : FlutterActivity() {

    private val displayFrameRateController by lazy {
        DisplayFrameRateController(this)
    }

    private var generationPlatformChannel: GenerationPlatformChannel? = null
    private var documentPlatformChannel: DocumentPlatformChannel? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        generationPlatformChannel = GenerationPlatformChannel(
            this,
            flutterEngine.dartExecutor.binaryMessenger
        )
        documentPlatformChannel = DocumentPlatformChannel(
            this,
            flutterEngine.dartExecutor.binaryMessenger
        )
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        GenerationForegroundService.teardown(this)
        generationPlatformChannel?.cleanUp()
        generationPlatformChannel = null
        documentPlatformChannel?.cleanUp()
        documentPlatformChannel = null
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

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: android.content.Intent?) {
        if (documentPlatformChannel?.handleActivityResult(requestCode, resultCode, data) == true) {
            return
        }
        super.onActivityResult(requestCode, resultCode, data)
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
