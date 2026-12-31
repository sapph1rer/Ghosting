package app.ghosting

import kotlinx.coroutines.MainScope
import kotlinx.coroutines.launch
import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.graphics.Bitmap
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.LruCache
import android.view.View
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.InterceptPlatformTextInput
import androidx.compose.ui.platform.PlatformTextInputMethodRequest
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import java.io.File
import kotlinx.coroutines.delay
import org.unifiedpush.android.connector.UnifiedPush
import uniffi.ghosting_ffi.ChatView
import uniffi.ghosting_ffi.Ghost
import uniffi.ghosting_ffi.Listener
import uniffi.ghosting_ffi.MsgView
import uniffi.ghosting_ffi.profileExists

sealed interface Screen {
    // The four tabs
    data object Chats : Screen
    data object Contacts : Screen
    data object Settings : Screen
    data object Profile : Screen

    data object NewChat : Screen
    data object AddContact : Screen
    data object NewGroup : Screen
    // Pages of the settings
    data object Devices : Screen
    data object Notifications : Screen
    data object Privacy : Screen
    data object Backup : Screen
    data object Appearance : Screen
    data object Network : Screen
    /** `id`: the one being read. */
    data class Report(val id: String? = null) : Screen
    data class Desk(val id: String? = null) : Screen
    data object Dash : Screen
    /** `msg`: scroll to this message. */
    data class Conversation(val id: String, val msg: String? = null) : Screen
    data class Info(val id: String) : Screen
    data class Safety(val id: String) : Screen
    /** How chats look; with an id, only that one. */
    data class Theme(val id: String?) : Screen
}

val Screen.isTab get() = this == Screen.Chats || this == Screen.Contacts || this == Screen.Settings || this == Screen.Profile

enum class ThemeMode(val label: String) { SYSTEM("System"), LIGHT("Light"), DARK("Dark") }

/** The one relay this app uses; there is no setting for it. A debug build talks to one on the PC: the emulator reaches it through 10.0.2.2. */
val SERVER = if (BuildConfig.DEBUG) "ws://10.0.2.2:8080/ws" else "wss://ghostrelay.link/ws"

class AppState(ctx: Context) {
    private val app = ctx.applicationContext
    private val prefs = settings(ctx)
    var theme by mutableStateOf(runCatching { ThemeMode.valueOf(prefs.getString("theme", "SYSTEM")!!) }.getOrDefault(ThemeMode.SYSTEM))
        private set
    var look by mutableStateOf(
        prefs.getString("look", null)?.let(Look::parse) ?: when (prefs.getString("backdrop", null)) { // before 0.2
            "WHITE" -> Look(Preset.PLAIN)
            "BLACK" -> Look(back = BLACK, pattern = Pattern.NONE)
            else -> Look()
        },
    )
        private set
    /** Of messages: letters, and the corners of the bubbles. */
    var textSize by mutableIntStateOf(prefs.getInt("text_size", 16))
    var corner by mutableIntStateOf(prefs.getInt("corner", 18))
    /** My own picture behind the chats; it is kept inside the encrypted profile. */
    var wallpaper by mutableStateOf<ImageBitmap?>(null)
    /** The 12 words of the account just made. They count once they are written down. */
    var newWords by mutableStateOf<String?>(null)
    /** A view-once photo while it is being looked at, and whether it can be looked at again. */
    var secret by mutableStateOf<Secret?>(null)
    private var looking = false
    var autoLockMinutes by mutableIntStateOf(prefs.getInt("auto_lock_minutes", 5))
        private set
    var lockOnScreenOff by mutableStateOf(prefs.getBoolean("lock_on_screen_off", true))
        private set
    /** The app opens without asking and never locks itself. */
    var lockOff by mutableStateOf(OpenKey.isOn(ctx))
        private set
    var clipboardSeconds by mutableIntStateOf(prefs.getInt("clipboard_seconds", 30))
        private set
    var blockScreenshots by mutableStateOf(prefs.getBoolean("block_screenshots", true))
        private set

