package exact.modules.exact_photos

import android.app.Activity
import android.content.Intent
import android.os.Build
import android.os.ext.SdkExtensions
import android.provider.MediaStore
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext

private val pickerUri = Regex("content://media/picker(?:_get_content)?/[0-9]+/[^/?#]+/media/[^/?#]+")

internal suspend fun pickMedia(context: ExactModuleContext): List<PhotoAsset> {
    val app = checkNotNull(context.androidContext)
    val packages = app.packageManager
    val supportsPicker = Build.VERSION.SDK_INT >= 33 ||
        (Build.VERSION.SDK_INT >= 30 && SdkExtensions.getExtensionVersion(30) >= 2)
    val picker = if (supportsPicker) Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*")
        .takeIf { it.resolveActivity(packages) != null } else null
    val intent = picker ?: Intent(Intent.ACTION_PICK, MediaStore.Images.Media.EXTERNAL_CONTENT_URI)
        .takeIf { it.resolveActivity(packages) != null }
        ?: throw ExactCallFailure("Unavailable", "No photo picker or gallery is installed.")
    val result = context.present(intent)
    if (result.resultCode == Activity.RESULT_CANCELED) {
        throw ExactCallFailure("Cancelled", "The photo picker was closed without a selection.")
    }
    fun invalid(): Nothing = throw ExactCallFailure("InvalidPhoto", "Choose a photo from the system gallery.")
    if (result.resultCode != Activity.RESULT_OK) invalid()
    val data = result.data ?: invalid()
    val uri = data.data ?: invalid()
    val id = uri.toString()
    val authority = uri.authority?.substringAfterLast('@') ?: invalid()
    if (uri.scheme != "content" || authority.isEmpty() || id.toByteArray().size > 256) invalid()
    @Suppress("DEPRECATION")
    if (packages.resolveContentProvider(authority, 0)?.packageName == app.packageName) invalid()
    if (picker != null) {
        if (!pickerUri.matches(id) || id.substringAfterLast('/') in listOf(".", "..")) invalid()
    } else {
        if (data.flags and Intent.FLAG_GRANT_READ_URI_PERMISSION == 0) invalid()
        if (app.contentResolver.getType(uri)?.startsWith("image/") != true) invalid()
    }
    return listOf(PhotoAsset(id = id, kind = "image"))
}
