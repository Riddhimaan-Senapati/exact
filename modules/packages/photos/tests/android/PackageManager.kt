package android.content.pm

class PackageManager {
    companion object { const val PERMISSION_GRANTED = 0 }
    var picker = true
    var gallery = true
    fun resolveContentProvider(authority: String, flags: Int) =
        if (authority == "dev.example.files") ProviderInfo("dev.example.picker") else null
}

class ProviderInfo(@JvmField val packageName: String)
