package app.ghosting

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Person
import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.Bitmap
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.RequiresApi
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.UnifiedPush
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage
import uniffi.ghosting_ffi.ChatView

/** How much a notification may give away while Ghosting is unlocked. Locked, nothing can be read anyway. */
enum class Reveal(val label: String) { NOTHING("Without names"), NAME("Show who"), MESSAGE("Show message") }

/** Made here, after decryption: neither the relay nor a push app ever sees any of it. */
object Notes {
    private const val CHANNEL = "messages"

    private fun manager(ctx: Context) = ctx.getSystemService(NotificationManager::class.java)

    fun allowed(ctx: Context) = manager(ctx).areNotificationsEnabled()

    fun reveal(ctx: Context) = settings(ctx).getString("notify_reveal", null)?.let { v -> Reveal.entries.find { it.name == v } } ?: Reveal.MESSAGE

    /** `chats` empty: locked, so all we know is that something may be waiting. */
    fun show(ctx: Context, chats: List<ChatView> = emptyList(), photo: (ChatView) -> Bitmap? = { null }) {
        val prefs = settings(ctx)
        if (!prefs.getBoolean("notifications", true) || !allowed(ctx)) return
        Lang.pref = prefs.getString("lang", "system")!!
        manager(ctx).createNotificationChannel(NotificationChannel(CHANNEL, tr("Messages"), NotificationManager.IMPORTANCE_HIGH))
        val reveal = reveal(ctx)
        if (chats.isEmpty()) post(ctx, null, "Ghosting", tr("You may have new messages"))
        else if (reveal == Reveal.NOTHING) post(ctx, null, "Ghosting", tr("New message"))
        else chats.forEach {
            // Someone I haven't accepted doesn't get to put a picture on the screen either.
            val face = Icon.createWithBitmap(avatarBitmap(it.name, if (it.accepted) photo(it) else null))
            post(ctx, it.id, it.name, if (reveal == Reveal.MESSAGE) words(it) else tr("New message"), face)
        }
    }

    /** Somebody at the dashboard, an answer to a report of mine, or new ones for the desk. */
    fun report(ctx: Context, answers: UInt, cases: UInt, dash: UInt) {
        val prefs = settings(ctx)
        if (!prefs.getBoolean("notifications", true) || !allowed(ctx)) return
        Lang.pref = prefs.getString("lang", "system")!!
        manager(ctx).createNotificationChannel(NotificationChannel(CHANNEL, tr("Messages"), NotificationManager.IMPORTANCE_HIGH))
        if (reveal(ctx) == Reveal.NOTHING) return post(ctx, null, "Ghosting", tr("New message"))
        post(ctx, "report", if (dash > 0u) tr("Dashboard") else "Ghosting", if (dash > 0u) tr("Waiting for you") else if (answers > 0u) tr("Your report has an answer") else tr("%d new reports", cases.toInt()))
    }

    /** The newest message. People I haven't accepted don't get to put words on the screen, and what is meant to disappear stays inside. */
    private fun words(c: ChatView): String {
        if (!c.accepted || c.ttl != null || c.previewState != null) return tr("New message")
        val text = kindLabel(c.previewKind, c.preview).second.take(200)
        return if (c.group && c.previewWho.isNotEmpty()) "${whoText(c.previewWho)}: $text" else text
    }

    /** Android shows someone's picture in place of the app's only for a "conversation", and that needs a shortcut to it. */
    @RequiresApi(30)
    private fun conversation(ctx: Context, chat: String, person: Person, face: Icon): String {
        // Kept by the system until `clear`: no account id in it. Android ignores hidden ones here.
        val id = shortcut(chat)
        ctx.getSystemService(ShortcutManager::class.java).pushDynamicShortcut(
            ShortcutInfo.Builder(ctx, id).setShortLabel(person.name!!).setLongLived(true).setPerson(person).setIcon(face)
                .setIntent(Intent(ctx, MainActivity::class.java).setAction(Intent.ACTION_VIEW)).build(),
        )
        return id
    }

    private fun post(ctx: Context, tag: String?, title: String, text: String, face: Icon? = null) {
        fun build(title: String, text: String) = Notification.Builder(ctx, CHANNEL)
            .setSmallIcon(R.drawable.ic_ghost).setColor(0xFF5E646D.toInt())
            .setContentTitle(title).setContentText(text).setStyle(Notification.BigTextStyle().bigText(text))
            .setContentIntent(open(ctx)).setAutoCancel(true)
        val hidden = settings(ctx).getBoolean("hide_on_lock_screen", true)
        manager(ctx).notify(
            tag, 1,
            build(title, text).apply {
                if (face == null || tag == null) return@apply
                setLargeIcon(face)
                if (Build.VERSION.SDK_INT < 28) return@apply
                val person = Person.Builder().setName(title.ifBlank { "?" }).setIcon(face).setKey(tag).build()
                setStyle(Notification.MessagingStyle(Person.Builder().setName(tr("You")).build()).addMessage(text, System.currentTimeMillis(), person))
                if (Build.VERSION.SDK_INT >= 30) runCatching { setShortcutId(conversation(ctx, tag, person, face)) }
            }
                .setVisibility(if (hidden) Notification.VISIBILITY_SECRET else Notification.VISIBILITY_PRIVATE)
                .setPublicVersion(build("Ghosting", tr("New message")).build())
                .build(),
        )
        // The notification holds on to its own copy: taken back, the name isn't listed when the app's icon is held.
        if (Build.VERSION.SDK_INT >= 30 && tag != null) Handler(Looper.getMainLooper()).postDelayed({
            runCatching { ctx.getSystemService(ShortcutManager::class.java).removeDynamicShortcuts(listOf(shortcut(tag))) }
        }, 1500)
    }

