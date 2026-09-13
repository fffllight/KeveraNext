package com.ss.kevera_next

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.widget.EditText
import android.widget.FrameLayout
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoSession.PromptDelegate
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.InterruptedIOException
import java.io.OutputStream
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.Future

internal fun copyPromptDocument(
    input: InputStream,
    openOutput: () -> OutputStream,
    isCancelled: () -> Boolean,
) {
    // This helper owns both streams. Delay output creation until the input is
    // protected so an output-open failure cannot leak the resolver stream.
    input.use { source ->
        openOutput().use { destination ->
            val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
            while (true) {
                if (isCancelled() || Thread.currentThread().isInterrupted) {
                    throw InterruptedIOException("File prompt was released")
                }
                val count = source.read(buffer)
                if (count < 0) break
                if (isCancelled() || Thread.currentThread().isInterrupted) {
                    throw InterruptedIOException("File prompt was released")
                }
                destination.write(buffer, 0, count)
            }
        }
    }
}

/**
 * GeckoView ships the engine, not the browser chrome. A content prompt —
 * `<select>`, `confirm()`, `prompt()`, `alert()`, `<input type=file>` — is only
 * answered if the embedder implements [PromptDelegate]; without one the control
 * renders and is clickable but never resolves. That includes the assistant's own
 * world book picker, which host.js builds as a real `<select>`.
 *
 * Covered here: alert, button, text, choice and file prompts, including their
 * instance lifecycle — a prompt the page invalidates while its dialog is open
 * (a reload, a message iframe replaced by an ordinary refresh) and a `<select>`
 * whose options change while its picker is open. The remaining GeckoView prompts
 * (auth, colour, date/time, popup, share, redirect, before-unload, folder
 * upload, autocomplete, identity, certificate) keep the interface's default
 * "not handled" behaviour and are not claimed as supported.
 */
internal class TavernPromptDelegate(private val activity: Activity) : PromptDelegate {

    private class Pending(
        var prompt: PromptDelegate.BasePrompt,
        val result: GeckoResult<PromptDelegate.PromptResponse>,
    ) {
        var answered = false
    }

    private data class Option(
        val label: String,
        val selected: Boolean,
        val choice: PromptDelegate.ChoicePrompt.Choice,
    )

    private class FileStage(
        val awaiting: Pending,
        val directory: File,
    ) {
        @Volatile
        var cancelled = false
        var future: Future<*>? = null

        fun cancel() {
            cancelled = true
            future?.cancel(true)
        }
    }

    private var openDialog: AlertDialog? = null
    private var current: Pending? = null
    private var filePending: Pending? = null
    private var fileStage: FileStage? = null
    private var released = false
    private val ioExecutor = Executors.newSingleThreadExecutor()
    private val mainHandler = Handler(Looper.getMainLooper())
    private val stagedFiles = File(
        File(activity.cacheDir, "tavern-file-prompts"),
        UUID.randomUUID().toString(),
    )

    /**
     * A prompt outlives the dialog that displays it: the page can invalidate it,
     * and a choice prompt can be re-issued with different options. GeckoView only
     * reports either through [PromptDelegate.PromptInstanceDelegate], and for an
     * update it hands the report to the delegate the original prompt carried
     * while re-keying the prompt to the new instance — so the dialog would keep
     * answering the replaced instance, which no longer carries the result.
     */
    private inner class Instance(private val awaiting: Pending) : PromptDelegate.PromptInstanceDelegate {

        override fun onPromptDismiss(prompt: PromptDelegate.BasePrompt) {
            // The page navigated away, or the frame that asked is gone. The
            // dialog is no longer an answer to anything, so it closes, and the
            // pending result is dismissed rather than left for a page that has
            // already stopped waiting for it.
            answer(awaiting) { prompt.dismiss() }
        }

        override fun onPromptUpdate(prompt: PromptDelegate.BasePrompt) {
            if (awaiting.answered) return
            awaiting.prompt = prompt
            if (prompt is PromptDelegate.ChoicePrompt) showOptions(awaiting, prompt)
        }
    }

    init {
        // The document picker answers through the activity, not through the
        // session, so the result has to find this delegate from outside.
        if (pending === null) pending = this
    }

