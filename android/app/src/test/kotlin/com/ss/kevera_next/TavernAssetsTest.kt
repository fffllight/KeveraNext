package com.ss.kevera_next

import java.io.IOException
import java.nio.file.Files
import org.junit.Assert.*
import org.junit.Test

class TavernAssetsTest {
    @Test fun packagedFontsShareTheVerifiedBundleWithoutBroadeningAssetAccess() {
        val root = Files.createTempDirectory("tavern-font-test").toFile()
        val font = "flutter_assets/assets/fonts/AnthropicSans-Roman.ttf"
        val manifest = "${"f".repeat(64)}\n4 tavern-host/index.html\n4 tavern-gecko.yaml\n4 $font\n"
        try {
            val bundle = TavernAssets.prepare(root, manifest) { "font".byteInputStream() }
            assertEquals("font", java.io.File(bundle, font).readText())
            assertThrows(IllegalArgumentException::class.java) {
                TavernAssets.prepare(root, manifest.replace(font, "flutter_assets/secrets.json")) { "font".byteInputStream() }
            }
        } finally { root.deleteRecursively() }
    }

    @Test fun cacheUsesBuildFingerprintAndRepairsMissingFiles() {
        val root = Files.createTempDirectory("tavern-assets-test").toFile()
        try {
            var reads = 0
            val manifest = "${"a".repeat(64)}\n4 tavern-host/index.html\n4 tavern-gecko.yaml\n"
            val open = { _: String -> reads++; "data".byteInputStream() }
            val first = TavernAssets.prepare(root, manifest, open)
            assertEquals(2, reads)
            assertEquals(first, TavernAssets.prepare(root, manifest, open))
            assertEquals(2, reads)
            java.io.File(first, "tavern-host/index.html").delete()
            TavernAssets.prepare(root, manifest, open)
            assertEquals(4, reads)
            val second = TavernAssets.prepare(root, manifest.replace("a".repeat(64), "b".repeat(64)), open)
            assertNotEquals(first, second)
            assertEquals(6, reads)
        } finally { root.deleteRecursively() }
    }

    @Test fun failedPreparationPublishesNothingAndCanRetry() {
        val root = Files.createTempDirectory("tavern-assets-test").toFile()
        val manifest = "${"c".repeat(64)}\n4 tavern-host/index.html\n4 tavern-gecko.yaml\n"
        try {
            try {
                TavernAssets.prepare(root, manifest) { path ->
                    if (path.endsWith("yaml")) throw IOException("injected")
                    "data".byteInputStream()
                }
                fail("Expected failure")
            } catch (_: IOException) { }
            assertTrue(root.listFiles()!!.isEmpty())
            val ready = TavernAssets.prepare(root, manifest) { "data".byteInputStream() }
            assertTrue(java.io.File(ready, "tavern-host/index.html").isFile)
        } finally { root.deleteRecursively() }
    }
    @Test fun cancelledPreparationLeavesPriorBundleIntactAndCanRetry() {
        val root = Files.createTempDirectory("tavern-assets-test").toFile()
        val manifest = "${"d".repeat(64)}\n4 tavern-host/index.html\n4 tavern-gecko.yaml\n"
        try {
            val previous = TavernAssets.prepare(root, manifest) { "data".byteInputStream() }
            val updated = manifest.replace("d".repeat(64), "e".repeat(64))
            Thread.currentThread().interrupt()
            try {
                TavernAssets.prepare(root, updated) { "next".byteInputStream() }
                fail("Expected interruption")
            } catch (_: java.io.InterruptedIOException) {
                assertEquals("data", java.io.File(previous, "tavern-host/index.html").readText())
                assertEquals(listOf(previous), root.listFiles()!!.toList())
            } finally { Thread.interrupted() }
            val ready = TavernAssets.prepare(root, updated) { "next".byteInputStream() }
            assertEquals("next", java.io.File(ready, "tavern-host/index.html").readText())
        } finally { root.deleteRecursively() }
    }

}
