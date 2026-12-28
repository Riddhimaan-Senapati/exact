package android.content

import android.net.Uri

class Intent(val action: String, val data: Uri? = null) {
    companion object {
        const val FLAG_GRANT_READ_URI_PERMISSION = 1
        const val ACTION_PICK = "android.intent.action.PICK"
    }

    var flags = 0
    fun resolveActivity(pm: android.content.pm.PackageManager) =
        if (if (action == ACTION_PICK) pm.gallery else pm.picker) "handler" else null
    var type: String? = null
        private set

    fun setType(value: String) = apply { type = value }
}


class ContentResolver {
    var mime = "image/png"
    fun getType(uri: Uri) = mime
}
open class Context {
    val packageName = "dev.example.picker"
    val packageManager = android.content.pm.PackageManager()
    val contentResolver = android.content.ContentResolver()
}
