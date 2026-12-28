package exact.modules.exact_photos

import android.app.Activity
import android.content.Intent
import android.os.Build
import android.os.ext.SdkExtensions
import android.provider.MediaStore
import exact.android.ExactCallFailure
import exact.android.ExactModuleContext

internal suspend fun pickMedia(context: ExactModuleContext): List<PhotoAsset> {
    val picker = Build.VERSION.SDK_INT >= 33 ||
        (Build.VERSION.SDK_INT >= 30 && SdkExtensions.getExtensionVersion(30) >= 2)
    val intent = if (picker) Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*")
        else Intent(Intent.ACTION_PICK, MediaStore.Images.Media.EXTERNAL_CONTENT_URI)
    val result = context.present(intent)
    if (result.resultCode == Activity.RESULT_CANCELED) {
        throw ExactCallFailure("Cancelled", "The photo picker was closed without a selection.")
    }
    val id = result.data?.data?.toString()
    val path = if (picker) "picker/[0-9]+/com[.]android[.]providers[.]media[.]photopicker/media" else "external/images/media"
    if (result.resultCode != Activity.RESULT_OK || id == null || id.length > 256 || !Regex("content://media/$path/[0-9]+").matches(id)) {
        throw ExactCallFailure("InvalidPhoto", "Choose a photo from the system gallery.")
    }
    return listOf(PhotoAsset(id = id, kind = "image"))
}
