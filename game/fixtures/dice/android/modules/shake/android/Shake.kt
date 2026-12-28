package exact.local.shake

/** Two strong accelerations in opposite directions, then half a second of quiet. */
internal class Shake(since: Long) {
    private var last = since
    private var first = 0L
    private var calibrated = false
    private val gravity = FloatArray(3)
    private val direction = FloatArray(3)
    private var quietUntil = 0L

    fun sample(at: Long, values: FloatArray): Boolean {
        if (at <= last) return false
        val elapsed = at - last
        last = at
        val x = values[0] - gravity[0]
        val y = values[1] - gravity[1]
        val z = values[2] - gravity[2]
        val strength = x * x + y * y + z * z
        // Follow gravity slowly at rest. The opposite peak of a vertical
        // shake can itself read close to 1 g for a few samples.
        val (a, b, c) = values
        if (a * a + b * b + c * c in 64f..121f) {
            val weight = if (calibrated) (elapsed / 250_000_000f).coerceAtMost(0.25f) else 1f
            for (i in 0..2) gravity[i] += weight * (values[i] - gravity[i])
            calibrated = true
        }
        if (!strength.isFinite() || strength < 15f * 15f) return false
        if (at < quietUntil) {
            quietUntil = at + 500_000_000
            return false
        }
        if (first == 0L || at - first > 350_000_000) {
            first = at
            direction[0] = x
            direction[1] = y
            direction[2] = z
            return false
        }
        if (at - first < 50_000_000 || x * direction[0] + y * direction[1] + z * direction[2] >= 0) return false
        first = 0
        quietUntil = at + 500_000_000
        return true
    }
}