    var notifications by mutableStateOf(prefs.getBoolean("notifications", true))
        private set
    var reveal by mutableStateOf(Notes.reveal(ctx))
        private set
    var hideOnLockScreen by mutableStateOf(prefs.getBoolean("hide_on_lock_screen", true))
        private set
    /** What wakes the app when something comes. None: never chosen. */
    var wake by mutableStateOf(Wake.of(ctx))
        private set
    /** Where the wake-up pings go, once Google or the push app has answered. */
    var pushEndpoint by mutableStateOf(prefs.getString("push_endpoint", null))
        private set
    /** On screen; otherwise new messages raise a notification. */
    var visible = false

    init {
        Lang.pref = prefs.getString("lang", "system")!!.takeIf { it in Lang.options } ?: "system"
    }

    fun changeTheme(m: ThemeMode) { theme = m; prefs.edit().putString("theme", m.name).apply() }
    fun changeLook(l: Look) { look = l; prefs.edit().putString("look", l.encode()).apply() }
    fun saveSizes() = prefs.edit().putInt("text_size", textSize).putInt("corner", corner).apply()
    fun changeLanguage(o: String) { Lang.pref = o; prefs.edit().putString("lang", o).apply() }
    fun changeAutoLock(m: Int) { autoLockMinutes = m; prefs.edit().putInt("auto_lock_minutes", m).apply() }
    fun turnLockOff(dataKey: ByteArray) { OpenKey.save(app, dataKey); lockOff = true }
    fun turnLockOn() { OpenKey.clear(app); lockOff = false }
    /** The keys kept on this phone belong to a profile or a password that is gone. */
    fun forgetKeys() { BiometricKey.clear(app); turnLockOn() }
    /** A profile that is new on this phone opens by itself until the app lock is turned on. If that can't be set up, its password opens it. */
    fun openedNew(g: Ghost) {
        forgetKeys() // a key left from an older profile would not open this one
        runCatching { turnLockOff(g.dataKey()) }
        newWords = null
        opened(g)
    }
    fun autoLock() {
        if (calls.on) calls.owed = true // when it is over
        else if (!lockOff) lock()
    }
    fun changeLockOnScreenOff(on: Boolean) { lockOnScreenOff = on; prefs.edit().putBoolean("lock_on_screen_off", on).apply() }
    fun changeClipboardSeconds(s: Int) { clipboardSeconds = s; prefs.edit().putInt("clipboard_seconds", s).apply() }

    fun changeNotifications(on: Boolean) { notifications = on; prefs.edit().putBoolean("notifications", on).apply() }
    fun changeReveal(r: Reveal) { reveal = r; prefs.edit().putString("notify_reveal", r.name).apply() }
    fun changeHideOnLockScreen(on: Boolean) { hideOnLockScreen = on; prefs.edit().putBoolean("hide_on_lock_screen", on).apply() }

    val canGoogle = ctx.packageName in UnifiedPush.getDistributors(ctx)
    /** Never asked, or what was chosen is from before there was Google; and this phone has its push service. */
    var asksForWake by mutableStateOf(!Wake.chosen(ctx) && wake != Wake.APP && canGoogle)
        private set

    fun changeWake(activity: android.app.Activity, to: Wake) {
        if (to != Wake.APP) return useWake(to)
        if (UnifiedPush.getDistributors(app).all { it == app.packageName }) {
            toast = tr("Install a UnifiedPush app such as ntfy first")
            return
        }
        // Or it stays with Google, or with the app used before.
        useWake(Wake.NONE)
        UnifiedPush.tryUseDefaultDistributor(activity) { ok -> if (ok) useWake(Wake.APP) }
    }

    private fun useWake(to: Wake) {
        // Only what is given up: a push app was picked just before this.
        if (to != Wake.APP) Push.stop(app)
        Background.stop(app)
        pushEndpoint = null
        registered = null
        wake = to
        to.save(app)
        asksForWake = false
        act { it.setPush(wakeName()) }
        rememberServer()
        if (to == Wake.OWN) Background.start(app)
        if (to == Wake.APP) Push.register(app, null)
        refresh()
    }

    /** Where the relay pings when I'm away. */
    private fun wakeName() = if (wake == Wake.OWN) Background.endpoint(app) else pushEndpoint

    /** The relay's key that Google knows since the app was started. */
    private var registered: String? = null

    /** Google wants to know who will ping. The relay says so on connecting; each start asks again, addresses change. */
    private fun registerAtGoogle(g: Ghost) {
        val key = if (wake == Wake.GOOGLE) g.pushKey() else null
        if (key == null || key == registered) return
        registered = key
        UnifiedPush.saveDistributor(app, app.packageName)
        Push.register(app, key)
    }

