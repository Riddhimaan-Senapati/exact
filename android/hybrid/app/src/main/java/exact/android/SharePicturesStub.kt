package exact.android

import android.content.Intent
import android.graphics.Canvas

typealias ShareActivity = CaptureActivity

@Suppress("UNUSED_PARAMETER")
internal inline fun Canvas.missingShareImage(width: Float, height: Float) {}

internal inline fun ExactActivity.prepareLaunch(entry: String, ready: (String, Intent?) -> Unit) {
    ready(entry, null)
}
