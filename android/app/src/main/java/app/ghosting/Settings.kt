package app.ghosting

import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.filled.AccountCircle
import androidx.compose.material.icons.filled.BatteryAlert
import androidx.compose.material.icons.filled.Block
import androidx.compose.material.icons.filled.BugReport
import androidx.compose.material.icons.filled.CloudDone
import androidx.compose.material.icons.filled.CloudSync
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.Cyclone
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Devices
import androidx.compose.material.icons.filled.Dns
import androidx.compose.material.icons.filled.DoneAll
import androidx.compose.material.icons.filled.Emergency
import androidx.compose.material.icons.filled.Fingerprint
import androidx.compose.material.icons.filled.Forum
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.PhonelinkLock
import androidx.compose.material.icons.filled.ScreenshotMonitor
import androidx.compose.material.icons.filled.Sensors
import androidx.compose.material.icons.filled.Smartphone
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material.icons.filled.Timer
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.Wallpaper
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.PhotoCamera
import androidx.compose.material.icons.outlined.QrCode2
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.unifiedpush.android.connector.UnifiedPush
import uniffi.ghosting_ffi.qr
import uniffi.ghosting_ffi.shortId
import uniffi.ghosting_ffi.torProgress

/** A card of rows, with a short title above and at most one line below. */
@Composable
fun Section(title: String? = null, note: String? = null, content: @Composable ColumnScope.() -> Unit) = Column {
    title?.let { Text(it, Modifier.padding(start = 16.dp, bottom = 8.dp), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary) }
    Surface(shape = RoundedCornerShape(20.dp), color = cardColor) { Column(Modifier.fillMaxWidth(), content = content) }
    note?.let { Text(it, Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
}

/** One line of settings: a coloured icon, the name, and on the right what it is set to. */
@Composable
fun SettingRow(
    icon: ImageVector?, title: String, value: String? = null, tile: Color = Tile.blue, color: Color? = null, sub: String? = null,
    trailing: @Composable (() -> Unit)? = null, onClick: (() -> Unit)? = null,
) = Row(
    Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).heightIn(min = 58.dp).padding(horizontal = 16.dp, vertical = 8.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    if (icon != null) {
        IconTile(icon, tile)
        Spacer(Modifier.width(16.dp))
    }
    Column(Modifier.weight(1f)) {
        Text(title, style = MaterialTheme.typography.bodyLarge, color = color ?: MaterialTheme.colorScheme.onSurface)
        sub?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
    }
    value?.let { Text(it, Modifier.padding(start = 12.dp).widthIn(max = 170.dp), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.primary, maxLines = 1, overflow = TextOverflow.Ellipsis) }
    if (trailing != null) trailing()
}

@Composable
fun SwitchRow(icon: ImageVector?, title: String, on: Boolean, tile: Color = Tile.blue, enabled: Boolean = true, sub: String? = null, onChange: (Boolean) -> Unit) = Row(
    Modifier.fillMaxWidth().toggleable(on, enabled, role = Role.Switch, onValueChange = onChange).heightIn(min = 58.dp).padding(horizontal = 16.dp, vertical = 8.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    if (icon != null) {
        IconTile(icon, tile)
        Spacer(Modifier.width(16.dp))
    }
    Column(Modifier.weight(1f).padding(end = 12.dp)) {
        Text(title, style = MaterialTheme.typography.bodyLarge)
        sub?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
    }
    Switch(on, null, enabled = enabled)
}

@Composable
fun Page(title: String, s: AppState, content: @Composable ColumnScope.() -> Unit) = Scaffold(topBar = { BackBar(title, { s.back() }, pageColor) }, containerColor = pageColor) { pad ->
    Column(
        Modifier.padding(pad).consumeWindowInsets(pad).imePadding().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp), content = content,
    )
}

private fun onOff(on: Boolean) = tr(if (on) "On" else "Off")

@Composable
fun SettingsScreen(s: AppState) {
    val me = s.me ?: return
    var qr by remember { mutableStateOf(false) }
    var leaving by remember { mutableStateOf(false) }
    val name = remember(s.tick) { s.ghost?.profileName() ?: "" }
    Column(
        Modifier.fillMaxSize().background(pageColor).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = tabSpace()),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.offset(x = (-6).dp)) { TabTitle(tr("Settings")) }
        Surface({ s.screen = Screen.Profile }, shape = RoundedCornerShape(24.dp), color = cardColor) {
            Row(Modifier.fillMaxWidth().padding(14.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                MyAvatar(s, 60.dp)
                Column(Modifier.weight(1f)) {
                    Text(name.ifBlank { tr("Add your name") }, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(shortId(me), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                FilledTonalIconButton({ qr = true }) { Icon(Icons.Outlined.QrCode2, tr("My QR code")) }
            }
        }
        Section {
            SettingRow(Icons.Filled.Devices, tr("Linked devices"), (s.ghost?.devices()?.size ?: 0).toString(), Tile.orange) { s.screen = Screen.Devices }
        }
        Section {
            SettingRow(Icons.Filled.Notifications, tr("Notifications"), onOff(s.notifications), Tile.red) { s.screen = Screen.Notifications }
            SettingRow(Icons.Filled.Lock, tr("Privacy and security"), tile = Tile.green) { s.screen = Screen.Privacy }
            SettingRow(Icons.Filled.Key, tr("Backup and recovery"), tile = Tile.teal) { s.screen = Screen.Backup }
        }
        Section {
            SettingRow(Icons.Filled.Palette, tr("Appearance"), tr(s.theme.label), Tile.violet) { s.screen = Screen.Appearance }
            SettingRow(Icons.Filled.Dns, tr("Connection"), tr(if (s.online) "Connected" else "Connecting…"), Tile.grey) { s.screen = Screen.Network }
        }
        Section {
            UpdateRow(s)
            SettingRow(Icons.Filled.BugReport, tr("Report a problem"), tile = Tile.orange) { s.screen = Screen.Report }
        }
        Section {
            SettingRow(Icons.AutoMirrored.Filled.Logout, tr("Sign out"), tile = Tile.red, color = MaterialTheme.colorScheme.error) { leaving = true }
        }
        Text("Ghosting ${BuildConfig.VERSION_NAME}", Modifier.fillMaxWidth().padding(vertical = 8.dp), textAlign = TextAlign.Center, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    if (qr) MyQrSheet(s) { qr = false }
    if (leaving) SignOutDialog(s) { leaving = false }
}

@Composable
private fun SignOutDialog(s: AppState, onClose: () -> Unit) {
    var sure by remember { mutableStateOf(false) }
    val main = s.primary
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(tr("Sign out?")) },
        text = {
            Column {
                Text(tr(if (main) "This is your main device. Your account and chats are erased from it, and only a backup file with its 12 words brings them back." else "Your chats are erased from this device but stay on your main device. To come back, link it again."))
                if (main) Row(Modifier.fillMaxWidth().padding(top = 8.dp).toggleable(sure, role = Role.Checkbox) { sure = it }, verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(sure, null, Modifier.padding(end = 12.dp, top = 12.dp, bottom = 12.dp))
                    Text(tr("I have a backup, or don't need this account"))
                }
            }
        },
        confirmButton = { TextButton({ onClose(); s.act { it.signOut() } }, enabled = sure || !main) { Text(tr("Sign out"), color = MaterialTheme.colorScheme.error.copy(alpha = if (sure || !main) 1f else 0.4f)) } },
        dismissButton = {
            if (main) TextButton({ onClose(); s.screen = Screen.Backup }) { Text(tr("Back up")) }
            TextButton(onClose) { Text(tr("Cancel")) }
        },
    )
}

/** My ID, to be scanned or sent. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MyQrSheet(s: AppState, onClose: () -> Unit) {
    val me = s.me ?: return
    val ctx = LocalContext.current
    ModalBottomSheet(onClose, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(18.dp)) {
            Column(
                Modifier.background(strongColor, RoundedCornerShape(28.dp)).padding(24.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text(s.ghost?.profileName()?.ifBlank { null } ?: tr("My ID"), color = onStrong, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                QrImage(remember(me) { s.ghost?.contactCode() ?: me }, 220.dp)
                Text(me, Modifier.widthIn(max = 248.dp), color = onStrong, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                FilledTonalButton({ s.copy(me); s.toast = tr("ID copied"); onClose() }, Modifier.weight(1f).height(50.dp)) { Icon(Icons.Outlined.ContentCopy, null); Text("  " + tr("Copy")) }
                FilledTonalButton({
                    ctx.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, me), null))
                }, Modifier.weight(1f).height(50.dp)) { Icon(Icons.Outlined.Share, null); Text("  " + tr("Share")) }
            }
        }
    }
}

/** The name and picture my friends see. */
@Composable
fun ProfileScreen(s: AppState) {
    val me = s.me ?: return
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val saved = remember(s.tick) { s.ghost?.profileName() ?: "" }
    var naming by remember { mutableStateOf(false) }
    var qr by remember { mutableStateOf(false) }
    val tag = remember(s.tick) { s.ghost?.person(me)?.photo }
    fun save(name: String, photo: ByteArray?) {
        s.toast = null
        s.act { it.setProfile(name, photo) }
        if (s.toast == null) s.toast = tr("Saved")
    }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) scope.launch { bg { profilePhoto(readPicked(ctx, uri)) }.onSuccess { save(saved, it) }.onFailure { s.toast = errorText(it) } }
    }
    val choose = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
    Column(
        Modifier.fillMaxSize().background(pageColor).statusBarsPadding().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(top = 20.dp, bottom = tabSpace()),
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            Box(Modifier.clip(CircleShape).clickable(onClickLabel = tr("Change picture"), onClick = choose)) { MyAvatar(s, 116.dp) }
            Text(saved.ifBlank { tr("Add your name") }, Modifier.padding(top = 14.dp), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(tr(if (s.online) "Connected" else "Connecting…"), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Quick(Icons.Outlined.PhotoCamera, tr("Change picture"), false, Modifier.weight(1f)) { choose() }
            Quick(Icons.Outlined.Edit, tr("Rename"), false, Modifier.weight(1f)) { naming = true }
            Quick(Icons.Outlined.QrCode2, tr("My QR code"), false, Modifier.weight(1f)) { qr = true }
        }
        val hidden = remember(s.tick) { s.ghost?.hideProfile() == true }
        Section(note = tr(if (hidden) "Only people you chat with can see this." else "People you chat with and anyone who adds you can see this.")) {
            SettingRow(null, saved.ifBlank { tr("Add your name") }, sub = tr("Your name")) { naming = true }
            SettingRow(null, shortId(me), sub = tr("My ID"), trailing = { Icon(Icons.Outlined.ContentCopy, tr("Copy ID"), tint = MaterialTheme.colorScheme.primary) }) { s.copy(me); s.toast = tr("ID copied") }
        }
        if (tag != null) Section { SettingRow(Icons.Filled.Delete, tr("Remove picture"), tile = Tile.red, color = MaterialTheme.colorScheme.error) { save(saved, null) } }
    }
    if (naming) {
        var name by remember { mutableStateOf(saved) }
        AlertDialog(
            onDismissRequest = { naming = false },
            title = { Text(tr("Your name")) },
            text = { Field(name, tr("Name")) { name = it } },
            confirmButton = { TextButton({ naming = false; save(name, s.ghost?.photo(me)) }, enabled = name.trim() != saved) { Text(tr("Save")) } },
            dismissButton = { TextButton({ naming = false }) { Text(tr("Cancel")) } },
        )
    }
    if (qr) MyQrSheet(s) { qr = false }
}

@Composable
fun NotificationsScreen(s: AppState, activity: MainActivity) {
    // Asked again on coming back from the system settings.
    val allowed = remember(s.inactive) { Notes.allowed(activity) }
    fun change(on: Boolean) {
        if (on && !allowed) activity.startActivity(
            Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, activity.packageName),
        )
        s.changeNotifications(on)
    }
    val on = s.notifications && allowed
    var picking by remember { mutableStateOf(false) }
    if (picking) Choice(tr("What to show"), Reveal.entries, s.reveal, { tr(it.label) }, { picking = false }, s::changeReveal)
    Page(tr("Notifications"), s) {
        Section(note = if (s.reveal == Reveal.MESSAGE) tr("Android and apps that read notifications can see them.") else null) {
            SwitchRow(Icons.Filled.Notifications, tr("Show notifications"), on, Tile.red, onChange = ::change)
            if (on) SettingRow(Icons.Filled.Visibility, tr("What to show"), tr(s.reveal.label), Tile.blue) { picking = true }
            SwitchRow(Icons.Filled.PhonelinkLock, tr("Hide on the lock screen"), s.hideOnLockScreen, Tile.violet, enabled = on, onChange = s::changeHideOnLockScreen)
        }
        val host = s.pushEndpoint?.let { android.net.Uri.parse(it).host }
        // Asked again on coming back from the system's question about the battery.
        val limited = remember(s.inactive) { !Background.unrestricted(activity) }
        fun unlimited() = runCatching {
            @SuppressLint("BatteryLife") // the whole point of this switch, and only when it is turned on
            val ask = Intent(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, android.net.Uri.parse("package:${activity.packageName}"))
            activity.startActivity(ask)
        }
        Section(tr("When the app is asleep"), tr("Neither uses Google. While locked, you only hear that something may be waiting.")) {
            SwitchRow(Icons.Filled.Sync, tr("Stay connected"), s.background, Tile.blue, sub = tr("Uses more battery")) {
                s.changeBackground(it)
                if (it && limited) unlimited()
            }
            if (s.background && limited) SettingRow(Icons.Filled.BatteryAlert, tr("Android may stop it to save battery"), tr("Allow"), Tile.orange) { unlimited() }
            SwitchRow(
                Icons.Filled.Sensors, tr("Use a push app"), s.push, Tile.green,
                sub = if (!s.push) "UnifiedPush" else host ?: tr("Waiting for the push app…"),
            ) { s.changePush(activity, it) }
        }
    }
}

@Composable
fun PrivacyScreen(s: AppState, activity: MainActivity) {
    var quick by remember { mutableStateOf(BiometricKey.isEnabled(activity)) }
    val lockReady = remember(s.inactive) { BiometricKey.available(activity) }
    var duress by remember { mutableStateOf(s.ghost?.hasDuress() == true) }
    var asking by remember { mutableStateOf(false) }
    var locking by remember { mutableStateOf<Boolean?>(null) }
    var auto by remember { mutableStateOf(false) }
    var clip by remember { mutableStateOf(false) }
    var hideProfile by remember { mutableStateOf(s.ghost?.hideProfile() == true) }
    var timer by remember { mutableStateOf(false) }
    val ttl = remember(s.tick) { s.ghost?.defaultTtl() }
    var showBlocked by remember { mutableStateOf(false) }
    val blocked = remember(s.tick) { s.ghost?.blocked() ?: emptyList() }
    fun setQuick(on: Boolean) {
        val g = s.ghost ?: return
        if (!on) {
            BiometricKey.clear(activity)
            quick = false
        } else if (!lockReady) activity.startActivity(Intent(android.provider.Settings.ACTION_SECURITY_SETTINGS))
        else runCatching { BiometricKey.encryptCipher(activity) }.onFailure { s.toast = BiometricKey.failed(activity, it) }.onSuccess { cipher ->
            BiometricKey.prompt(activity, tr("Quick unlock"), cipher, onSuccess = { c ->
                runCatching { BiometricKey.save(activity, c, g.dataKey()) }
                    .onSuccess { quick = true }.onFailure { s.toast = BiometricKey.failed(activity, it) }
            }, onError = { s.toast = it })
        }
    }
    fun minutes(m: Int) = if (m == 0) tr("Now") else tr("%d min", m)
    Page(tr("Privacy and security"), s) {
        Section(tr("App lock"), if (s.lockOff) tr("Anyone who can open this phone can read your chats.") else null) {
            SwitchRow(Icons.Filled.Lock, tr("Lock the app"), !s.lockOff, Tile.red) { locking = it }
            if (s.lockOff) return@Section
            SwitchRow(Icons.Filled.Fingerprint, tr("Quick unlock"), quick, Tile.green, sub = tr(if (lockReady || quick) "Fingerprint, face or PIN" else "Set up a screen lock first"), onChange = ::setQuick)
            SettingRow(Icons.Filled.Timer, tr("Auto-lock"), minutes(s.autoLockMinutes), Tile.blue) { auto = true }
            SwitchRow(Icons.Filled.PhonelinkLock, tr("Lock when the screen turns off"), s.lockOnScreenOff, Tile.violet, onChange = s::changeLockOnScreenOff)
        }
        if (!s.lockOff) Section(note = tr("Entering it on the lock screen erases this phone's data.")) {
            SettingRow(Icons.Filled.Emergency, tr("Emergency password"), onOff(duress), Tile.red) { asking = true }
        }
        Section(tr("Who sees what"), tr("Anyone who has your ID sees your name and picture when they add you.")) {
            SwitchRow(Icons.Filled.AccountCircle, tr("Show my profile when added"), !hideProfile, Tile.green) { on -> hideProfile = !on; s.act { it.setHideProfile(!on) } }
        }
        Section(tr("Messages")) {
            SettingRow(Icons.Filled.Timer, tr("Timer for new chats"), ttlText(ttl), Tile.pink) { timer = true }
            SettingRow(Icons.Filled.Block, tr("Blocked people"), "${blocked.size}", Tile.red) { showBlocked = true }
            SwitchRow(Icons.Filled.ScreenshotMonitor, tr("Block screenshots"), s.blockScreenshots, Tile.orange) { s.changeBlockScreenshots(activity, it) }
            SettingRow(Icons.Filled.ContentPaste, tr("Clear clipboard"), tr("%d sec", s.clipboardSeconds), Tile.teal) { clip = true }
        }
    }
    if (timer) Choice(tr("Timer for new chats"), TTL_CHOICES, ttl, { ttlText(it) }, { timer = false }) { t -> s.act { it.setDefaultTtl(t) } }
    if (auto) Choice(tr("Auto-lock"), listOf(0, 1, 5, 15), s.autoLockMinutes, ::minutes, { auto = false }, s::changeAutoLock)
    if (clip) Choice(tr("Clear clipboard"), listOf(15, 30, 60), s.clipboardSeconds, { tr("%d sec", it) }, { clip = false }, s::changeClipboardSeconds)
    if (showBlocked) AlertDialog(
        onDismissRequest = { showBlocked = false },
        title = { Text(tr("Blocked people")) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                if (blocked.isEmpty()) Text(tr("Nothing here"))
                blocked.forEach { p -> PersonRow(p.name, s.photo(p.id, p.photo), trailing = { TextButton({ s.act { it.setBlocked(p.id, false) } }) { Text(tr("Unblock")) } }, onClick = null) }
            }
        },
        confirmButton = { TextButton({ showBlocked = false }) { Text(tr("Close")) } },
    )
    locking?.let { LockDialog(s, it) { locking = null } }
    if (asking) DuressDialog(s, duress, { asking = false }) { duress = it }
}

/** The password is asked for both ways: whoever turned the lock on without knowing it would be locked out for good. */
@Composable
private fun LockDialog(s: AppState, on: Boolean, onClose: () -> Unit) {
    val scope = rememberCoroutineScope()
    var pass by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    AlertDialog(
        onDismissRequest = { if (!busy) onClose() },
        title = { Text(tr(if (on) "Turn on the app lock?" else "Turn off the app lock?")) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(tr(if (on) "From then on, this password opens the app." else "Anyone who can open this phone can read your chats."))
                PasswordField(pass, tr("Your password")) { pass = it }
                error?.let { Text(rustText(it), color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            TextButton({
                val g = s.ghost ?: return@TextButton
                busy = true
                error = null
                scope.launch {
                    bg { g.openKey(pass) }.mapCatching { if (on) s.turnLockOn() else s.turnLockOff(it) }.onSuccess { onClose() }.onFailure { error = it.message ?: it.javaClass.simpleName }
                    busy = false
                }
            }, enabled = !busy && pass.isNotEmpty()) {
                if (busy) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Text(tr(if (on) "Turn on" else "Turn off"))
            }
        },
        dismissButton = { TextButton(onClose, enabled = !busy) { Text(tr("Cancel")) } },
    )
}

@Composable
private fun DuressDialog(s: AppState, on: Boolean, onClose: () -> Unit, onChanged: (Boolean) -> Unit) {
    val scope = rememberCoroutineScope()
    var pass by remember { mutableStateOf("") }
    var new by remember { mutableStateOf("") }
    var confirm by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    AlertDialog(
        onDismissRequest = { if (!busy) onClose() },
        title = { Text(tr("Emergency password")) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(tr("If you are forced to unlock, enter this instead. Everything here is erased at once and can't be undone."))
                PasswordField(pass, tr("Your password")) { pass = it }
                PasswordField(new, tr("Emergency password (8+ characters)")) { new = it }
                PasswordField(confirm, tr("Confirm password")) { confirm = it }
                error?.let { Text(rustText(it), color = MaterialTheme.colorScheme.error) }
                if (on) TextButton({
                    runCatching { s.ghost?.removeDuress() }.onSuccess { onChanged(false); onClose() }.onFailure { error = it.message }
                }, enabled = !busy) { Text(tr("Turn off"), color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            TextButton({
                val g = s.ghost ?: return@TextButton
                if (new != confirm) {
                    error = "Passwords don't match"
                    return@TextButton
                }
                busy = true
                error = null
                scope.launch {
                    bg { g.setDuress(pass, new) }
                        .onSuccess { onChanged(true); onClose(); s.toast = tr("Emergency password is on") }
                        .onFailure { error = it.message }
                    busy = false
                }
            }, enabled = !busy && pass.isNotEmpty() && new.isNotEmpty()) {
                if (busy) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Text(tr("Turn on"))
            }
        },
        dismissButton = { TextButton(onClose, enabled = !busy) { Text(tr("Cancel")) } },
    )
}

@Composable
fun BackupScreen(s: AppState, activity: MainActivity) {
    val scope = rememberCoroutineScope()
    var recovery by remember { mutableStateOf(s.ghost?.hasRecovery() == true) }
    var making by remember { mutableStateOf(false) }
    val ready = remember(s.tick) { s.ghost?.canBackup() == true }
    var messages by remember { mutableStateOf(true) }
    val file = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val g = s.ghost
        if (uri != null && g != null) scope.launch {
            bg { writeTo(activity, uri, g.backup(messages)) }.onSuccess { s.toast = tr("Saved") }.onFailure { s.toast = errorText(it) }
        }
    }
    Page(tr("Backup and recovery"), s) {
        Section(note = tr("12 words that open your data if you forget the password.")) {
            SettingRow(Icons.Filled.Key, tr("Recovery phrase"), onOff(recovery), Tile.teal) { making = true }
        }
        if (s.primary) Section(tr("Account backup"), if (ready) tr("Restoring needs your 12 words. Files are not included.") else tr("Create a new recovery phrase first.")) {
            SwitchRow(Icons.Filled.Forum, tr("Include my messages"), messages, Tile.blue, enabled = ready) { messages = it }
            Box(Modifier.padding(16.dp)) { BigButton(tr("Save backup…"), ready) { file.launch("ghosting-${java.time.LocalDate.now()}.backup") } }
        }
    }
    if (making) MakeRecoveryDialog(s, recovery, { making = false }) { recovery = it }
}

@Composable
fun AppearanceScreen(s: AppState) {
    var languages by remember { mutableStateOf(false) }
    Page(tr("Appearance"), s) {
        Section(tr("Theme")) {
            Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                ThemeMode.entries.forEach { mode -> ThemeCard(mode, mode == s.theme, Modifier.weight(1f)) { s.changeTheme(mode) } }
            }
        }
        Section {
            SettingRow(Icons.Filled.Wallpaper, tr("Chat theme"), tr(s.look.preset.label), Tile.pink) { s.screen = Screen.Theme(null) }
            SettingRow(Icons.Filled.Language, tr("Language"), Lang.name(Lang.pref), Tile.violet) { languages = true }
        }
    }
    if (languages) Choice(tr("Language"), Lang.options, Lang.pref, { Lang.name(it) }, { languages = false }, s::changeLanguage)
}

/** Something to pick by how it looks, with its name below. */
@Composable
private fun LookCard(label: String, on: Boolean, modifier: Modifier, onClick: () -> Unit, picture: @Composable BoxScope.() -> Unit) {
    val edge by animateColorAsState(if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant, label = "edge")
    val source = remember { MutableInteractionSource() }
    Column(
        modifier.press(source).selectable(on, source, null, role = Role.RadioButton, onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.fillMaxWidth().height(116.dp).border(2.dp, edge, RoundedCornerShape(16.dp)).padding(4.dp).clip(RoundedCornerShape(12.dp)), content = picture)
        Text(label, style = MaterialTheme.typography.labelLarge, color = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface, maxLines = 1)
    }
}

/** Three bubbles in a tiny chat. */
fun DrawScope.tinyChat(theirs: Color, mine: Color) {
    val r = CornerRadius(8.dp.toPx())
    val h = 18.dp.toPx()
    drawRoundRect(theirs, Offset(size.width * 0.08f, size.height * 0.16f), Size(size.width * 0.62f, h), r)
    drawRoundRect(mine, Offset(size.width * 0.3f, size.height * 0.42f), Size(size.width * 0.62f, h), r)
    drawRoundRect(theirs, Offset(size.width * 0.08f, size.height * 0.68f), Size(size.width * 0.44f, h), r)
}

@Composable
private fun ThemeCard(mode: ThemeMode, on: Boolean, modifier: Modifier, onClick: () -> Unit) = LookCard(tr(mode.label), on, modifier, onClick) {
    val day = LocalLook.current.skin(false)
    val night = LocalLook.current.skin(true)
    Canvas(Modifier.fillMaxSize()) {
        fun half(from: Float, to: Float, back: Color, theirs: Color, mine: Color) = clipRect(left = from, right = to) { drawRect(back); tinyChat(theirs, mine) }
        val mid = when (mode) { ThemeMode.LIGHT -> size.width; ThemeMode.DARK -> 0f; ThemeMode.SYSTEM -> size.width / 2 }
        half(0f, mid, day.back, day.theirs, day.mine)
        half(mid, size.width, night.back, night.theirs, night.mine)
    }
}

/** Where reports of problems go. */
private const val SUPPORT = "orion_you34@proton.me"

@Composable
fun ReportScreen(s: AppState) {
    val g = s.ghost ?: return
    val ctx = LocalContext.current
    var text by remember { mutableStateOf(g.report("Ghosting ${BuildConfig.VERSION_NAME}, Android ${Build.VERSION.RELEASE}, ${Build.MODEL}")) }
    Page(tr("Report a problem"), s) {
        Section(note = tr("Only what you see here is sent, and only when you send it.")) {
            Box(Modifier.padding(16.dp)) {
                OutlinedTextField(text, { text = it }, Modifier.fillMaxWidth(), label = { Text(tr("What went wrong?")) }, minLines = 10, shape = RoundedCornerShape(14.dp))
            }
        }
        BigButton(tr("Write an email")) {
            val mail = Intent(Intent.ACTION_SENDTO, "mailto:$SUPPORT?subject=Ghosting&body=${Uri.encode(text)}".toUri())
            runCatching { ctx.startActivity(mail) }.onFailure { s.toast = tr("No mail app found. Copy it instead.") }
        }
        TextButton({ SecureClipboard.copy(ctx, "$SUPPORT\n\n$text", 60); s.toast = tr("Copied") }, Modifier.fillMaxWidth()) { Text(tr("Copy")) }
        Text(SUPPORT, Modifier.fillMaxWidth(), textAlign = TextAlign.Center, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
fun NetworkScreen(s: AppState) {
    val g = s.ghost ?: return
    val tor = remember(s.tick, s.online) { g.proxy() } == TOR
    var proxy by remember(tor) { mutableStateOf(if (tor) "" else g.proxy()) }
    var ready by remember { mutableIntStateOf(0) }
    if (tor && !s.online) LaunchedEffect(Unit) { while (true) { ready = torProgress()?.toInt() ?: 0; delay(400) } }
    Page(tr("Connection"), s) {
        Section {
            SettingRow(if (s.online) Icons.Filled.CloudDone else Icons.Filled.CloudSync, tr(if (s.online) "Connected" else "Connecting…"), tile = if (s.online) Tile.green else Tile.orange)
        }
        Section(note = tr("Hides your IP address from everyone, us included. Messages take a little longer.")) {
            val state = if (!tor) null else if (s.online) tr("Connected through Tor") else "${tr("Connecting to Tor…")} $ready%"
            SwitchRow(Icons.Filled.Cyclone, tr("Use Tor"), tor, Tile.violet, sub = state) { on -> s.act { it.setNetwork(SERVER, if (on) TOR else "") } }
        }
        AnimatedVisibility(!tor) {
            Column {
                Section(tr("Proxy"), tr("SOCKS5. If it's down, nothing is sent.")) {
                    Box(Modifier.padding(16.dp)) { Field(proxy, "host:port", hint = "127.0.0.1:1080") { proxy = it } }
                }
                BigButton(tr("Save"), proxy != g.proxy()) { s.toast = null; s.act { it.setNetwork(SERVER, proxy) }; if (s.toast == null) s.toast = tr("Saved") }
            }
        }
    }
}

@Composable
fun DevicesScreen(s: AppState) {
    val devices = remember(s.tick) { s.ghost?.devices() ?: emptyList() }
    var scanning by remember { mutableStateOf(false) }
    var revoke by remember { mutableStateOf<String?>(null) }
    var code by remember { mutableStateOf("") }
    var linking by remember { mutableStateOf<String?>(null) }
    Page(tr("Linked devices"), s) {
        if (s.primary) BigButton(tr("Link a new device")) { scanning = true }
        Section(note = tr(if (s.primary) "Revoke a device you lost: it erases itself when it connects." else "Manage devices on your main device.")) {
            devices.forEach { d ->
                val phone = d.name.startsWith("Android")
                SettingRow(
                    if (phone) Icons.Filled.Smartphone else Icons.Filled.Computer, d.name, tile = if (phone) Tile.green else Tile.blue,
                    sub = if (d.`this`) tr("This device") else shortId(d.id),
                    trailing = if (s.primary && !d.`this`) ({ TextButton({ revoke = d.id }) { Text(tr("Revoke"), color = MaterialTheme.colorScheme.error) } }) else null,
                )
            }
        }
        if (s.primary) Section(tr("Or paste a link code")) {
            Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
                Field(code, tr("Link code"), Modifier.weight(1f)) { code = it }
                TextButton({ linking = code.trim(); code = "" }, enabled = code.isNotBlank()) { Text(tr("Link")) }
            }
        }
    }
    if (scanning) ScanDialog(tr("Scan the QR on the new device"), { scanning = false }) { c ->
        scanning = false
        linking = c
    }
    linking?.let { c -> LinkDialog(s, c) { linking = null } }
    revoke?.let { id ->
        Confirm(tr("Revoke this device?"), tr("It can't read new messages any more and erases its data the next time it connects."), tr("Revoke"), { revoke = null }) { s.act { it.revokeDevice(id) } }
    }
}

/** Whether the new device also gets what was said before. */
@Composable
private fun LinkDialog(s: AppState, code: String, onClose: () -> Unit) {
    var history by remember { mutableStateOf(true) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(tr("Link this device?")) },
        text = {
            Column {
                Text(tr("It can read and write everything in your chats."))
                SwitchRow(null, tr("Copy my chats to it"), history, sub = tr("With the newest 50 MB of files")) { history = it }
            }
        },
        confirmButton = { TextButton({ onClose(); s.work({ s.toast = tr("Device linked") }) { it.linkDevice(code, history) } }) { Text(tr("Link")) } },
        dismissButton = { TextButton(onClose) { Text(tr("Cancel")) } },
    )
}
