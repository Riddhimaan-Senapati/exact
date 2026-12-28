package exact.android

import android.animation.ValueAnimator
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.os.SystemClock
import java.nio.ByteBuffer
import kotlin.math.ceil
import kotlin.math.roundToInt

internal const val IMAGE_FADES = true

/** A picture that comes this soon after the first frame without it needs no fade. */
private const val AT_ONCE_MS = 50L

/** What an image shows until its own picture is ready, from `placeholder` and `fadeDuration`. */
internal class StandIn(val source: String, val fadeMs: Float) {
    /** The source of the image that the rest is about. */
    var url = ""
    /** When a frame first missed the picture, or 0. */
    var missedAt = 0L
    /** When the picture began to fade in, or 0. */
    var fadesFrom = 0L
    /** The stand-in as drawn last, kept for the fade also when the cache drops it. */
    var picture: Bitmap? = null

    fun settle() {
        missedAt = 0L
        fadesFrom = 0L
        picture = null
    }
}

open class ImageFadeHost : BorderHost() {
    internal val standIns = HashMap<SceneNode, StandIn>()
    internal val fading = ArrayList<Int>()
    internal val addPaint = Paint().apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.ADD) }
}

/** Until the picture is ready, the image is also a user of the stand-in, so the demand and the redraw reach it. */
private fun SceneState.useStandIn(node: SceneNode, source: String, uses: Boolean) {
    if (source.isEmpty() || source == node.imageUrl) return
    if (uses) {
        imageNodesByUrl.getOrPut(source) { HashSet() }.add(node.id)
    } else {
        val users = imageNodesByUrl[source] ?: return
        users.remove(node.id)
        if (users.isEmpty()) imageNodesByUrl.remove(source)
    }
}

internal fun SceneState.removeStandIn(node: SceneNode) {
    useStandIn(node, standIns.remove(node)?.source ?: return, false)
}

internal fun SceneState.readStandIn(node: SceneNode, buf: ByteBuffer) {
    if (buf.get(buf.position()).toInt() != 0x2e) return removeStandIn(node)
    buf.get()
    val fade = buf.float
    val source = readUtf8(buf)
    val last = standIns[node]
    if (last?.source == source && last.fadeMs == fade) return
    removeStandIn(node)
    standIns[node] = StandIn(source, fade)
    markEnclosingRowDirty(node.id)
}

/** Whether [url] is only the stand-in of [node], so its result is no news of the image. */
internal fun SceneState.standsIn(node: SceneNode, url: String) = url != node.imageUrl && standIns[node]?.source == url

/** Draws the rows of the fading images again. Each of them that still fades then asks for another frame. */
internal fun SceneState.stepFades() {
    for (id in fading) markEnclosingRowDirty(id)
    fading.clear()
}

/** Draws the picture of [node] if it is [ready], or its stand-in, or the one fading into the other. */
internal fun ExactCanvasView.drawFading(canvas: Canvas, node: SceneNode, ready: Bitmap?, w: Float, h: Float, rounded: Boolean) {
    val state = scene.standIns[node]
    if (state != null && state.url != node.imageUrl) {
        scene.useStandIn(node, state.source, false)
        state.settle()
        state.url = node.imageUrl
    }
    if (ready == null) {
        if (state == null) return
        state.fadesFrom = 0L
        if (state.missedAt == 0L) {
            state.missedAt = SystemClock.uptimeMillis()
            scene.useStandIn(node, state.source, true)
        }
        if (state.source.isNotEmpty()) {
            val fit = if (IMAGE_BLUR) scene.imageFit(node, density) else node.objectFit
            images.getOrFetch(state.source, ceil(node.width * density).toInt(), ceil(node.height * density).toInt(), fit)
                ?.let { state.picture = it }
        }
        state.picture?.let { primitives.drawFittedBitmap(canvas, it, node, w, h, rounded) }
        return
    }
    val shown = if (state == null) 1f else scene.shownPart(node, state)
    if (shown >= 1f) return primitives.drawFittedBitmap(canvas, ready, node, w, h, rounded)
    // The two parts add up to one, so nothing behind the image shows through on the way.
    val both = canvas.saveLayer(0f, 0f, w, h, null)
    state?.picture?.let {
        val under = canvas.saveLayerAlpha(0f, 0f, w, h, 255 - (shown * 255f).roundToInt())
        primitives.drawFittedBitmap(canvas, it, node, w, h, rounded)
        canvas.restoreToCount(under)
    }
    scene.addPaint.alpha = (shown * 255f).roundToInt()
    canvas.saveLayer(0f, 0f, w, h, scene.addPaint)
    primitives.drawFittedBitmap(canvas, ready, node, w, h, rounded)
    canvas.restoreToCount(both)
    scene.fading.add(node.id)
    postInvalidateOnAnimation()
}

/** How much of the ready picture this frame shows, from 0 to 1. */
private fun SceneState.shownPart(node: SceneNode, state: StandIn): Float {
    val now = SystemClock.uptimeMillis()
    if (state.missedAt != 0L) {
        useStandIn(node, state.source, false)
        val fades = state.fadeMs > 0f && now - state.missedAt >= AT_ONCE_MS && ValueAnimator.areAnimatorsEnabled()
        state.missedAt = 0L
        if (fades) state.fadesFrom = now
    }
    val part = if (state.fadesFrom == 0L) 1f else (now - state.fadesFrom) / state.fadeMs
    if (part >= 1f) state.settle()
    return part
}
