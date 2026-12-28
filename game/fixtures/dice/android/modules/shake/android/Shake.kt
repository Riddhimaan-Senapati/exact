package exact.local.shake

/** Two strong accelerations in opposite directions, then half a second of quiet. */
internal class Shake(since: Long) {
    private var last = since
    private var first = 0L
    private val direction = FloatArray(3)
    private var quietUntil = 0L

    fun sample(at: Long, values: FloatArray): Boolean {
        if (at <= last) return false
        last = at
        val (x, y, z) = values
        // The accelerometer includes gravity. At rest the length is about 9.8 m/s².
        val strength = x * x + y * y + z * z
        if (!strength.isFinite() || strength < 18f * 18f) return false
        if (at < quietUntil) {
            quietUntil = at + 500_000_000
            return false
        }
        if (first == 0L || at - first > 350_000_000) {
            first = at
            values.copyInto(direction, endIndex = 3)
            return false
        }
        if (at - first < 50_000_000 || x * direction[0] + y * direction[1] + z * direction[2] >= 0) return false
        first = 0
        quietUntil = at + 500_000_000
        return true
    }
}