    /** The app is in front again, or no longer. */
    fun look(now: Boolean) {
        visible = now
        // It didn't work the last time.
        if (now && pushEndpoint == null) registered = null
        // A call goes on without being looked at.
        ghost?.rest(!now && !calls.on)
    }

    /** The locked phone needs to know where to wait; nothing else about the profile is kept outside it. */
    private fun rememberServer() {
        val g = ghost ?: return
        if (wake == Wake.OWN) prefs.edit().putString("wake_server", g.server()).putString("wake_proxy", g.proxy()).apply()
    }

    fun endpoint(url: String?) {
        pushEndpoint = url
        act { it.setPush(url) }
    }

    /** The relay says something is waiting. */
    fun ping() {
        if (visible) return
        openWithoutAsking()
        if (ghost == null && !opening) return Notes.show(app)
        Background.stayAwake(app, 10_000)
        ghost?.checkConnection()
        refresh()
        // Unlocked: the connection comes back and says who wrote. If it doesn't, say what we know.
        handler.postDelayed({ if (!visible && (ghost == null || !online)) Notes.show(app) }, 8000)
    }

    fun changeBlockScreenshots(activity: android.app.Activity, block: Boolean) {
        blockScreenshots = block
        prefs.edit().putBoolean("block_screenshots", block).apply()
        applySecureFlag(activity)
    }

    /** FLAG_SECURE blocks screenshots, screen recording and the recent-apps preview; dialogs inherit it. */
    fun applySecureFlag(activity: android.app.Activity) {
        if (blockScreenshots) activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        else activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        if (Build.VERSION.SDK_INT >= 33) activity.setRecentsScreenshotEnabled(!blockScreenshots)
    }

    fun copy(text: String) = SecureClipboard.copy(app, text, clipboardSeconds)

    val path: String = File(ctx.filesDir, "ghosting.db").absolutePath
    private val handler = Handler(Looper.getMainLooper())

    var exists by mutableStateOf(profileExists(path))
    var ghost: Ghost? by mutableStateOf(null)
        private set
    var screen: Screen by mutableStateOf(Screen.Chats)
    /** Where "new group" and "add contact" were opened: the contacts tab or the new-chat list. */
    private var from: Screen = Screen.Contacts
    fun openFrom(target: Screen) { from = screen; screen = target }
    var chats by mutableStateOf(listOf<ChatView>())
    var online by mutableStateOf(false)
    var me by mutableStateOf<String?>(null)
    var primary by mutableStateOf(false)
    /** Bumped on every refresh so open screens re-read messages and countdowns. */
    var tick by mutableIntStateOf(0)
    var toast by mutableStateOf<String?>(null)
    /** Shown on the start screen (e.g. this device was revoked). */
    var startMessage by mutableStateOf<String?>(null)
    /** Another app wants to send this; it waits for the app to be unlocked. */
    var shared by mutableStateOf<Shared?>(null)
    /** The app is in the background or another window is in front: content is covered. */
    var inactive by mutableStateOf(false)
    /** The phone is locked, with a call on top of the lock (or just ended): nothing but the call may be seen. */
    var phoneLocked by mutableStateOf(false)
        private set

    fun lookAtLock(call: Boolean = calls.on) {
        phoneLocked = (call || phoneLocked) && app.getSystemService(KeyguardManager::class.java).isKeyguardLocked
    }

    /** Called from Rust's network thread; the work itself runs on the main thread. */
    val listener = object : Listener {
        override fun changed() {
            if (!visible) Background.stayAwake(app)
            handler.post { refresh() }
        }
    }

    val sound = SoundPlayer()
    val calls = Calls(this, app)
    /** Unsent text per chat; only in memory, gone when the app locks. */
    val drafts = mutableStateMapOf<String, String>()
    /** Decoded pictures and video stills, so scrolling back doesn't decode them again. */
    val pictures = object : LruCache<String, Bitmap>(64 shl 20) {
        override fun sizeOf(key: String, value: Bitmap) = value.byteCount
    }
    /** How long voice messages are; 0 = can't tell. */
    val lengths = HashMap<String, Int>()
    private val photos = LruCache<String, ImageBitmap>(200)

