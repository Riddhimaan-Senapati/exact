package exact.android

import android.content.Intent

internal inline fun ExactActivity.prepareLaunch(entry: String, ready: (String, Intent?) -> Unit) {
    ready(entry, null)
}
