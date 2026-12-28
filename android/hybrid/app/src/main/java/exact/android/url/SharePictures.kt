package exact.android

import android.content.ClipData
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.MatrixCursor
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.util.Log
import java.io.File
import java.io.FileNotFoundException
import java.util.UUID
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import kotlin.math.roundToInt

private const val PNG = "image/png"
private const val LIFETIME_MS = 60 * 60 * 1000L
private const val MAX_PIXELS = 8 * 1024 * 1024L

private class ShareCanvas(bitmap: Bitmap) : Canvas(bitmap) {
    var complete = true
}

/** Only a missing image that would paint into the picture can spoil it. */
@Suppress("DEPRECATION")
internal fun Canvas.missingShareImage(width: Float, height: Float) {
    if (this is ShareCanvas && !quickReject(0f, 0f, width, height, Canvas.EdgeType.AA)) complete = false
}

/** Draw only the requested subtree. A screenshot could include an unrelated view above it. */
internal fun ExactCanvasView.sharePicture(node: SceneNode, remaining: Long): Bitmap {
    check(scene.walkScrollChain(node, renderRootOverride) {
        val transform = gestureTransform(it.id)
        check(it.foundOpacity(transform) > 0f && transform?.collapsed != true)
    })
    val (x, y) = scene.origin(node)
    check(scene.isInView(node, x, y) && scene.isCanvasOnly(node))
    val w = (node.shownWidth * density).roundToInt()
    val h = (node.shownHeight * density).roundToInt()
    check(w > 0 && h > 0 && w.toLong() * h <= remaining)
    val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    try {
        val canvas = ShareCanvas(bitmap)
        withLooks { drawNodeBody(canvas, node, w.toFloat(), h.toFloat(), childrenCanCache = false) }
        check(canvas.complete)
        return bitmap
    } catch (failure: RuntimeException) {
        bitmap.recycle()
        throw failure
    }
}

private fun Context.shareDirectory() = File(cacheDir, "exact-share")

private fun Context.encodePictures(images: List<Bitmap>): Intent {
    val folder = shareDirectory()
    check(folder.isDirectory || folder.mkdirs())
    val cutoff = System.currentTimeMillis() - LIFETIME_MS
    folder.listFiles()?.forEach { if (it.lastModified() < cutoff) it.delete() }
    val uris = ArrayList<Uri>()
    val files = ArrayList<File>()
    try {
        for (image in images) {
            val file = File(folder, "${UUID.randomUUID()}.png")
            check(file.createNewFile())
            files.add(file)
            file.outputStream().use { check(image.compress(Bitmap.CompressFormat.PNG, 100, it)) }
            uris.add(Uri.Builder().scheme("content").authority("$packageName.exact.share").appendPath(file.name).build())
        }
        val send = if (uris.size == 1) {
            Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, uris.first())
        } else {
            Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
        }
        send.clipData = ClipData("Pictures", arrayOf(PNG), ClipData.Item(uris.first())).apply {
            for (i in 1 until uris.size) addItem(ClipData.Item(uris[i]))
        }
        return send.setType(PNG).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    } catch (failure: Exception) {
        files.forEach { it.delete() }
        throw failure
    }
}

open class ShareActivity : CaptureActivity() {
    internal val pictureWriter = ThreadPoolExecutor(1, 1, 5, TimeUnit.SECONDS, LinkedBlockingQueue())
        .apply { allowCoreThreadTimeOut(true) }

    override fun onDestroy() {
        pictureWriter.shutdown()
        super.onDestroy()
    }
}

/** Queue links and pictures together so an encode off the UI thread cannot reorder a launch. */
internal fun ExactActivity.prepareLaunch(entry: String, ready: (String, Intent?) -> Unit) {
    val images = ArrayList<Bitmap>()
    val text = try {
        if (entry.startsWith('\u0001')) {
            val end = entry.indexOf('\u0000')
            val targets = entry.substring(1, end).split(',')
            check(targets.first().toLong() == scene.revision && targets.size in 2..17)
            var remaining = MAX_PIXELS
            for (i in 1 until targets.size) {
                val node = checkNotNull(scene.nodeById(targets[i].toInt()))
                val view = dialogHost.sheetCanvasFor(node) ?: canvasView
                check(view.isShown && dialogHost.isExposed(view.renderRootOverride))
                val image = view.sharePicture(node, remaining)
                images.add(image)
                remaining -= image.width.toLong() * image.height
            }
            entry.substring(end)
        } else entry
    } catch (_: RuntimeException) {
        images.forEach { it.recycle() }
        Log.w("Exact", "Share refused. Choose a visible, fully drawn element within the picture size limit.")
        return
    }
    try {
        pictureWriter.execute {
            try {
                if (pictureWriter.isShutdown) return@execute
                val send = if (images.isEmpty()) null else encodePictures(images)
                postOwnerResult { ready(text, send) }
            } catch (_: Exception) {
                Log.w("Exact", "Share refused. Could not save the picture. Check free space.")
            } finally {
                images.forEach { it.recycle() }
            }
        }
    } catch (_: RejectedExecutionException) {
        images.forEach { it.recycle() }
    }
}

/** Android may alias the cache directory. Resolve that alias before checking the file. */
internal fun File.sharedPicture(name: String): File? {
    if (!name.matches(Regex("[0-9a-f-]{36}\\.png"))) return null
    val file = File(canonicalFile, name)
    return file.takeIf {
        it.isFile && it.canonicalFile == it && System.currentTimeMillis() - it.lastModified() <= LIFETIME_MS
    }
}

class ShareProvider : ContentProvider() {
    override fun onCreate() = true

    private fun picture(uri: Uri): File? {
        val app = checkNotNull(context)
        if (uri.scheme != "content" || uri.authority != "${app.packageName}.exact.share") return null
        val name = uri.pathSegments.singleOrNull() ?: return null
        return app.shareDirectory().sharedPicture(name)
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw FileNotFoundException()
        return ParcelFileDescriptor.open(picture(uri) ?: throw FileNotFoundException(), ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun getType(uri: Uri) = PNG

    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, args: Array<out String>?, order: String?): MatrixCursor? {
        val file = picture(uri) ?: return null
        val columns = (projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE))
            .filter { it == OpenableColumns.DISPLAY_NAME || it == OpenableColumns.SIZE }
        if (columns.isEmpty()) return null
        return MatrixCursor(columns.toTypedArray()).apply {
            val row = newRow()
            for (column in columns) row.add(if (column == OpenableColumns.SIZE) file.length() else "Picture.png")
        }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri = throw UnsupportedOperationException()
    override fun delete(uri: Uri, selection: String?, args: Array<out String>?): Int = throw UnsupportedOperationException()
    override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<out String>?): Int = throw UnsupportedOperationException()
}
