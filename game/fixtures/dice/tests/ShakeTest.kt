package exact.local.shake

fun main() {
    val shake = Shake(0)
    fun sample(ms: Long, x: Float, y: Float = 0f, z: Float = 9.8f) =
        shake.sample(ms * 1_000_000, floatArrayOf(x, y, z))

    for (i in 1..360) {
        val angle = Math.toRadians(i.toDouble())
        check(!sample(i * 20L, (9.8 * kotlin.math.cos(angle)).toFloat(), 0f, (9.8 * kotlin.math.sin(angle)).toFloat()))
    }
    check(!sample(7240, 12f))
    check(!sample(7300, 23f))
    check(!sample(7320, -23f))
    check(!sample(7400, Float.NaN))
    check(!sample(7800, -23f))
    check(!sample(7820, -23f))
    check(sample(7900, 23f))
    for (i in 1..10) check(!sample(7900 + i * 80L, if (i % 2 == 0) 23f else -23f))
    check(!sample(9300, 0f, -22f))
    check(sample(9400, 0f, 22f))
    val resumed = Shake(9_500_000_000)
    check(!resumed.sample(9_400_000_000, floatArrayOf(0f, 0f, 30f)))
    check(!resumed.sample(9_600_000_000, floatArrayOf(0f, 0f, -30f)))
    // The accelerometer includes gravity even when the motion is vertical.
    for (axis in 0..2) for (sign in listOf(1, -1)) {
        val motion = Shake(0)
        val events = (0..125).count { i ->
            val v = floatArrayOf(0f, 0f, 9.81f)
            if (i % 70 in 1..30) v[axis] += sign * (if (i % 10 < 5) 22f else -22f)
            motion.sample((i + 1) * 20_000_000L, v)
        }
        check(events == 2) { "axis $axis, sign $sign sent $events events" }
    }
}
