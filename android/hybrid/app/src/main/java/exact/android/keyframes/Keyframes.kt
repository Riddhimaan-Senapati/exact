package exact.android

import android.view.View

internal const val KEYFRAMES = true

private object KeyframesNative {
    @JvmStatic external fun play(handle: Long, node: Long, wire: String, now: Double, still: Boolean): Boolean
}

/** Play a box's `animation` list over the styles of its slot, or stop it without a [wire]. */
internal fun playKeyframes(handle: Long, key: Long, wire: String?, now: Double, still: Boolean) =
    check(KeyframesNative.play(handle, key, wire.orEmpty(), now, still)) { "Invalid keyframes" }

/**
 * Whether [view] draws [node] now. An endless animation asks for no frames on a covered page, in a
 * dialog that another canvas draws, or behind another app. Its clock goes on, as in a browser.
 */
internal fun GestureController.showsKeyframes(view: View, node: SceneNode): Boolean {
    if (view.windowVisibility != View.VISIBLE) return false
    var at = node
    repeat(MAX_SCENE_DEPTH) {
        if (at.id == canvasRoot) return true
        if (at.isCovered || at.isDialogRoot) return false
        if (at.parentId == 0) return canvasRoot == 0
        at = scene.nodes[at.parentId] ?: return false
    }
    return false
}
