package android.content

import android.net.Uri

class Intent(val action: String, val data: Uri? = null) {
    companion object {
        const val ACTION_PICK = "android.intent.action.PICK"
    }

    var type: String? = null
        private set

    fun setType(value: String) = apply { type = value }
}