    override fun onAlertPrompt(
        session: GeckoSession,
        prompt: PromptDelegate.AlertPrompt,
    ): GeckoResult<PromptDelegate.PromptResponse> {
        val result = GeckoResult<PromptDelegate.PromptResponse>()
        val awaiting = Pending(prompt, result)
        // This GeckoView version documents an alert as dismissable, not
        // confirmable: it has no public confirm(), and the page continues either
        // way.
        show(awaiting, dialog(prompt.title, prompt.message)
            .setPositiveButton(android.R.string.ok) { _, _ -> answer(awaiting) { prompt.dismiss() } }
            .setOnCancelListener { answer(awaiting) { prompt.dismiss() } })
        return result
    }

    override fun onButtonPrompt(
        session: GeckoSession,
        prompt: PromptDelegate.ButtonPrompt,
    ): GeckoResult<PromptDelegate.PromptResponse> {
        val result = GeckoResult<PromptDelegate.PromptResponse>()
        val awaiting = Pending(prompt, result)
        show(awaiting, dialog(prompt.title, prompt.message)
            .setPositiveButton(android.R.string.ok) { _, _ ->
                answer(awaiting) { prompt.confirm(PromptDelegate.ButtonPrompt.Type.POSITIVE) }
            }
            .setNegativeButton(android.R.string.cancel) { _, _ ->
                answer(awaiting) { prompt.confirm(PromptDelegate.ButtonPrompt.Type.NEGATIVE) }
            }
            .setOnCancelListener { answer(awaiting) { prompt.dismiss() } })
        return result
    }

