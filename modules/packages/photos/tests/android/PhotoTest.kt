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
    val activity = Activity()
    val host = LocalCalls(activity)
    host.resumeCalls()
    // Supply the lease and press that normally arrive over JNI.
    @Suppress("UNCHECKED_CAST")
    val leases = LocalCalls::class.java.getDeclaredField("leases").apply { isAccessible = true }
        .get(host) as MutableMap<Long, ExactModuleContext>
    val authorize = LocalCalls::class.java.declaredMethods.single { it.name == "authorize" }
        .apply { isAccessible = true }
    val args = Answer().apply { list(emptyList<Unit>(), 0) {} }.finish()
    var ticket = 0L
    var picker = true
    suspend fun pick(uri: String?, grant: Boolean = true): Result<Pair<String, String>> = runCatching {
        val id = ++ticket
        val context = ExactModuleContext(activity, postMainHook = { it() })
        leases[id] = context
        authorize.invoke(host, id, id, 0L, context, calls.presentation("local/@exact/photos", "pickMedia")!!)
        activity.launch = { intent, code ->
            if (picker) {
                check(intent.action == "android.provider.action.PICK_IMAGES" && intent.type == "image/*")
            } else {
                check(intent.action == Intent.ACTION_PICK)
                check(intent.data.toString() == "content://media/external/images/media")
            }
            val result = uri?.let { Intent("done", Uri(it)).apply { flags = if (grant) 1 else 0 } }
            check(host.activityResult(code, if (result == null) Activity.RESULT_CANCELED else Activity.RESULT_OK, result))
        }
        try {
            val bytes = calls.invoke(context, "local/@exact/photos", "pickMedia", args) { _, _, _, _ -> error("view") }
            val value = Arguments(bytes)
            value.list(64) { value.record(2) { value.text() to value.text() } }.single().also { value.end() }
        } finally {
            leases.remove(id)
            context.close()
        }
    }

    val photo = "content://media/picker/0/com.android.providers.media.photopicker/media/72"
    val cloud = "content://media/picker/10/cloud.example/media/photo_72"
    val gallery = "content://gallery.example/image/53"
    val own = "content://dev.example.files/private"
    val failures = mutableListOf<String>()
    suspend fun expect(uri: String?, error: String? = null, grant: Boolean = true) {
        val result = pick(uri, grant)
        val ok = if (error == null) result.getOrNull() == (uri to "image")
            else (result.exceptionOrNull() as? ExactCallFailure)?.code == error
        if (!ok) failures.add("$uri expected $error, got $result")
    }

    expect(null, "Cancelled")
    expect(photo)
    expect(cloud)
    expect(cloud.replace("/picker/", "/picker_get_content/"))
    for (bad in listOf(own, "file:///private", "content://other/private", "$photo/../9")) {
        expect(bad, "InvalidPhoto")
    }
    picker = false
    activity.packageManager.picker = false
    expect(gallery)
    activity.packageManager.gallery = false
    expect(null, "Unavailable")
    activity.packageManager.gallery = true
    activity.packageManager.picker = true
    Build.VERSION.SDK_INT = 29
    expect(gallery)
    expect(own, "InvalidPhoto")
    expect("file:///private", "InvalidPhoto")
    expect("content://media/external/images/media/53", "InvalidPhoto", grant = false)
    activity.contentResolver.mime = "video/mp4"
    expect("content://media/external/images/media/53", "InvalidPhoto")
    activity.contentResolver.mime = "image/jpeg"
    Build.VERSION.SDK_INT = 30
    android.os.ext.SdkExtensions.version = 1
    expect(gallery)
    android.os.ext.SdkExtensions.version = 2
    picker = true
    expect(photo)
    host.closeCalls()
    check(failures.isEmpty()) { failures.joinToString("\n") }
}
