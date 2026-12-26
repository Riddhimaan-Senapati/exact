@file:Suppress("UNUSED_PARAMETER")
package exact.android

import android.view.View

// KEYFRAMES guards each call.
internal const val KEYFRAMES = false

internal fun playKeyframes(handle: Long, key: Long, wire: String?, now: Double, still: Boolean) {}
internal fun GestureController.showsKeyframes(view: View, node: SceneNode) = true