    override fun onTextPrompt(
        session: GeckoSession,
        prompt: PromptDelegate.TextPrompt,
    ): GeckoResult<PromptDelegate.PromptResponse> {
        val result = GeckoResult<PromptDelegate.PromptResponse>()
        val awaiting = Pending(prompt, result)
        val input = EditText(activity).apply {
            setText(prompt.defaultValue)
            setSingleLine()
            setSelection(text.length)
        }
        val padding = (16 * activity.resources.displayMetrics.density).toInt()
        val container = FrameLayout(activity).apply {
            setPadding(padding, padding / 2, padding, 0)
            addView(input, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT))
        }
        show(awaiting, dialog(null, prompt.message)
            .setView(container)
            .setPositiveButton(android.R.string.ok) { _, _ -> answer(awaiting) { prompt.confirm(input.text.toString()) } }
            .setNegativeButton(android.R.string.cancel) { _, _ -> answer(awaiting) { prompt.dismiss() } }
            .setOnCancelListener { answer(awaiting) { prompt.dismiss() } })
        return result
    }

    override fun onChoicePrompt(
        session: GeckoSession,
        prompt: PromptDelegate.ChoicePrompt,
    ): GeckoResult<PromptDelegate.PromptResponse> {
        val result = GeckoResult<PromptDelegate.PromptResponse>()
        showOptions(Pending(prompt, result), prompt)
        return result
    }

    /// A picker that reopened after an update is rebuilt around the options the
    /// new prompt carries: an AlertDialog's items cannot be replaced once it is
    /// shown, and the list is short, so rebuilding costs less than tracking it.
    private fun showOptions(awaiting: Pending, prompt: PromptDelegate.ChoicePrompt) {
        val options = options(prompt.choices)
        if (options.isEmpty()) {
            // Nothing is selectable, so no dialog can be completed; answering
            // keeps the page from waiting on an interaction that cannot happen.
            answer(awaiting) { prompt.dismiss() }
            return
        }
        val labels = options.map { it.label }.toTypedArray()
        val builder = dialog(prompt.title, prompt.message)
        when (prompt.type) {
            PromptDelegate.ChoicePrompt.Type.MULTIPLE -> {
                val checked = BooleanArray(options.size) { options[it].selected }
                builder.setMultiChoiceItems(labels, checked) { _, index, value -> checked[index] = value }
                    .setPositiveButton(android.R.string.ok) { _, _ ->
                        answer(awaiting) {
                            prompt.confirm(options.filterIndexed { index, _ -> checked[index] }
                                .map { it.choice }.toTypedArray())
                        }
                    }
            }
            PromptDelegate.ChoicePrompt.Type.SINGLE -> {
                val selected = options.indexOfFirst { it.selected }.coerceAtLeast(0)
                builder.setSingleChoiceItems(labels, selected) { _, index ->
                    answer(awaiting) { prompt.confirm(options[index].choice) }
                }
            }
            // A dropdown is a menu, not a list box; an unset type is a menu too.
            else -> builder.setItems(labels) { _, index ->
                answer(awaiting) { prompt.confirm(options[index].choice) }
            }
        }
        builder.setNegativeButton(android.R.string.cancel) { _, _ -> answer(awaiting) { prompt.dismiss() } }
            .setOnCancelListener { answer(awaiting) { prompt.dismiss() } }
        show(awaiting, builder)
    }

    override fun onFilePrompt(
        session: GeckoSession,
        prompt: PromptDelegate.FilePrompt,
    ): GeckoResult<PromptDelegate.PromptResponse> {
        val result = GeckoResult<PromptDelegate.PromptResponse>()
        val awaiting = Pending(prompt, result)
        if (filePending != null) {
            answer(awaiting) { prompt.dismiss() }
            return result
        }
        filePending = awaiting
        prompt.setDelegate(Instance(awaiting))
        val mimeTypes = prompt.mimeTypes
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            if (!mimeTypes.isNullOrEmpty()) putExtra(Intent.EXTRA_MIME_TYPES, mimeTypes)
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, prompt.type == PromptDelegate.FilePrompt.Type.MULTIPLE)
        }
        try {
            activity.startActivityForResult(intent, REQUEST_CODE_FILES)
        } catch (error: Exception) {
            DiagnosticJournal.error(TAG, "Could not open the document picker", error)
            answer(awaiting) { prompt.dismiss() }
        }
        return result
    }

    /**
     * A page or the view can be gone while a prompt is open. Answering with
     * dismissal is what releases GeckoView; leaving the result unresolved parks
     * the page and leaks the dialog.
     */
    fun release() {
        if (pending === this) pending = null
        released = true
        dismissPending()
        // A provider read may still be unwinding after interruption. Queue the
        // root cleanup behind it so a late write cannot recreate an orphan.
        ioExecutor.execute { stagedFiles.deleteRecursively() }
        ioExecutor.shutdown()
    }

    /** The Flutter panel stays mounted while hidden, but its prompts do not. */
    fun dismissPending() {
        current?.let { open -> answer(open) { open.prompt.dismiss() } }
        filePending?.let { open -> answer(open) { open.prompt.dismiss() } }
        openDialog?.dismiss()
        openDialog = null
    }

    /// `<optgroup>` nests its options, and neither a separator nor a disabled
    /// option is selectable.
    private fun options(source: Array<PromptDelegate.ChoicePrompt.Choice>): List<Option> =
        source.filter { !it.separator && !it.disabled }.flatMap { choice ->
            val items = choice.items
            if (items.isNullOrEmpty()) listOf(Option(choice.label, choice.selected, choice))
            else options(items)
        }

    private fun dialog(title: String?, message: String?): AlertDialog.Builder {
        val builder = AlertDialog.Builder(activity)
        if (!title.isNullOrEmpty()) builder.setTitle(title)
        if (!message.isNullOrEmpty()) builder.setMessage(message)
        return builder
    }

    private fun show(awaiting: Pending, builder: AlertDialog.Builder) {
        if (activity.isFinishing || activity.isDestroyed) {
            answer(awaiting) { awaiting.prompt.dismiss() }
            return
        }
        awaiting.prompt.setDelegate(Instance(awaiting))
        current = awaiting
        val dialog = builder.create()
        dialog.setOnDismissListener { if (openDialog === dialog) openDialog = null }
        val previous = openDialog
        openDialog = dialog
        // A rebuild driven by an update replaces the previous dialog without
        // touching the pending prompt, which the new dialog now displays.
        previous?.dismiss()
        dialog.show()
    }

    /// GeckoView throws when one prompt is confirmed or dismissed twice, and a
    /// single interaction can report both a button and a dismissal.
    private fun answer(awaiting: Pending, response: () -> PromptDelegate.PromptResponse) {
        if (awaiting.answered) return
        awaiting.answered = true
        if (current === awaiting) current = null
        if (filePending === awaiting) {
            filePending = null
            fileStage?.takeIf { it.awaiting === awaiting }?.cancel()
        }
        val dialog = openDialog
        openDialog = null
        dialog?.dismiss()
        awaiting.result.complete(response())
    }

    /// The document picker result reaches the activity, so MainActivity forwards
    /// it here; a different request code belongs to another channel.
    fun handleActivityResult(requestCode: Int, resultCode: Int, data: Intent?): Boolean {
        if (requestCode != REQUEST_CODE_FILES) return false
        val awaiting = filePending ?: return false
        val uris = when {
            resultCode != Activity.RESULT_OK -> emptyList()
            data?.clipData != null -> {
                val clip = data.clipData!!
                (0 until clip.itemCount).map { clip.getItemAt(it).uri }
            }
            data?.data != null -> listOf(data.data!!)
            else -> emptyList()
        }
        if (uris.isEmpty()) {
            answer(awaiting) { awaiting.prompt.dismiss() }
            return true
        }

        val stage = FileStage(
            awaiting,
            File(stagedFiles, UUID.randomUUID().toString()),
        )
        fileStage = stage
        val future = ioExecutor.submit {
            val outcome = runCatching {
                uris.mapIndexed { index, uri -> stageFile(stage, uri, index) }
            }
            mainHandler.post { finishFileStage(stage, outcome) }
        }
        stage.future = future
        if (stage.cancelled) future.cancel(true)
        return true
    }

    private fun finishFileStage(stage: FileStage, outcome: Result<List<Uri>>) {
        if (fileStage === stage) fileStage = null
        val awaiting = stage.awaiting
        val valid = !released &&
            pending === this &&
            !activity.isFinishing &&
            !activity.isDestroyed &&
            filePending === awaiting &&
            !awaiting.answered
        if (!valid || outcome.isFailure) {
            if (outcome.isFailure && !stage.cancelled) {
                DiagnosticJournal.error(
                    TAG,
                    "Could not stage the selected document",
                    outcome.exceptionOrNull()!!,
                )
            }
            if (!released) ioExecutor.execute { stage.directory.deleteRecursively() }
            if (filePending === awaiting && !awaiting.answered) {
                answer(awaiting) { awaiting.prompt.dismiss() }
            }
            return
        }

        val prompt = awaiting.prompt as? PromptDelegate.FilePrompt
        val readableUris = outcome.getOrThrow()
        if (prompt == null || readableUris.isEmpty()) {
            ioExecutor.execute { stage.directory.deleteRecursively() }
            answer(awaiting) { awaiting.prompt.dismiss() }
            return
        }
        answer(awaiting) { prompt.confirm(activity, readableUris.toTypedArray()) }
    }

    /**
     * GeckoView 155 resolves external-storage document URIs to raw paths that
     * are unreadable under scoped storage. A private copy gives Gecko a path
     * owned by this UID; it lives only for the lifetime of the assistant view.
     */
    private fun stageFile(stage: FileStage, uri: Uri, index: Int): Uri {
        ensureStageActive(stage)
        val displayName = activity.contentResolver.query(
            uri,
            arrayOf(OpenableColumns.DISPLAY_NAME),
            null,
            null,
            null,
        )?.use { cursor ->
            if (cursor.moveToFirst() && !cursor.isNull(0)) cursor.getString(0) else null
        }
        val selectedName = displayName
            ?.substringAfterLast('/')
            ?.substringAfterLast('\\')
            ?.takeIf { it.isNotBlank() && it != "." && it != ".." }
            ?: "upload-$index"
        ensureStageActive(stage)
        val directory = File(stage.directory, "$index-${UUID.randomUUID()}")
        if (!directory.mkdirs()) throw IOException("Could not create the file prompt cache")
        val file = File(directory, selectedName)
        val input = activity.contentResolver.openInputStream(uri)
            ?: throw IOException("Could not open the selected document")
        copyPromptDocument(input, file::outputStream) { stage.cancelled }
        return Uri.fromFile(file)
    }

    private fun ensureStageActive(stage: FileStage) {
        if (stage.cancelled || Thread.currentThread().isInterrupted) {
            throw InterruptedIOException("File prompt was released")
        }
    }

    companion object {
        private const val TAG = "TavernPromptDelegate"
        const val REQUEST_CODE_FILES = 20203

        @Volatile
        private var pending: TavernPromptDelegate? = null

        /**
         * Returns false when the result belongs to another channel. Only one
         * session can be open, so the delegate that owns the pending picker is
         * also the one the activity can reach.
         */
        fun handleActivityResult(requestCode: Int, resultCode: Int, data: Intent?): Boolean =
            pending?.handleActivityResult(requestCode, resultCode, data) ?: false
    }
}
