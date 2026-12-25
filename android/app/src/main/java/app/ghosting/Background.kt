package app.ghosting

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import java.security.SecureRandom
import uniffi.ghosting_ffi.Listener
import uniffi.ghosting_ffi.Watcher
import uniffi.ghosting_ffi.wakeEndpoint

/**
 * Keeps Ghosting connected without any push app. Unlocked, messages arrive as always. Locked, the keys are gone from
 * memory, so a second, anonymous connection only hears that something is waiting.
 */
class Background : Service() {
    private var watcher: Watcher? = null
    private val main = Handler(Looper.getMainLooper())
    private val network = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(n: Network) { main.post { check() } }
    }
    private val alarm by lazy {
        PendingIntent.getService(this, 2, Intent(this, Background::class.java), PendingIntent.FLAG_IMMUTABLE)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        running = this
        getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(network)
    }

    /** Also what the alarm calls: a sleeping phone doesn't notice by itself that the connection died. */
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val shown = runCatching {
            if (Build.VERSION.SDK_INT >= 34) startForeground(3, Notes.background(this), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            else startForeground(3, Notes.background(this))
        }.onFailure { Log.w("Background", "start", it) }.isSuccess
        if (!shown || !wanted(this)) {
            stopSelf()
            return START_NOT_STICKY
        }
        update()
        check()
        getSystemService(AlarmManager::class.java).setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + CHECK_MILLIS, alarm)
        return START_STICKY
    }

    private fun check() {
        watcher?.poke()
        AppState.live?.run {
            ghost?.checkConnection()
            refresh()
        }
    }

    /** Watch only while there is no unlocked profile; that one has its own connection. */
    private fun update() {
        // With the app lock off there is nothing to wait for: open the profile, so notifications can say who wrote.
        if (AppState.live == null && OpenKey.isOn(this)) AppState(applicationContext).also { AppState.live = it }.openWithoutAsking()
        val p = settings(this)
        val token = p.getString("wake_token", null)
        val server = p.getString("wake_server", null)
        if (AppState.live?.ghost != null || token == null || server == null) {
            watcher?.destroy()
            watcher = null
        } else if (watcher == null) {
            watcher = runCatching {
                Watcher.start(server, p.getString("wake_proxy", "")!!, token, object : Listener {
                    override fun changed() {
                        stayAwake(applicationContext)
                        main.post { if (watcher != null && AppState.live?.visible != true) Notes.show(this@Background) }
                    }
                })
            }.onFailure { Log.w("Background", "watch", it) }.getOrNull()
        }
    }

    override fun onDestroy() {
        running = null
        getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(network)
        getSystemService(AlarmManager::class.java).cancel(alarm)
        watcher?.destroy()
        watcher = null
        super.onDestroy()
    }

    companion object {
        private const val CHECK_MILLIS = 15 * 60_000L
        private var running: Background? = null

        fun wanted(ctx: Context) = settings(ctx).getBoolean("background", false)

        /** For the relay: the hash of a random token that only this phone has. */
        fun endpoint(ctx: Context): String {
            val p = settings(ctx)
            val token = p.getString("wake_token", null) ?: ByteArray(32).also { SecureRandom().nextBytes(it) }
                .joinToString("") { "%02x".format(it) }.also { p.edit().putString("wake_token", it).apply() }
            return wakeEndpoint(token)
        }

        fun start(ctx: Context) {
            if (wanted(ctx)) runCatching { ctx.startForegroundService(Intent(ctx, Background::class.java)) }.onFailure { Log.w("Background", "start", it) }
        }

        /** Locked or unlocked just now. */
        fun changed() { running?.update() }

        fun stop(ctx: Context) {
            settings(ctx).edit().remove("background").remove("wake_token").remove("wake_server").remove("wake_proxy").apply()
            ctx.stopService(Intent(ctx, Background::class.java))
        }

        fun unrestricted(ctx: Context) = ctx.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(ctx.packageName)

        /** Long enough to fetch what just arrived before the phone falls asleep again. */
        fun stayAwake(ctx: Context) = ctx.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "ghosting:arrived").acquire(5000)
    }
}

/** After a restart of the phone or an update of the app. */
class Boot : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = Background.start(context)
}