    /** `tag` changes when the photo does. */
    fun photo(id: String, tag: String?): ImageBitmap? = tag?.let {
        photos[it] ?: ghost?.photo(id)?.let { b -> decodeImage(b, 320) }?.asImageBitmap()?.also { p -> photos.put(it, p) }
    }

    /** With the app lock off, the profile may outlive the screen and go on receiving. */
    val staysOpen get() = lockOff && wake != null && wake != Wake.NONE
    private var opening = false

    /** Opens the profile when the app lock is off. The start screen and the service both ask; only one may do it. */
    fun openWithoutAsking() {
        if (opening || ghost != null || !exists || !lockOff) return
        opening = true
        work.launch {
            bg {
                val key = OpenKey.load(app)
                try { Ghost.unlockWithKey(path, key, listener) } finally { key.fill(0) }
            }.onSuccess { opened(it) }.onFailure {
                turnLockOn()
                startMessage = "The app lock is on again. Use your password."
                Background.changed()
            }
            opening = false
        }
    }

    fun opened(g: Ghost) {
        if (g.wiped()) forgetProfile()
        // A profile, backup or emergency profile made when the relay could still be chosen moves over by itself.
        runCatching { g.setNetwork(SERVER, g.proxy()) }.onFailure { toast = errorText(it) }
        ghost = g
        exists = true
        screen = Screen.Chats
        startMessage = null
        g.setPush(wakeName())
        if (wake == Wake.APP) Push.register(app, null)
        look(visible)
        rememberServer()
        if (wake == Wake.OWN) Background.start(app)
        Background.changed()
        refresh()
        updates.check(proxy(), false)
    }

    fun proxy() = ghost?.proxy() ?: ""

    /** Quick unlock and wake-up pings belonged to a profile that was erased. */
    private fun forgetProfile() {
        forgetKeys()
        Push.stop(app)
        Background.stop(app)
        pushEndpoint = null
        registered = null
        Notes.clear(app)
    }

    /** Pump the engine (receive, save, send) and re-read what the UI shows. */
    fun refresh() {
        val g = ghost ?: return
        g.setMetered(connection.isActiveNetworkMetered)
        if (!g.pump()) {
            val left = g.leaving()
            lock()
            exists = profileExists(path)
            forgetProfile()
            Wake.forget(app)
            wake = null
            asksForWake = canGoogle
            startMessage = if (left) "You signed out. Everything on this device has been erased." else "This device was removed from the account. Its data has been erased."
            return
        }
        tendBackup(g)
        registerAtGoogle(g)
        chats = g.chats()
        online = g.online()
        me = g.me()
        primary = g.isPrimary()
        val new = g.takeIncoming().toSet()
        if (!visible) chats.filter { it.id in new }.let { if (it.isNotEmpty()) Notes.show(app, it) { c -> g.photo(c.id)?.let { b -> decodeImage(b, 320) } } }
        val (answers, cases, dash) = g.takeReportNews()
        if (!visible && answers + cases + dash > 0u) Notes.report(app, answers, cases, dash)
        g.takeNotice()?.let { toast = rustText(it) }
        val call = calls.on
        calls.tend(g)
        lookAtLock(call || calls.on)
        tick++
    }

    private val connection = ctx.getSystemService(ConnectivityManager::class.java)
    private var backedUpAt: Long? = null
    private var backingUp = false

    /** Writes the backup of the day when it is time; after a failure again in an hour. */
    private fun tendBackup(g: Ghost) {
        val now = SystemClock.elapsedRealtime()
        if (backingUp || backedUpAt?.let { now - it < 3600_000 } == true) return
        val due = g.backupDue() ?: return
        backedUpAt = now
        backingUp = true
        work.launch {
            val r = bg { writeAuto(app, due.place, g.backup(due.messages)) }
            backingUp = false
            if (ghost !== g) return@launch // locked meanwhile
            if (g.autoBackup() != due) return@launch backUpNow() // another folder was chosen meanwhile
            r.onSuccess { g.backedUp() }.onFailure { toast = tr("The backup couldn't be written") + ": " + errorText(it) }
            refresh()
        }
    }

    fun backUpNow() { backedUpAt = null; refresh() }

