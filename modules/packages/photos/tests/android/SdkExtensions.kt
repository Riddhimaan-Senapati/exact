package android.os.ext

object SdkExtensions {
    var version = 1
    @JvmStatic fun getExtensionVersion(sdk: Int): Int {
        check(sdk == 30)
        return version
    }
}
