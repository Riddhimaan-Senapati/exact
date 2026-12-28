package exact.local.shake

import android.app.Activity
import android.app.Application
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Bundle
import android.os.SystemClock
import android.widget.CheckBox
import exact.android.ExactModule
import exact.android.ExactModuleContext
import exact.android.ExactNativeEvents
import exact.android.ExactNativeFactory
import exact.android.ExactNativeInstance

fun exactModule(context: ExactModuleContext): ExactModule = object : ExactModule(context) {
    override val views = mapOf(
        "shake-toggle" to ExactNativeFactory { module, _, events ->
            Toggle(module.context, events)
        },
    )
}

private class Toggle(private val context: ExactModuleContext, events: ExactNativeEvents) :
    ExactNativeInstance(events), Application.ActivityLifecycleCallbacks {
    private val activity = context.androidContext as Activity
    private val manager = activity.getSystemService(SensorManager::class.java)
    private var listening: SensorEventListener? = null
    private var shown = false
    private var paused = false
    private var retired = false

    override val view: CheckBox = object : CheckBox(activity) {
        override fun onVisibilityAggregated(visible: Boolean) {
            super.onVisibilityAggregated(visible)
            shown = visible
            sync()
        }

        override fun onWindowFocusChanged(focused: Boolean) {
            super.onWindowFocusChanged(focused)
            sync()
        }
    }

    init {
        activity.registerActivityLifecycleCallbacks(this)
        view.text = "Shake to roll"
        view.setOnCheckedChangeListener { _, _ -> sync() }
    }

    override fun setProps(props: Map<String, String>) {}

    private fun refuse(reason: String) {
        view.isChecked = false
        view.text = if (reason == "denied") "Shake denied" else "Shake unavailable"
        events.event("unavailable", reason)
    }

    private fun sync() {
        if (retired || paused || !shown || !view.hasWindowFocus() || !view.isChecked) {
            val old = listening ?: return
            listening = null
            manager?.unregisterListener(old)
            return
        }
        if (listening != null) return
        if (!context.wantsShake()) return refuse("inactive")
        val listener = object : SensorEventListener {
            private val shake = Shake(SystemClock.elapsedRealtimeNanos())
            override fun onSensorChanged(event: SensorEvent) {
                if (listening === this && shake.sample(event.timestamp, event.values) && !context.sendShake()) {
                    refuse("inactive")
                }
            }

            override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) {}
        }
        try {
            val sensor = manager?.getDefaultSensor(Sensor.TYPE_ACCELEROMETER)
            if (sensor == null || !manager.registerListener(listener, sensor, SensorManager.SENSOR_DELAY_GAME)) {
                return refuse("unavailable")
            }
            listening = listener
            view.text = "Shake to roll"
        } catch (_: SecurityException) {
            refuse("denied")
        }
    }

    override fun destroy() {
        if (retired) return
        retired = true
        sync()
        view.setOnCheckedChangeListener(null)
        activity.unregisterActivityLifecycleCallbacks(this)
    }

    override fun onActivityPaused(a: Activity) {
        if (a !== activity) return
        paused = true
        sync()
    }

    override fun onActivityResumed(a: Activity) {
        if (a !== activity) return
        paused = false
        sync()
    }

    override fun onActivityCreated(a: Activity, state: Bundle?) {}
    override fun onActivityStarted(a: Activity) {}
    override fun onActivityStopped(a: Activity) = onActivityPaused(a)
    override fun onActivitySaveInstanceState(a: Activity, state: Bundle) {}
    override fun onActivityDestroyed(a: Activity) {
        if (a === activity) destroy()
    }
}
