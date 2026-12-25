package app.ghosting

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.os.SystemClock
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.SystemUpdate
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import uniffi.ghosting_ffi.Progress
import uniffi.ghosting_ffi.UpdateView
import uniffi.ghosting_ffi.checkUpdate
import uniffi.ghosting_ffi.fetchUpdate

/**
 * New versions: asked for when a profile opens, fetched and checked by the engine, installed by Android, which asks the
 * user and takes only an app signed with the same key as this one.
 */
class Updates(private val app: Context, private val scope: CoroutineScope) {
    sealed interface State {
        data object Idle : State
        data object Checking : State
        data object Latest : State
        data class Found(val new: UpdateView) : State
        data class Loading(val new: UpdateView, val part: Float) : State
        /** Downloaded and checked. */
        data class Ready(val new: UpdateView) : State
        data class Failed(val text: String) : State
    }

    var state by mutableStateOf<State>(State.Idle)
    /** The bar above the chats was closed. */
    var hidden by mutableStateOf(false)
    private var last = 0L
    private val file = File(app.cacheDir, "update.apk")

    /** `asked`: someone pressed the button, so say it too when it doesn't work. */
    fun check(proxy: String, asked: Boolean) {
        val busy = state is State.Checking || state is State.Loading
        val now = SystemClock.elapsedRealtime()
        if (busy || !asked && (state is State.Ready || last != 0L && now - last < 12 * 3600_000L)) return
        last = now
        state = State.Checking
        scope.launch {
            bg { file.delete(); checkUpdate(SERVER, proxy, BuildConfig.VERSION_NAME) }
                .onSuccess { state = if (it == null) State.Latest else State.Found(it) }
                .onFailure { state = if (asked) State.Failed(errorText(it)) else State.Idle }
        }
    }

    /** The next step: get the version that was found, or install the one that is here. */
    fun go(proxy: String) {
        when (val s = state) {
            is State.Ready -> install(s.new)
            is State.Found -> {
                state = State.Loading(s.new, 0f)
                scope.launch {
                    bg {
                        fetchUpdate(SERVER, proxy, s.new, file.absolutePath, object : Progress {
                            override fun at(bytes: ULong) {
                                scope.launch { if (state is State.Loading) state = State.Loading(s.new, bytes.toFloat() / s.new.size.toFloat()) }
                            }
                        })
                    }.onSuccess {
                        state = State.Ready(s.new)
                        // Android doesn't let us ask from the background; the button is there later.
                        if (AppState.live?.visible == true) install(s.new)
                    }.onFailure { state = State.Failed(errorText(it)) }
                }
            }
            else -> check(proxy, true)
        }
    }

    private fun install(new: UpdateView) {
        scope.launch {
            bg {
                val installer = app.packageManager.packageInstaller
                val id = installer.createSession(PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                    setAppPackageName(app.packageName)
                    setSize(file.length())
                })
                installer.openSession(id).use { s ->
                    s.openWrite("app", 0, file.length()).use { out ->
                        file.inputStream().use { it.copyTo(out) }
                        s.fsync(out)
                    }
                    // Android fills in how it went, so the intent has to be mutable; it can only reach our own receiver.
                    val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
                    s.commit(PendingIntent.getBroadcast(app, id, Intent(app, Installed::class.java), flags).intentSender)
                }
            }.onFailure { state = State.Failed(tr("Couldn't start the update")) }
        }
    }
}

/** Hears from Android how the installation goes. */
class Installed : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val ask = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
                runCatching { ctx.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            }
            // Success ends this process; saying no leaves the button there.
            PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> {}
            else -> AppState.live?.updates?.run { state = Updates.State.Failed(tr("Couldn't start the update")) }
        }
    }
}

/** Above the chats, when there is something new. */
@Composable
fun UpdateBar(s: AppState) {
    val u = s.updates
    val st = u.state
    if (st !is Updates.State.Loading && (u.hidden || st !is Updates.State.Found && st !is Updates.State.Ready)) return
    Surface(Modifier.padding(horizontal = 14.dp, vertical = 5.dp).fillMaxWidth(), RoundedCornerShape(20.dp), MaterialTheme.colorScheme.surfaceContainerHigh) {
        Row(Modifier.heightIn(min = 56.dp).padding(start = 16.dp, end = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Icon(Icons.Filled.SystemUpdate, null, tint = MaterialTheme.colorScheme.primary)
            if (st is Updates.State.Loading) Column(Modifier.weight(1f).padding(end = 10.dp), Arrangement.spacedBy(8.dp)) {
                Text(tr("Downloading…"), style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium)
                LinearProgressIndicator({ st.part }, Modifier.fillMaxWidth())
            } else {
                val new = (st as? Updates.State.Found)?.new ?: (st as Updates.State.Ready).new
                Text(tr("Version %s", new.version), Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium)
                FilledTonalButton({ u.go(s.proxy()) }) { Text(tr(if (st is Updates.State.Ready) "Install" else "Update")) }
                IconButton({ u.hidden = true }) { Icon(Icons.Filled.Close, tr("Close")) }
            }
        }
    }
}

/** The line in the settings. */
@Composable
fun UpdateRow(s: AppState) {
    val st = s.updates.state
    val title = when (st) { is Updates.State.Found -> "Update"; is Updates.State.Ready -> "Install"; else -> "Check for updates" }
    val value = when (st) {
        Updates.State.Idle -> BuildConfig.VERSION_NAME
        Updates.State.Checking -> tr("Checking…")
        Updates.State.Latest -> tr("Up to date")
        is Updates.State.Found -> st.new.version
        is Updates.State.Ready -> st.new.version
        is Updates.State.Loading -> "${(st.part * 100).toInt()}%"
        is Updates.State.Failed -> tr("Try again")
    }
    SettingRow(Icons.Filled.SystemUpdate, tr(title), value, Tile.green, sub = (st as? Updates.State.Failed)?.text) { s.updates.go(s.proxy()) }
}
