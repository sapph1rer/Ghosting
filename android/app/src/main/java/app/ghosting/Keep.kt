package app.ghosting

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.CloudUpload
import androidx.compose.material.icons.filled.FolderOpen
import androidx.compose.material.icons.filled.Forum
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.PhonelinkSetup
import androidx.compose.material.icons.filled.Save
import androidx.compose.material.icons.filled.Security
import androidx.compose.material.icons.outlined.QrCodeScanner
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.time.LocalDate
import kotlinx.coroutines.launch
import uniffi.ghosting_ffi.AutoBackup
import uniffi.ghosting_ffi.DeviceView
import uniffi.ghosting_ffi.Remind

/** Ours, so that no file the user saved themselves is ever deleted. */
private val AUTO = Regex("ghosting-auto-\\d{4}-\\d{2}-\\d{2}\\.backup")
private const val BOTH = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

/** Which of our backups go: all but the three newest. */
fun oldBackups(names: List<String>) = names.filter(AUTO::matches).sorted().dropLast(3)

/** Today's file in the chosen folder; the oldest of those made before go. */
fun writeAuto(ctx: Context, place: String, bytes: ByteArray) {
    val tree = Uri.parse(place)
    val folder = DocumentsContract.getTreeDocumentId(tree)
    val had = HashMap<String, Uri>()
    val list = DocumentsContract.buildChildDocumentsUriUsingTree(tree, folder)
    ctx.contentResolver.query(list, arrayOf(Document.COLUMN_DISPLAY_NAME, Document.COLUMN_DOCUMENT_ID), null, null, null)?.use {
        while (it.moveToNext()) had[it.getString(0) ?: continue] = DocumentsContract.buildDocumentUriUsingTree(tree, it.getString(1))
    }
    val name = "ghosting-auto-${LocalDate.now()}.backup"
    val file = had[name] ?: DocumentsContract.createDocument(ctx.contentResolver, DocumentsContract.buildDocumentUriUsingTree(tree, folder), "application/octet-stream", name)
    writeTo(ctx, file ?: error(tr("Couldn't write the file")), bytes)
    oldBackups((had.keys + name).toList()).forEach { old -> had[old]?.let { runCatching { DocumentsContract.deleteDocument(ctx.contentResolver, it) } } }
}

/** "Documents/Ghosting" from the address of a folder. */
private fun folderName(place: String) = runCatching { DocumentsContract.getTreeDocumentId(Uri.parse(place)).substringAfter(':').ifEmpty { "/" } }.getOrDefault("")

