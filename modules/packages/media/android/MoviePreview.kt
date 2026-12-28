package exact.modules.exact_media.photo

import exact.android.ExactCallFailure
import exact.android.ExactModuleContext
import exact.modules.exact_media.MoviePreview

/** Bind the lens before the microphone prompt. The view can disappear during the prompt. */
internal fun moviePreview(context: ExactModuleContext, stop: () -> Unit): MoviePreview? {
    val finder = context.shutter().active ?: return null
    val preview = finder.live
    val camera = preview?.device
    val surface = preview?.target
    if (preview == null || camera == null || surface == null || !preview.ready) {
        throw ExactCallFailure("CameraUnavailable", "Wait for a live picture in the Viewfinder.")
    }
    check(preview.stopMovie == null) { "AlreadyRecording: wait for the preview to resume" }
    preview.stopMovie = stop
    return MoviePreview(camera, surface) { restore ->
        if (preview.stopMovie === stop) {
            preview.stopMovie = null
            if (restore && preview.target === surface) {
                try {
                    preview.configure(camera, surface)
                } catch (_: Exception) {
                    preview.fail("failed")
                }
            }
        }
    }
}
