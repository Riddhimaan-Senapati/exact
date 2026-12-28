package exact.modules.exact_media

import android.graphics.SurfaceTexture
import android.view.TextureView
import android.widget.FrameLayout
import exact.android.ExactModule
import exact.android.ExactNativeEvents
import exact.modules.exact_media.photo.viewfinder

fun main() {
    val app = App()
    app.activity.granted.add("android.permission.CAMERA")
    val module = object : ExactModule(app.context) {}
    val events = ExactNativeEvents({ _, _ -> }, { _, _, _ -> })
    val finder = viewfinder(app.context).create(module, emptyMap(), events)
    val view = finder.view as FrameLayout
    view.onVisibilityAggregated(true)
    val preview = view.children.single() as TextureView
    val texture = SurfaceTexture()
    preview.surfaceTextureListener!!.onSurfaceTextureAvailable(texture, 360, 300)
    val opening = app.camera
    check(app.start()()?.isFailure == true && app.camera === opening)
    preview.surfaceTextureListener!!.onSurfaceTextureUpdated(texture)
    val camera = app.camera
    val picture = checkNotNull(camera.target)
    app.answer = false
    check(app.start()()?.exceptionOrNull() is exact.android.ExactPermissionDenied)
    check(app.asked == listOf("android.permission.RECORD_AUDIO") && camera.target === picture)
    app.answer = true
    app.start()()!!.getOrThrow()
    check(app.camera === camera) { "Recording opened another camera" }
    check(camera.targets.toSet() == setOf(picture, app.recorder.surface))
    app.call("takePhoto")()!!.getOrThrow()
    app.stop().getOrThrow()
    check(!camera.closed && camera.target === picture)
    app.start(lasts = 5000.0)()!!.getOrThrow()
    app.recorder.inform(android.media.MediaRecorder.MEDIA_RECORDER_INFO_MAX_DURATION_REACHED)
    check(camera.targets == listOf(picture))
    check(app.stop().getOrThrow().bytes == 4096L)

    app.start()()!!.getOrThrow()
    view.onVisibilityAggregated(false)
    check(camera.closed && app.recorder.state == "released")
    check(app.stop().getOrThrow().bytes == 4096L)
    view.onVisibilityAggregated(true)
    val next = view.children.single() as TextureView
    val listener = checkNotNull(next.surfaceTextureListener)
    listener.onSurfaceTextureAvailable(texture, 360, 300)
    listener.onSurfaceTextureUpdated(texture)
    val resumed = app.camera
    app.activity.granted.remove("android.permission.RECORD_AUDIO")
    app.context.permission = {
        view.onVisibilityAggregated(false)
        app.activity.granted.add(it)
        true
    }
    check(app.start()()?.isFailure == true)
    check(app.camera === resumed && resumed.closed)
    finder.destroy()

    app.start()()!!.getOrThrow()
    check(app.camera !== camera && app.camera.id == "1")
    app.stop().getOrThrow()
    app.calls.close()
}