    /** Runs an engine call, then pumps so it is saved and sent right away. */
    fun act(block: (Ghost) -> Unit) {
        val g = ghost ?: return
        try {
            block(g)
        } catch (e: Exception) {
            toast = errorText(e)
        }
        refresh()
    }

    private val work = MainScope()
    val updates = Updates(app, work)
    /** Files being encrypted or saved right now. */
    var working by mutableIntStateOf(0)
        private set

    /** Slow engine work off the main thread. It goes on when the screen that started it is left. */
    fun work(onDone: () -> Unit = {}, block: (Ghost) -> Unit) {
        val g = ghost ?: return
        working++
        work.launch {
            val r = bg { block(g) }
            working--
            if (ghost !== g) return@launch // locked meanwhile
            r.onSuccess { onDone() }.onFailure { toast = errorText(it) }
            refresh()
        }
    }

    /** Takes a look at a view-once photo or video. A second tap while it opens must not use up the second look. */
    fun look(chat: String, m: MsgView) {
        val g = ghost
        if (looking || secret != null || g == null) return
        looking = true
        sound.stop()
        val note = tr(if (m.looks > 1u) "One look left" else "Gone when you close it")
        work.launch {
            val r = bg {
                if (isVideo(m.text)) Secret(null, g.watchOnce(chat, m.id), note)
                else Secret(decodeImage(g.openOnce(chat, m.id), 4096) ?: error(tr("Couldn't read the file")), null, note)
            }
            looking = false
            if (ghost !== g || !visible) { r.getOrNull()?.film?.destroy(); return@launch } // locked or left meanwhile
            r.onSuccess { secret = it }.onFailure { toast = errorText(it) }
            refresh()
        }
    }

    /** Drops the keys and every decrypted message. */
    fun lock() {
        if (calls.on) {
            ghost?.run { endCall(); endRoom(); pump() }
            calls.close()
        }
        wallpaper = null
        secret = null
        sound.stop()
        photos.evictAll()
        pictures.evictAll()
        drafts.clear()
        lengths.clear()
        rememberServer()
        ghost?.destroy()
        ghost = null
        Background.changed()
        chats = emptyList()
        me = null
        screen = Screen.Chats
    }

    fun back(): Boolean {
        screen = when (val s = screen) {
            Screen.Chats -> return false
            Screen.Devices, Screen.Notifications, Screen.Privacy, Screen.Backup, Screen.Appearance, Screen.Network, Screen.Dash -> Screen.Settings
            is Screen.Report -> if (s.id != null) Screen.Report() else Screen.Settings
            is Screen.Desk -> if (s.id != null) Screen.Desk() else Screen.Settings
            Screen.NewGroup, Screen.AddContact -> from
            is Screen.Info -> Screen.Conversation(s.id)
            is Screen.Safety -> Screen.Info(s.id)
            is Screen.Theme -> s.id?.let { Screen.Conversation(it) } ?: Screen.Appearance
            else -> Screen.Chats
        }
        return true
    }

    companion object {
        /** The running app, if any, for the push service. */
        var live: AppState? = null

        /** Something came while the app wasn't running. None: it is locked, so there is nothing to open. */
        fun wakeUp(ctx: Context) = if (OpenKey.isOn(ctx)) AppState(ctx.applicationContext).also { live = it } else null
    }
}

