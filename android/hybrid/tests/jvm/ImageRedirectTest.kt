package exact.android

import android.content.Context
import android.content.ContextWrapper
import exact.android.images.ImageStore
import java.awt.image.BufferedImage
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.Collections
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import javax.imageio.ImageIO

/** A picture whose address redirects (LLP 1240.003 D1). */
internal object ImageRedirectTest {
    private val png = ByteArrayOutputStream().also {
        ImageIO.write(BufferedImage(40, 30, BufferedImage.TYPE_INT_RGB), "png", it)
    }.toByteArray()

    /** Leads on to the address in `to`, and answers any other request with a picture. */
    private class Redirects : HttpBackend {
        val asked: MutableList<String> = Collections.synchronizedList(ArrayList())

        override fun execute(
            method: String,
            url: String,
            headers: List<Pair<String, String>>,
            body: ByteArray,
            maxBytes: Int,
            priority: Int,
            onDone: (HttpReply) -> Unit,
        ): HttpCallHandle {
            asked += url
            val next = when {
                "?to=" in url -> url.substringAfter("?to=")
                "/loop/" in url -> "https://a.test/loop/${url.substringAfterLast('/').toInt() + 1}"
                else -> null
            }
            val fresh = listOf("Cache-Control" to "max-age=600")
            onDone(if (next == null) HttpReply(200, fresh, png) else HttpReply(0, emptyList(), null, redirect = next))
            return object : HttpCallHandle {
                override fun cancel() {}
            }
        }
    }

    /** The addresses that a new process asks for to show [url], and whether it shows it. */
    private fun show(root: File, url: String): Pair<List<String>, Boolean> {
        val context: Context = object : ContextWrapper(null) {
            override fun getCacheDir(): File = root
            override fun getFilesDir(): File = File(root, "files")
        }
        val backend = Redirects()
        val transport = HttpTransport(backend, false)
        val ready = LinkedBlockingQueue<Unit>()
        val store = ImageStore(context, context.assets, transport, { it }) { ready.add(Unit) }
        try {
            store.getOrFetch(url, 32, 32)
            val delivered = ready.poll(if (backend.asked.isEmpty()) 5 else 2, TimeUnit.SECONDS) != null
            return backend.asked.toList() to (delivered && store.getOrFetch(url, 32, 32) != null)
        } finally {
            store.shutdown()
            transport.shutdown()
        }
    }

    @JvmStatic
    fun main(args: Array<String>) {
        val root = Files.createTempDirectory("image-redirect").toFile()
        try {
            val far = "https://b.test/photo.png"
            val moved = "https://a.test/cover?to=$far"
            // The second process asks again, because the redirect can lead elsewhere by then.
            repeat(2) { check(show(root, moved) == listOf(moved, far) to true) { "redirect $it" } }
            check(show(root, far) == listOf(far) to true)
            val plain = "https://a.test/cover?to=http://b.test/photo.png"
            check(show(root, plain) == listOf(plain) to false) { "a redirect left https" }
            val (asked, shown) = show(root, "https://a.test/loop/0")
            check(asked == (0..5).map { "https://a.test/loop/$it" } && !shown) { "$asked" }
        } finally {
            root.deleteRecursively()
        }
    }
}
