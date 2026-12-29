package exact.local.kv_storage

import android.system.Os
import android.util.Base64
import exact.android.ExactModuleContext
import java.io.File
import java.io.RandomAccessFile
import java.nio.charset.StandardCharsets
import java.util.concurrent.ConcurrentHashMap

private class SessionValues : AutoCloseable {
    val map = ConcurrentHashMap<String, String>()
    override fun close() { map.clear() }
}

private fun ExactModuleContext.sessionValues() =
    service(SessionValues::class.java) { SessionValues() }

private val KEY_PATTERN = Regex("[A-Za-z0-9_-][A-Za-z0-9._:-]{0,190}")

private fun File.item(key: String): File {
    require(key.matches(KEY_PATTERN))
    val encoded = Base64.encodeToString(
        key.toByteArray(StandardCharsets.UTF_8),
        Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP,
    )
    val file = File(this, "$encoded.kv")
    require(file.canonicalFile == file && (!file.exists() || file.isFile))
    return file
}

private fun decodeKey(fileName: String): String? {
    if (!fileName.endsWith(".kv")) return null
    val raw = fileName.dropLast(3)
    return runCatching {
        String(Base64.decode(raw, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP), StandardCharsets.UTF_8)
    }.getOrNull()
}

private fun <T> persistent(context: ExactModuleContext, use: (File) -> T): T {
    val app = checkNotNull(context.androidContext).applicationContext
    val root = File(app.filesDir.canonicalFile, "source-kv")
    return synchronized(app) {
        check(root.canonicalFile == root && (root.mkdirs() || root.isDirectory))
        RandomAccessFile(File(root, ".lock"), "rw").use { lock ->
            lock.channel.lock().use { use(root) }
        }
    }
}

suspend fun getItem(context: ExactModuleContext, key: String, persistent: Boolean): String? {
    if (!persistent) return context.sessionValues().map[key]
    return persistent(context) { root ->
        val item = root.item(key)
        if (item.exists()) item.readText(StandardCharsets.UTF_8) else null
    }
}

suspend fun setItem(
    context: ExactModuleContext, key: String, value: String, persistent: Boolean
): Boolean {
    if (!persistent) {
        context.sessionValues().map[key] = value
        return true
    }
    return persistent(context) { root ->
        val item = root.item(key)
        val next = File.createTempFile(".next", null, root)
        try {
            next.outputStream().use { output ->
                output.write(value.toByteArray(StandardCharsets.UTF_8))
                output.fd.sync()
            }
            Os.rename(next.path, item.path)
            true
        } finally {
            next.delete()
        }
    }
}

suspend fun removeItem(context: ExactModuleContext, key: String, persistent: Boolean): Boolean {
    if (!persistent) return context.sessionValues().map.remove(key) != null
    return persistent(context) { root ->
        val item = root.item(key)
        if (!item.exists()) false else item.delete().also { check(it) }
    }
}

suspend fun listKeys(context: ExactModuleContext, prefix: String, persistent: Boolean): List<String> {
    if (!persistent) {
        return context.sessionValues().map.keys.filter { it.startsWith(prefix) }.sorted()
    }
    return persistent(context) { root ->
        checkNotNull(root.list()).mapNotNull { name ->
            val key = decodeKey(name) ?: return@mapNotNull null
            if (key.startsWith(prefix) && runCatching { root.item(key).isFile }.getOrDefault(false)) key else null
        }.sorted()
    }
}
