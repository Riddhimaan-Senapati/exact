package android.app

import android.content.Intent

class Activity : android.content.Context() {
    companion object {
        const val RESULT_OK = -1
        const val RESULT_CANCELED = 0
    }

    fun finishActivity(code: Int): Unit = error("unexpected finish")
    fun requestPermissions(names: Array<String>, code: Int): Unit = error("unexpected prompt")
    val isFinishing = false
    val isDestroyed = false
    lateinit var launch: (Intent, Int) -> Unit
    fun startActivityForResult(intent: Intent, code: Int) = launch(intent, code)
}
