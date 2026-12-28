package android.net

class Uri(private val value: String) {
    val scheme = value.substringBefore(":")
    val authority = value.substringAfter("://").substringBefore("/")
    override fun toString() = value
}
