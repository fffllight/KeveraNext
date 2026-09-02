package com.ss.kevera_next

import android.os.Bundle

data class GenerationPresentationPayload(
    val version: Int,
    val generationId: String,
    val phase: String,
    val title: String,
    val subtitle: String,
    val detail: String,
    val progressMode: String,
    val progress: Double?,
    val terminal: Boolean
) {
    fun toBundle(): Bundle {
        return Bundle().apply {
            putInt(KEY_VERSION, version)
            putString(KEY_GENERATION_ID, generationId)
            putString(KEY_PHASE, phase)
            putString(KEY_TITLE, title)
            putString(KEY_SUBTITLE, subtitle)
            putString(KEY_DETAIL, detail)
            putString(KEY_PROGRESS_MODE, progressMode)
            if (progress != null) {
                putDouble(KEY_PROGRESS, progress)
            }
            putBoolean(KEY_TERMINAL, terminal)
        }
    }

    companion object {
        const val CURRENT_VERSION = 1

        private const val KEY_VERSION = "version"
        private const val KEY_GENERATION_ID = "generationId"
        private const val KEY_PHASE = "phase"
        private const val KEY_TITLE = "title"
        private const val KEY_SUBTITLE = "subtitle"
        private const val KEY_DETAIL = "detail"
        private const val KEY_PROGRESS_MODE = "progressMode"
        private const val KEY_PROGRESS = "progress"
        private const val KEY_TERMINAL = "terminal"

        private val KNOWN_PHASES = setOf(
            "preparing",
            "reasoning",
            "generating",
            "toolRunning",
            "completed",
            "failed",
            "cancelled"
        )

        fun fromMap(map: Map<*, *>?): GenerationPresentationPayload? {
            if (map == null) return null

            val generationId = (map[KEY_GENERATION_ID] as? String)?.takeIf { it.isNotBlank() }
                ?: return null

            val version = (map[KEY_VERSION] as? Number)?.toInt() ?: CURRENT_VERSION
            val rawPhase = (map[KEY_PHASE] as? String) ?: "generating"
            val phase = if (rawPhase in KNOWN_PHASES) rawPhase else "generating"

            val title = (map[KEY_TITLE] as? String)?.takeIf { it.isNotBlank() } ?: "Kevera Next"
            val subtitle = (map[KEY_SUBTITLE] as? String) ?: "Generating…"
            val detail = (map[KEY_DETAIL] as? String) ?: "Generating response…"
            val progressMode = (map[KEY_PROGRESS_MODE] as? String) ?: "none"
            val progress = (map[KEY_PROGRESS] as? Number)?.toDouble()
            val terminal = (map[KEY_TERMINAL] as? Boolean) ?: false

            return GenerationPresentationPayload(
                version = version,
                generationId = generationId,
                phase = phase,
                title = title,
                subtitle = subtitle,
                detail = detail,
                progressMode = progressMode,
                progress = progress,
                terminal = terminal
            )
        }

        fun fromBundle(bundle: Bundle?): GenerationPresentationPayload? {
            if (bundle == null) return null

            val generationId = bundle.getString(KEY_GENERATION_ID)?.takeIf { it.isNotBlank() }
                ?: return null

            val version = bundle.getInt(KEY_VERSION, CURRENT_VERSION)
            val rawPhase = bundle.getString(KEY_PHASE) ?: "generating"
            val phase = if (rawPhase in KNOWN_PHASES) rawPhase else "generating"

            val title = bundle.getString(KEY_TITLE)?.takeIf { it.isNotBlank() } ?: "Kevera Next"
            val subtitle = bundle.getString(KEY_SUBTITLE) ?: "Generating…"
            val detail = bundle.getString(KEY_DETAIL) ?: "Generating response…"
            val progressMode = bundle.getString(KEY_PROGRESS_MODE) ?: "none"
            val progress = if (bundle.containsKey(KEY_PROGRESS)) bundle.getDouble(KEY_PROGRESS) else null
            val terminal = bundle.getBoolean(KEY_TERMINAL, false)

            return GenerationPresentationPayload(
                version = version,
                generationId = generationId,
                phase = phase,
                title = title,
                subtitle = subtitle,
                detail = detail,
                progressMode = progressMode,
                progress = progress,
                terminal = terminal
            )
        }
    }
}
