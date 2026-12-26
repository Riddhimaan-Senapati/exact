@file:Suppress("UNUSED_PARAMETER")
package exact.android

import android.content.Context
import java.nio.ByteBuffer

internal const val TIME_PICKERS = false

internal fun readTime(node: SceneNode, buf: ByteBuffer): Nothing = error("unexpected time")
internal fun SceneState.followClock(context: Context) = false
