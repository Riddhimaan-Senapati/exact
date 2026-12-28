package exact.android

import android.content.Context
import android.text.InputType
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import dev.exact.shell.ExactAppSurface
import dev.exact.shell.ExactSurfaceText
import kotlin.math.hypot

internal const val SURFACE_KEYBOARD = true

/** The page has Android's focus. Only its last tapped canvas can own the connection. */
abstract class SurfaceKeyboard(context: Context) : KeyCanvas(context) {
    private val page get() = this as ExactCanvasView
    private val ime get() = context.getSystemService(InputMethodManager::class.java)
    private var tapped: ExactAppSurface? = null
    private var editor: ExactAppSurface? = null
    private var connection: Connection? = null
    private var reveal: FieldFocus? = null
    private var downX = 0f
    private var downY = 0f

    internal fun surfaceTouch(event: MotionEvent, surface: ExactAppSurface, row: ShownSurface) {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = event.x
                downY = event.y
            }
            MotionEvent.ACTION_POINTER_DOWN -> downX = Float.NaN
            MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP -> {
                if (hypot(event.x - downX, event.y - downY) > page.touchSlop) downX = Float.NaN
                if (event.actionMasked == MotionEvent.ACTION_UP && downX.isFinite() && isFocused) {
                    if (KEY_SURFACES) page.commandKeys(0, true)
                    tapped = surface
                    syncEditor(surface, row, true)
                }
            }
        }
    }

    internal fun syncEditor(surface: ExactAppSurface, row: ShownSurface, tap: Boolean = false) {
        if (surface !== tapped) return
        val node = page.scene.nodes[row.node]
        if (node == null || node.generation != row.generation || node.width <= 0f || node.height <= 0f)
            return leaveEditor(surface)
        if (node.flags and OPENS_KEYBOARD == 0) return hideEditor()
        val changed = editor !== surface
        if (changed) {
            editor = surface
            reveal = FieldFocus(row.node, row.generation)
        }
        if (changed || tap) {
            // Android can replace the keyboard while the page keeps the focus.
            if (changed || connection?.composing != true) {
                connection?.retire()
                ime?.restartInput(this)
            }
            post {
                if (editor === surface && isFocused && hasWindowFocus()) ime?.showSoftInput(this, 0)
            }
        }
        reveal?.let { page.revealField(it) }
    }

    internal fun leaveEditor(surface: ExactAppSurface) {
        if (surface !== tapped) return
        tapped = null
        hideEditor()
    }

    private fun hideEditor() {
        if (editor == null) return
        connection?.retire()
        editor = null
        reveal = null
        ime?.restartInput(this)
        post {
            if (editor == null && rootView.findFocus()?.onCheckIsTextEditor() != true)
                ime?.hideSoftInputFromWindow(windowToken, 0)
        }
    }

    override fun onCheckIsTextEditor() = editor != null || super.onCheckIsTextEditor()

    override fun onCreateInputConnection(info: EditorInfo): InputConnection? {
        val target = editor ?: return super.onCreateInputConnection(info)
        connection?.retire()
        info.inputType = InputType.TYPE_CLASS_TEXT
        info.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_FULLSCREEN or
            EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        info.initialSelStart = 0
        info.initialSelEnd = 0
        return Connection(target).also { connection = it }
    }

    /** Only the uncommitted text belongs to Android. The drawer owns the document and its cursor. */
    private inner class Connection(val target: ExactAppSurface) : BaseInputConnection(this@SurfaceKeyboard, true) {
        private var draft = ""
        private var anchor = 0
        private var cursor = 0
        private var from = -1
        private var to = -1
        private val current get() = connection === this
        val composing get() = draft.isNotEmpty()

        fun retire() {
            if (!current) return
            if (draft.isNotEmpty()) ExactSurfaceText.text(target, "", -1, -1)
            draft = ""
            anchor = 0
            cursor = 0
            from = -1
            to = -1
            connection = null
        }

        override fun closeConnection() {
            retire()
            super.closeConnection()
        }

        override fun getTextBeforeCursor(length: Int, flags: Int): String {
            val end = minOf(anchor, cursor)
            return draft.substring(end - length.coerceIn(0, end), end)
        }

        override fun getTextAfterCursor(length: Int, flags: Int): String {
            val start = maxOf(anchor, cursor)
            return draft.substring(start, start + length.coerceIn(0, draft.length - start))
        }

        override fun setSelection(start: Int, end: Int): Boolean {
            if (!current || start !in 0..draft.length || end !in 0..draft.length) return false
            anchor = start
            cursor = end
            ime?.updateSelection(page, anchor, cursor, from, to)
            return true
        }

        private fun mark(text: String, start: Int, end: Int): Boolean {
            if (!current || !ExactSurfaceText.text(target, text, start, end)) return false
            draft = if (start < 0) "" else text
            from = start
            to = end
            return true
        }

        override fun setComposingRegion(start: Int, end: Int): Boolean {
            val low = minOf(start, end).coerceIn(0, draft.length)
            val high = maxOf(start, end).coerceIn(0, draft.length)
            if (low == high) return finishComposingText()
            return mark(draft, low, high) && setSelection(anchor, cursor)
        }

        override fun setComposingText(text: CharSequence, position: Int): Boolean {
            val start = from.coerceAtLeast(0)
            val next = draft.replaceRange(start, to.coerceAtLeast(0), text)
            val end = start + text.length
            if (next.isEmpty()) return commitText("", 1)
            val at = if (position > 0) end.toLong() + position - 1 else start.toLong() + position
            val caret = at.coerceIn(0, next.length.toLong()).toInt()
            return mark(next, start, end) && setSelection(caret, caret)
        }

        override fun commitText(text: CharSequence, position: Int): Boolean {
            val next = if (from < 0) text.toString() else draft.replaceRange(from, to, text)
            return mark(next, -1, -1) && setSelection(0, 0)
        }

        override fun finishComposingText() =
            current && (draft.isEmpty() || mark(draft, -1, -1) && setSelection(0, 0))

        override fun deleteSurroundingText(before: Int, after: Int) =
            current && ExactSurfaceText.delete(target, before, after, false)

        override fun deleteSurroundingTextInCodePoints(before: Int, after: Int) =
            current && ExactSurfaceText.delete(target, before, after, true)

        override fun performEditorAction(action: Int) = finishComposingText() && commitText("\n", 1)

        override fun sendKeyEvent(event: KeyEvent): Boolean {
            if (!current) return false
            val up = event.action == KeyEvent.ACTION_UP
            return when (event.keyCode) {
                KeyEvent.KEYCODE_DEL -> up || deleteSurroundingTextInCodePoints(1, 0)
                KeyEvent.KEYCODE_FORWARD_DEL -> up || deleteSurroundingTextInCodePoints(0, 1)
                KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> up || performEditorAction(0)
                else -> super.sendKeyEvent(event)
            }
        }
    }

    private companion object {
        const val OPENS_KEYBOARD = 1 shl 8
    }
}