class MainActivity : FragmentActivity() {
    private lateinit var state: AppState
    private var stoppedAt = 0L
    /** A system file or photo picker we opened is in front. */
    private var picking = false
    private val screenOff = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == Intent.ACTION_USER_PRESENT) state.lookAtLock() else if (state.lockOnScreenOff) state.autoLock()
        }
    }
    private val handler = Handler(Looper.getMainLooper())
    private val lockAway = Runnable { state.autoLock() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // The one the service kept, if any: a profile can only be open once.
        state = AppState.live?.takeIf { it.staysOpen } ?: AppState(this)
        AppState.live = state
        if (savedInstanceState == null && Calls.wantsAnswer(intent)) answer++
        if (savedInstanceState == null) state.shared = Shared.of(this, intent)
        state.applySecureFlag(this)
        // Ignore taps that pass through another app's overlay (tapjacking).
        window.decorView.filterTouchesWhenObscured = true
        if (Build.VERSION.SDK_INT >= 31) window.setHideOverlayWindows(true)
        // Autofill services never see what is typed here.
        window.decorView.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        if (Build.VERSION.SDK_INT >= 34) window.decorView.setAccessibilityDataSensitive(View.ACCESSIBILITY_DATA_SENSITIVE_YES)
        setContent {
            GhostTheme(state.theme, state.look) {
                IncognitoKeyboard {
                    Box(Modifier.fillMaxSize()) {
                        GhostApp(state, this@MainActivity)
                        if (state.inactive && state.blockScreenshots && state.ghost != null) PrivacyCover()
                    }
                }
            }
        }
        ContextCompat.registerReceiver(this, screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF).apply { addAction(Intent.ACTION_USER_PRESENT) }, ContextCompat.RECEIVER_NOT_EXPORTED)
    }

    @Deprecated("Every activity result launcher ends up here")
    override fun startActivityForResult(intent: Intent, requestCode: Int, options: Bundle?) {
        picking = true
        @Suppress("DEPRECATION")
        super.startActivityForResult(intent, requestCode, options)
    }

    /** Choosing a file takes a while and must not lock under the user's feet; screen-off still locks. */
    private fun awayLimit() = maxOf(state.autoLockMinutes, if (picking) 5 else 0) * 60_000L

    /** "Answer" was pressed on the notification, so many times. */
    var answer by mutableLongStateOf(0L)
        private set

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (Calls.wantsAnswer(intent)) answer++
        Shared.of(this, intent)?.let { state.shared = it }
    }

    /** Only a call may be seen without unlocking the phone: not the chats behind a call made small. */
    fun overLock(on: Boolean, small: Boolean = false) {
        if (Build.VERSION.SDK_INT >= 27) {
            setShowWhenLocked(on && !small)
            setTurnScreenOn(on && !small)
        }
        if (on) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    override fun onPause() {
        super.onPause()
        state.inactive = true
    }

    override fun onResume() {
        super.onResume()
        picking = false
        state.inactive = false
        state.refresh()
        if (state.ghost != null) state.updates.check(state.proxy(), false)
    }

    override fun onStop() {
        super.onStop()
        stoppedAt = SystemClock.elapsedRealtime()
        state.look(false)
        state.secret = null
        handler.postDelayed(lockAway, awayLimit())
    }

    override fun onStart() {
        super.onStart()
        handler.removeCallbacks(lockAway)
        state.look(true)
        state.lookAtLock()
        state.calls.owed = false
        Notes.clear(this)
        // The posted lock does not run while the phone sleeps, so check the elapsed time too.
        if (stoppedAt != 0L && SystemClock.elapsedRealtime() - stoppedAt >= awayLimit()) state.autoLock()
    }

    override fun onDestroy() {
        unregisterReceiver(screenOff)
        handler.removeCallbacks(lockAway)
        state.look(false)
        if (!state.staysOpen) {
            state.lock()
            if (AppState.live === state) AppState.live = null
        }
        super.onDestroy()
    }
}

/** How deep a screen is, so going in slides one way and going back the other. */
private fun depth(s: Screen) = when (s) {
    Screen.Chats, Screen.Contacts, Screen.Settings, Screen.Profile -> 0
    Screen.NewGroup, Screen.AddContact, is Screen.Info, is Screen.Theme -> 2
    is Screen.Report -> if (s.id == null) 1 else 2
    is Screen.Desk -> if (s.id == null) 1 else 2
    is Screen.Safety -> 3
    else -> 1
}

