package com.ss.kevera_next

import io.flutter.plugin.common.MethodChannel
import android.Manifest
import android.app.UiModeManager
import android.content.pm.PackageManager
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.android.FlutterSurfaceView
import io.flutter.embedding.engine.FlutterEngine

class MainActivity : FlutterActivity() {

    private val displayFrameRateController by lazy {
        DisplayFrameRateController(this)
    }

    private var displayChannel: MethodChannel? = null

    private var localNetworkPermissionRequested = false

    private var generationPlatformChannel: GenerationPlatformChannel? = null
    private var appLocalePlatformChannel: AppLocalePlatformChannel? = null
    private var documentPlatformChannel: DocumentPlatformChannel? = null
    private var toastPlatformChannel: ToastPlatformChannel? = null
    private var externalLinkPlatformChannel: ExternalLinkPlatformChannel? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        displayChannel = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "kevera/platform/display").also { channel ->
            channel.setMethodCallHandler { call, result ->
                when (call.method) {
                    "setActivity" -> {
                        val active = call.arguments as? Boolean
                        if (active == null) result.error("invalid_input", null, null)
                        else { displayFrameRateController.setActivity(active); result.success(null) }
                    }
                    "setMode" -> {
                        val mode = call.arguments as? String
                        if (mode != "adaptive" && mode != "balanced") result.error("invalid_input", null, null)
                        else { displayFrameRateController.setMode(mode); result.success(null) }
                    }
                    "setThemeMode" -> {
                        // Applies the in-app theme to the Android configuration so
                        // night resources (launch window, GeckoView prompts) match
                        // Flutter; the system persists it across cold starts.
                        val nightMode = when (call.arguments as? String) {
                            "system" -> UiModeManager.MODE_NIGHT_AUTO
                            "light" -> UiModeManager.MODE_NIGHT_NO
                            "dark" -> UiModeManager.MODE_NIGHT_YES
                            else -> null
                        }
                        if (nightMode == null) result.error("invalid_input", null, null)
                        else {
                            getSystemService(UiModeManager::class.java).setApplicationNightMode(nightMode)
                            result.success(null)
                        }
                    }
                    else -> result.notImplemented()
                }
            }
        }
        DiagnosticJournal.bind(flutterEngine.dartExecutor.binaryMessenger)
        toastPlatformChannel = ToastPlatformChannel(
            applicationContext,
            flutterEngine.dartExecutor.binaryMessenger
        )
        externalLinkPlatformChannel = ExternalLinkPlatformChannel(
            this,
            flutterEngine.dartExecutor.binaryMessenger
        )
        flutterEngine.platformViewsController.registry.registerViewFactory(
            "kevera/tavern",
            TavernPlatformViewFactory(this, flutterEngine.dartExecutor.binaryMessenger)
        )
        generationPlatformChannel = GenerationPlatformChannel(
            this,
            flutterEngine.dartExecutor.binaryMessenger
        )
        appLocalePlatformChannel = AppLocalePlatformChannel(
            this,
            flutterEngine.dartExecutor.binaryMessenger
        )
        documentPlatformChannel = DocumentPlatformChannel(
            this,
            flutterEngine.dartExecutor.binaryMessenger
        )
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        displayChannel?.setMethodCallHandler(null)
        displayChannel = null
        GenerationForegroundService.teardown(this)
        generationPlatformChannel?.cleanUp()
        generationPlatformChannel = null
        appLocalePlatformChannel?.cleanUp()
        appLocalePlatformChannel = null
        documentPlatformChannel?.cleanUp()
        documentPlatformChannel = null
        toastPlatformChannel?.cleanUp()
        toastPlatformChannel = null
        externalLinkPlatformChannel?.cleanUp()
        externalLinkPlatformChannel = null
        DiagnosticJournal.unbind()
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
        if (TavernPromptDelegate.handleActivityResult(requestCode, resultCode, data)) {
            return
        }
        super.onActivityResult(requestCode, resultCode, data)
    }

    override fun onFlutterSurfaceViewCreated(flutterSurfaceView: FlutterSurfaceView) {
        super.onFlutterSurfaceViewCreated(flutterSurfaceView)
        displayFrameRateController.attach(flutterSurfaceView)
    }

    override fun onPostResume() {
        super.onPostResume()
        // API 37 protects LAN model and MCP endpoints with Nearby devices permission.
        if (!localNetworkPermissionRequested) {
            localNetworkPermissionRequested = true
            if (checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) !=
                PackageManager.PERMISSION_GRANTED
            ) {
                requestPermissions(arrayOf(Manifest.permission.ACCESS_LOCAL_NETWORK), 10102)
            }
        }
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
