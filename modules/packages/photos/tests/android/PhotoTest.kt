package exact.android

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import exact.android.app.Answer
import exact.android.app.Arguments
import exact.android.app.GeneratedLocalCalls

internal typealias CommandTargets = Map<Pair<String, String>, Pair<Any, (String, Map<String, Any?>) -> Any?>>

internal interface OwnerGate {
    fun post(block: Runnable): Boolean
}

suspend fun main() {
    val calls = GeneratedLocalCalls()
    val context = ExactModuleContext()
    val args = Answer().apply { list(emptyList<Unit>(), 0) {} }.finish()
    suspend fun pick(uri: String?): Result<Pair<String, String>> = runCatching {
        context.launch = { intent ->
            if (Build.VERSION.SDK_INT == 29) {
                check(intent.action == Intent.ACTION_PICK)
                check(intent.data.toString() == "content://media/external/images/media")
            } else {
                check(intent.action == "android.provider.action.PICK_IMAGES" && intent.type == "image/*")
            }
            if (uri == null) ExactActivityResult(Activity.RESULT_CANCELED, null)
            else ExactActivityResult(Activity.RESULT_OK, Intent("done", Uri(uri)))
        }
        val bytes = calls.invoke(context, "local/@exact/photos", "pickMedia", args) { _, _, _, _ -> error("view") }
        val value = Arguments(bytes)
        value.list(64) { value.record(2) { value.text() to value.text() } }.single().also { value.end() }
    }

    val photo = "content://media/picker/0/com.android.providers.media.photopicker/media/72"
    check((pick(null).exceptionOrNull() as ExactCallFailure).code == "Cancelled")
    check(pick(photo).getOrThrow() == (photo to "image"))
    for (bad in listOf("content://other/private", "$photo/../9", photo.replace(".", "x"))) {
        check((pick(bad).exceptionOrNull() as ExactCallFailure).code == "InvalidPhoto")
    }

    Build.VERSION.SDK_INT = 29
    val gallery = "content://media/external/images/media/53"
    check(pick(gallery).getOrThrow() == (gallery to "image"))
    check((pick(photo).exceptionOrNull() as ExactCallFailure).code == "InvalidPhoto")
}