@Composable
fun GhostApp(s: AppState, activity: MainActivity) {
    val g = s.ghost
    if (g == null) {
        StartScreen(s, activity)
        return
    }
    // Asked once, after the first unlock; later it is in Settings.
    LaunchedEffect(Unit) {
        val prefs = settings(activity)
        while (s.newWords != null || s.asksForWake && s.me != null) delay(300) // one question at a time
        if (Build.VERSION.SDK_INT >= 33 && !Notes.allowed(activity) && !prefs.getBoolean("asked_notifications", false)) {
            prefs.edit().putBoolean("asked_notifications", true).apply()
            activity.requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 1)
        }
    }
    s.newWords?.let { words ->
        RecoveryPhraseDialog(words, onSkip = { s.newWords = null }) { s.act { it.usePhrase(words) }; s.newWords = null }
    } ?: if (s.asksForWake && s.me != null) AskForWake(s, activity) else Unit
    // Countdowns for disappearing messages, and a retry tick for anything queued.
    LaunchedEffect(g) {
        while (true) {
            delay(1000)
            s.refresh()
        }
    }
    LaunchedEffect(g) { s.wallpaper = bg { g.wallpaper()?.let { decodeImage(it, 1600)?.asImageBitmap() } }.getOrNull() }
    if (s.me == null) {
        LinkWaitScreen(s)
        return
    }
    // Leaving from the first screen keeps the app running (until auto-lock) instead of closing and locking it.
    BackHandler { if (!s.back()) activity.moveTaskToBack(true) }
    val saved = rememberSaveableStateHolder()
    // An open dialog or sheet is a window of its own and would lie over the call, on a locked phone too.
    if (!(s.phoneLocked && s.calls.on && !s.calls.small)) AnimatedContent(
        s.screen,
        // Switching tabs happens inside the first page, under a bar that stays put.
        contentKey = { if (it.isTab) "tabs" else it },
        transitionSpec = {
            // The new page covers the old one, which moves a little behind it; going back is the reverse.
            val forward = depth(targetState) >= depth(initialState)
            val move = tween<IntOffset>(330, easing = FastOutSlowInEasing)
            if (forward) (slideInHorizontally(move) { it } togetherWith slideOutHorizontally(move) { -it / 4 } + fadeOut(tween(330), 0.5f)).apply { targetContentZIndex = depth(targetState).toFloat() }
            else (slideInHorizontally(move) { -it / 4 } + fadeIn(tween(330), 0.5f) togetherWith slideOutHorizontally(move) { it }).apply { targetContentZIndex = depth(targetState).toFloat() }
        },
        label = "screen",
    ) { sc ->
        when (sc) {
            Screen.Chats, Screen.Contacts, Screen.Settings, Screen.Profile -> saved.SaveableStateProvider("tabs") { HomeScreen(s, sc) }
            Screen.NewChat -> NewChatScreen(s)
            Screen.AddContact -> AddContactScreen(s)
            Screen.NewGroup -> NewGroupScreen(s)
            Screen.Devices -> DevicesScreen(s)
            Screen.Notifications -> NotificationsScreen(s, activity)
            Screen.Privacy -> PrivacyScreen(s, activity)
            Screen.Backup -> BackupScreen(s, activity)
            Screen.Appearance -> AppearanceScreen(s)
            Screen.Network -> NetworkScreen(s)
            is Screen.Report -> if (sc.id == null) ReportScreen(s) else ReportThread(s, sc.id)
            is Screen.Desk -> if (sc.id == null) DeskScreen(s) else CaseScreen(s, sc.id)
            Screen.Dash -> DashScreen(s)
            is Screen.Conversation -> ConversationScreen(s, sc.id, sc.msg)
            is Screen.Info -> ChatInfoScreen(s, sc.id)
            is Screen.Safety -> SafetyScreen(s, sc.id)
            is Screen.Theme -> ThemeScreen(s, sc.id)
        }
    }
    s.secret?.run {
        if (film != null) VideoDialog(film, null, note) { s.secret = null }
        else if (photo != null) OnceViewer(photo, note) { s.secret = null }
    }
    if (!s.phoneLocked && !s.calls.on) {
        s.shared?.let { ShareDialog(s, it) }
        remember(s.tick) { g.announcement() }?.let { Announcement(s, it) }
    }
    CallLayer(s, activity)
    if (!s.calls.on && s.phoneLocked) PrivacyCover()
    Toast(s)
}

/**
 * Asks every keyboard for incognito mode: no learning from what is typed, no personalised suggestions.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun IncognitoKeyboard(content: @Composable () -> Unit) = InterceptPlatformTextInput(
    interceptor = { request, next ->
        next.startInputMethod(object : PlatformTextInputMethodRequest {
            override fun createInputConnection(outAttributes: EditorInfo) =
                request.createInputConnection(outAttributes).also {
                    outAttributes.imeOptions = outAttributes.imeOptions or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
                }
        })
    },
    content = content,
)

@Composable
private fun PrivacyCover() = Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background), contentAlignment = Alignment.Center) {
    Icon(Icons.Filled.Lock, null, Modifier.size(48.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
}