    private fun shortcut(chat: String) = "chat-" + Integer.toHexString(chat.hashCode())

    fun clear(ctx: Context) {
        manager(ctx).run { activeNotifications.filter { it.id == 1 }.forEach { cancel(it.tag, 1) } }
        if (Build.VERSION.SDK_INT >= 30) ctx.getSystemService(ShortcutManager::class.java).run {
            runCatching { removeLongLivedShortcuts(getShortcuts(ShortcutManager.FLAG_MATCH_DYNAMIC or ShortcutManager.FLAG_MATCH_CACHED).map { it.id }) }
        }
    }

    /** Android wants one for as long as the connection is kept; it sits quietly at the bottom. */
    fun background(ctx: Context): Notification {
        Lang.pref = settings(ctx).getString("lang", "system")!!
        manager(ctx).createNotificationChannel(NotificationChannel("background", tr("Stay connected"), NotificationManager.IMPORTANCE_MIN))
        return Notification.Builder(ctx, "background").setSmallIcon(R.drawable.ic_ghost).setColor(0xFF5E646D.toInt())
            .setContentTitle(tr("Waiting for messages")).setContentIntent(open(ctx)).setVisibility(Notification.VISIBILITY_SECRET).build()
    }

    private fun open(ctx: Context) = PendingIntent.getActivity(
        ctx, 0, Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE,
    )
}

fun settings(ctx: Context) = ctx.getSharedPreferences("settings", Context.MODE_PRIVATE)!!

/** What tells the app that something came while it is asleep. */
enum class Wake(val label: String) {
    GOOGLE("Through Google"), OWN("Our own connection"), APP("Another push app"), NONE("Nothing");

    fun save(ctx: Context) = settings(ctx).edit().putString("wake", name).remove("push").remove("background").apply()

    companion object {
        fun forget(ctx: Context) = settings(ctx).edit().remove("wake").remove("push").remove("background").apply()

        fun chosen(ctx: Context) = settings(ctx).contains("wake")

        fun of(ctx: Context): Wake? = settings(ctx).run {
            getString("wake", null)?.let { v -> entries.find { it.name == v } }
                // From before 0.10: two switches.
                ?: if (getBoolean("background", false)) OWN else if (getBoolean("push", false)) APP else null
        }
    }
}

/**
 * Receives the relay's empty wake-up ping through Google's push service or a UnifiedPush app such as ntfy. It says
 * nothing about who wrote or what; the messages themselves come through Ghosting's own encrypted connection.
 */
class Push : PushService() {
    private fun live(block: (AppState?) -> Unit) = Handler(Looper.getMainLooper()).post { block(AppState.live) }

    override fun onMessage(message: PushMessage, instance: String) {
        live { (it ?: AppState.wakeUp(applicationContext))?.ping() ?: Notes.show(applicationContext) }
    }

    override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) = save(endpoint.url)

    override fun onUnregistered(instance: String) = save(null)

    override fun onRegistrationFailed(reason: FailedReason, instance: String) {
        save(null)
        live { if (it?.wake == Wake.APP) it.toast = tr("The push app couldn't register. Check its connection and try again.") }
    }

    private fun save(url: String?) {
        val prefs = settings(this)
        // An answer that arrives after the user switched it off is ignored.
        val wanted = url.takeIf { Wake.of(this).let { it == Wake.GOOGLE || it == Wake.APP } }
        prefs.edit().putString("push_endpoint", wanted).apply()
        live { it?.endpoint(wanted) }
    }

    companion object {
        /** Also called on every unlock: the push app may have been reinstalled or moved to another server. `key`: for Google. */
        fun register(ctx: Context, key: String?) {
            runCatching { UnifiedPush.register(ctx, messageForDistributor = "Ghosting", vapid = key) }.onFailure {
                Log.w("Push", "register", it)
                if (key == null) AppState.live?.toast = tr("The push app couldn't register. Check its connection and try again.")
            }
        }

        fun stop(ctx: Context) {
            settings(ctx).edit().remove("push_endpoint").apply()
            runCatching { UnifiedPush.unregister(ctx) }
        }
    }
}
