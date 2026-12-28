package android.provider

import android.net.Uri

object MediaStore {
    const val ACTION_PICK_IMAGES = "android.provider.action.PICK_IMAGES"

    object Images {
        object Media {
            val EXTERNAL_CONTENT_URI = Uri("content://media/external/images/media")
        }
    }
}
