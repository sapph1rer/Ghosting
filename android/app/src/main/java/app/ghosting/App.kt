package app.ghosting

import android.app.Application
import java.io.File
import uniffi.ghosting_ffi.torHome

/** In place of a proxy's address: the Tor inside the app. */
const val TOR = "tor"

class App : Application() {
    /** Before anything connects, whichever part of the app Android starts first. */
    override fun onCreate() {
        super.onCreate()
        torHome(File(noBackupFilesDir, "tor").absolutePath)
    }
}
