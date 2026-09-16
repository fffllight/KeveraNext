package com.ss.kevera_next

import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.InterruptedIOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption

/** Called on the single asset worker. Published bundles are immutable. */
internal object TavernAssets {
    fun prepare(root: File, manifest: String, open: (String) -> InputStream): File {
        val lines = manifest.trim().lines()
        val version = lines.first()
        require(version.matches(Regex("[a-f0-9]{64}")))
        val entries = lines.drop(1).map { line ->
            val (size, path) = line.split(' ', limit = 2)
            require(path == "tavern-gecko.yaml" || path.startsWith("tavern-host/") ||
                path.matches(Regex("flutter_assets/assets/fonts/(Anthropic(Sans|Serif|Mono)-(Roman|Italic)|NotoSansCJKsc-VF)\\.ttf")))
            require(path.split('/').none { it == ".." || it.isEmpty() })
            path to size.toLong()
        }
        require(entries.any { it.first == "tavern-host/index.html" })
        require(entries.any { it.first == "tavern-gecko.yaml" })
        val destination = File(root, version)
        fun complete(): Boolean = File(destination, ".manifest").let { it.isFile && it.readText() == manifest } &&
            entries.all { (path, size) -> File(destination, path).let { it.isFile && it.length() == size } }
        if (complete()) return destination
        check(root.isDirectory || root.mkdirs()) { "Cannot create Tavern asset directory" }
        val staging = Files.createTempDirectory(root.toPath(), "preparing-").toFile()
        try {
            for ((path, size) in entries) {
                val output = File(staging, path)
                check(output.parentFile!!.isDirectory || output.parentFile!!.mkdirs())
                open(path).use { input ->
                    output.outputStream().use { sink ->
                        val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                        while (true) {
                            if (Thread.currentThread().isInterrupted) throw InterruptedIOException("Tavern asset preparation cancelled")
                            val count = input.read(buffer)
                            if (count < 0) break
                            sink.write(buffer, 0, count)
                        }
                        sink.fd.sync()
                    }
                }
                if (output.length() != size) throw IOException("Incomplete Tavern asset: $path")
            }
            File(staging, ".manifest").writeText(manifest)
            // An incomplete previous bundle is never handed to Gecko. Rename only
            // after every file is ready, within the same filesystem.
            if (destination.exists() && !destination.deleteRecursively()) throw IOException("Cannot replace incomplete Tavern assets")
            Files.move(staging.toPath(), destination.toPath(), StandardCopyOption.ATOMIC_MOVE)
            root.listFiles()?.filter { it != destination }?.forEach { it.deleteRecursively() }
            return destination
        } finally {
            staging.deleteRecursively()
        }
    }
}
