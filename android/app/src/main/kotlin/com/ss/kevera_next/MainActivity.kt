package com.ss.kevera_next

import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.android.FlutterSurfaceView

class MainActivity : FlutterActivity() {

    private val displayFrameRateController by lazy {
        DisplayFrameRateController(this)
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
