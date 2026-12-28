package exact.android

import android.graphics.Canvas
import android.graphics.Paint
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** The lines of a text in colours of their own, on a canvas that records what it draws. */
object TextLineInkTest {
    private const val BLACK = 0xff000000.toInt()
    private const val GREEN = 0xff00ff00.toInt()
    private const val RED = 0xffff0000.toInt()

    private val measurer = TextMeasurer(1f)
    private val scene = SceneState()

    /** What a drawing shows, in its order: letters, and lines with their first and last pixel. */
    private class Recorder : Canvas() {
        val shown = mutableListOf<String>()

        private fun colour(paint: Paint) = when (paint.color) {
            BLACK -> "black"
            GREEN -> "green"
            RED -> "red"
            else -> if (paint.color ushr 24 == 0) null else paint.color.toString(16)
        }

        override fun drawText(text: String, x: Float, y: Float, paint: Paint) {
            shown.add("${colour(paint) ?: return} $text at ${y.toInt()}")
        }

        override fun drawRect(left: Float, top: Float, right: Float, bottom: Float, paint: Paint) {
            shown.add("${colour(paint) ?: return} ${left.toInt()}..${right.toInt()} at ${top.toInt()}")
        }
    }

    /** A black text whose own paint draws the lines in [flags]. */
    private fun text(id: Int, words: String, flags: Int, inks: LineInks?) = SceneNode(id).apply {
        kind = KIND_TEXT
        text = words
        textFlags = 16 or flags
        textColor = BLACK
        lineInks = inks
        scene.nodes[id] = this
    }

    private fun drawn(draw: (Canvas) -> Unit) = Recorder().also(draw).shown

    private fun same(expected: Any?, actual: Any?, label: String) {
        if (expected != actual) throw AssertionError("$label: expected <$expected>, got <$actual>")
    }

    private fun primitives() = CanvasPrimitives(
        1f, measurer, unsafe.allocateInstance(ExactVectorRenderer::class.java) as ExactVectorRenderer, ExactThemeState(),
    )

    private fun decoded() {
        fun read(alignment: Int, vararg inks: Int) = text(9, "", 0, LineInks(1, 1)).also {
            it.textAlign = alignment
            val bytes = ByteBuffer.allocate(inks.size * 4).order(ByteOrder.LITTLE_ENDIAN)
            for (ink in inks) bytes.putInt(ink)
            bytes.flip()
            it.readLineInks(bytes)
        }
        val both = read(0x12, GREEN, RED)
        same(LineInks(GREEN, RED) to 2, both.lineInks to both.textAlign, "two colours")
        same(null, read(2).lineInks, "the colours leave with their declaration")
        same(listOf(3, 0, 2, 1), listOf(null, LineInks(1, 1), LineInks(1, 0), LineInks(0, 1)).map { it.plain }, "other lines")
    }

    private fun paragraph() {
        val paragraph = text(1, "", 0, null)
        // The link has a line of its own, in its own colour, which its paint draws.
        val runs = listOf(
            text(2, "read ", 0, LineInks(GREEN, 0)), text(3, "link", 4, null), text(4, "old", 0, LineInks(GREEN, RED)),
        )
        for (run in runs) run.parentId = 1
        paragraph.children = IntArray(runs.size) { runs[it].id }
        same(
            listOf(
                "green 0..50 at 18", "green 90..120 at 18",
                "black read  at 16", "black link at 16", "black 50..90 at 18", "black old at 16",
                "red 90..120 at 11",
            ),
            drawn { primitives().drawParagraph(it, scene, paragraph, 400f, BLACK) }, "a paragraph",
        )
    }

    private fun label() {
        val label = text(5, "sale", 8, LineInks(GREEN, 0))
        val node = drawn { primitives().drawTextFast(it, label, 400f, BLACK, scene) }
        same(listOf("green 0..40 at 18", "black sale at 16"), node, "a label on one line")
        label.lineInks = LineInks(1, RED)
        val struck = drawn { primitives().drawTextFast(it, label, 400f, BLACK, scene) }
        same(listOf("black sale at 16", "red 0..40 at 11"), struck, "a transparent underline")
    }

    @JvmStatic
    fun main(args: Array<String>) {
        decoded()
        paragraph()
        label()
        println("TextLineInkTest passed")
    }
}