/** Above the chats, when there is no backup or only an old one. */
@Composable
fun BackupBar(s: AppState) {
    val why = remember(s.tick) { s.ghost?.backupReminder() } ?: return
    val (title, text) = when (why) {
        Remind.NEVER -> "Back up your account" to "Lose this device, lose the account"
        Remind.OLD -> "Back up your account" to "The last one is over a month old"
        Remind.FAILING -> "Backups stopped" to "No new one for a week"
    }
    Surface({ s.screen = Screen.Backup }, Modifier.padding(horizontal = 14.dp, vertical = 5.dp).fillMaxWidth(), shape = RoundedCornerShape(20.dp), color = MaterialTheme.colorScheme.surfaceContainerHigh) {
        Row(Modifier.padding(start = 16.dp, end = 6.dp, top = 8.dp, bottom = 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Icon(Icons.Filled.Security, null, tint = Tile.orange)
            Column(Modifier.weight(1f)) {
                Text(tr(title), style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
                Text(tr(text), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            IconButton({ s.act { it.remindLater() } }) { Icon(Icons.Filled.Close, tr("Later")) }
        }
    }
}

/** For the settings: only when something is wrong. */
fun backupState(s: AppState) = when (s.ghost?.backupReminder()) {
    null -> null
    Remind.NEVER -> tr("Not backed up")
    else -> tr("Out of date")
}

@Composable
fun BackupScreen(s: AppState, activity: MainActivity) {
    val scope = rememberCoroutineScope()
    var recovery by remember { mutableStateOf(s.ghost?.hasRecovery() == true) }
    var making by remember { mutableStateOf(false) }
    var moving by remember { mutableStateOf(false) }
    val ready = remember(s.tick) { s.ghost?.canBackup() == true }
    val at = remember(s.tick) { s.ghost?.backupAt() ?: 0UL }
    val auto = remember(s.tick) { s.ghost?.autoBackup() }
    val safe = remember(s.tick) { s.ghost?.safe() }
    var messages by remember { mutableStateOf(true) }
    val file = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val g = s.ghost
        if (uri != null && g != null) scope.launch {
            bg { writeTo(activity, uri, g.backup(messages)) }.onSuccess { s.act { it.backedUp() }; s.toast = tr("Saved") }.onFailure { s.toast = errorText(it) }
        }
    }
    /** The right to a folder outlives a restart only when asked for, and the old one is given back. */
    fun use(new: AutoBackup?) {
        val old = auto?.place
        s.act { it.setAutoBackup(new) }
        if (old != null && old != new?.place) runCatching { activity.contentResolver.releasePersistableUriPermission(Uri.parse(old), BOTH) }
        s.backUpNow()
    }
    val folder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) runCatching { activity.contentResolver.takePersistableUriPermission(uri, BOTH) }
            .onSuccess { use(AutoBackup(uri.toString(), auto?.messages ?: true)) }.onFailure { s.toast = errorText(it) }
    }
    Page(tr("Backup and recovery"), s) {
        Section(note = tr(if (s.primary) "12 words that reset a forgotten password, open your backups, and sign you in on a new device." else "12 words that reset a forgotten password on this device. To sign in on a new one, use those of your main device.")) {
            SettingRow(Icons.Filled.Key, tr("Recovery phrase"), tr(if (recovery) "On" else "Off")) { making = true }
        }
        if (s.primary) {
            val on = ready && safe?.on == true
            Section(tr("Sign in with the 12 words"), tr("Your contacts, groups and settings, encrypted here before they go to our server. We can't open the copy or tell whose it is. With messages, whoever gets your words can read them too.")) {
                SwitchRow(
                    Icons.Filled.CloudUpload, tr("Keep a copy on the server"), on, enabled = ready,
                    sub = if (!on) null else if (safe?.at == 0UL) tr("On its way…") else tr("Last: %s", dayLabel(safe!!.at)),
                ) { x -> s.act { it.setSafe(x, safe?.messages == true) } }
                SwitchRow(Icons.Filled.Forum, tr("Include my messages"), on && safe?.messages == true, enabled = on) { x -> s.act { it.setSafe(true, x) } }
            }
            Section(tr("Account backup"), if (ready) tr("Restoring needs your 12 words. Files are not included.") else tr(if (recovery) "Create a new recovery phrase first." else "Create a recovery phrase first.")) {
                SettingRow(Icons.Filled.Save, tr("Save backup…"), sub = if (at == 0UL) tr("Never backed up") else tr("Last: %s", dayLabel(at)), onClick = if (ready) ({ file.launch("ghosting-${LocalDate.now()}.backup") }) else null)
                SwitchRow(Icons.Filled.Forum, tr("Include my messages"), auto?.messages ?: messages, enabled = ready) { on ->
                    messages = on
                    auto?.let { use(AutoBackup(it.place, on)) }
                }
            }
            Section(note = tr("The three newest are kept. A file on this phone is lost with it: copy one elsewhere now and then.")) {
                SwitchRow(Icons.Filled.History, tr("Back up every day"), auto != null, enabled = ready || auto != null) { on -> if (on) folder.launch(null) else use(null) }
                auto?.let { SettingRow(Icons.Filled.FolderOpen, tr("Choose another folder"), sub = folderName(it.place)) { folder.launch(null) } }
            }
            Section(note = tr("Your chats go along, and the new device becomes the main one. This one stays linked.")) {
                SettingRow(Icons.Filled.PhonelinkSetup, tr("Move to a new device")) { moving = true }
            }
        }
    }
    if (making) MakeRecoveryDialog(s, recovery, { making = false }) { recovery = it }
    if (moving) MainDeviceDialog(s, null) { moving = false }
}

/** Another device becomes the main one. `device`: one that is linked already; null: a new one, by its code. */
@Composable
fun MainDeviceDialog(s: AppState, device: DeviceView?, onClose: () -> Unit) {
    var code by remember { mutableStateOf("") }
    var pass by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var scanning by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    AlertDialog(
        onDismissRequest = { if (!busy) onClose() },
        title = { Text(device?.let { tr("Make %s your main device?", it.name) } ?: tr("Move to a new device")) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
                Text(tr(if (device != null) "Only the main device can link and revoke devices and make backups. This one stays linked." else "Open Ghosting on the new device, choose \"I have an account\", then \"With my other device\", and enter its code here. Keep both open until it says it is done."))
                if (device == null) Row(verticalAlignment = Alignment.CenterVertically) {
                    Field(code, tr("Link code"), Modifier.weight(1f)) { code = it.trim() }
                    IconButton({ scanning = true }) { Icon(Icons.Outlined.QrCodeScanner, tr("Scan QR code"), tint = MaterialTheme.colorScheme.primary) }
                }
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
                    bg { if (device != null) g.handOver(pass, device.id) else g.moveTo(pass, code) }
                        .onSuccess { onClose(); s.toast = tr("On its way. Keep both devices open.") }
                        .onFailure { error = it.message }
                    busy = false
                    s.refresh()
                }
            }, enabled = !busy && pass.isNotEmpty() && (device != null || code.isNotEmpty())) {
                if (busy) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Text(tr("Continue"))
            }
        },
        dismissButton = { TextButton(onClose, enabled = !busy) { Text(tr("Cancel")) } },
    )
    if (scanning) ScanDialog(tr("Scan the QR on the new device"), { scanning = false }) { scanning = false; code = it.trim() }
}
