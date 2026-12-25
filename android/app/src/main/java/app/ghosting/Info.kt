package app.ghosting

import androidx.compose.material3.OutlinedTextField
import androidx.compose.foundation.clickable
import android.content.Intent
import androidx.compose.foundation.layout.Box
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.QrCode2
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Wallpaper
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.Shield
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.ui.platform.LocalContext
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.filled.Block
import androidx.compose.material.icons.filled.ChatBubble
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.NotificationsOff
import androidx.compose.material.icons.filled.PersonAdd
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.Timer
import androidx.compose.material.icons.filled.Verified
import androidx.compose.material.icons.filled.VerifiedUser
import androidx.compose.material.icons.outlined.PersonRemove
import androidx.compose.material3.AlertDialog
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.ghosting_ffi.PersonView
import uniffi.ghosting_ffi.safetyNumber
import uniffi.ghosting_ffi.sameIdentity
import uniffi.ghosting_ffi.shortId

@Composable
fun ChatInfoScreen(s: AppState, id: String) {
    val chat = s.chats.firstOrNull { it.id == id } ?: run { s.screen = Screen.Chats; return }
    val me = s.me ?: return
    var rename by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    var timer by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<PersonView?>(null) }
    var leaving by remember { mutableStateOf(false) }
    var blocking by remember { mutableStateOf(false) }
    Page("", s) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            ChatAvatar(s, chat, 112.dp)
            Row(Modifier.padding(top = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(chat.title, Modifier.weight(1f, fill = false), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (chat.verified) Icon(Icons.Filled.Verified, tr("Verified"), Modifier.padding(start = 6.dp), tint = Brand.green)
            }
            Text(
                if (chat.group) tr("%d members", chat.members.size) else if (chat.notes) tr("Only on your devices") else if (chat.selfNamed) tr("Name they chose themselves") else shortId(id),
                style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Row(Modifier.fillMaxWidth().padding(top = 18.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Quick(Icons.Filled.ChatBubble, tr("Message"), false, Modifier.weight(1f)) { s.screen = Screen.Conversation(id) }
                Quick(if (chat.muted) Icons.Filled.NotificationsOff else Icons.Filled.Notifications, tr(if (chat.muted) "Unmute" else "Mute"), chat.muted, Modifier.weight(1f)) { s.act { it.setMuted(id, !chat.muted) } }
                Quick(Icons.Filled.PushPin, tr(if (chat.pinned) "Unpin" else "Pin"), chat.pinned, Modifier.weight(1f)) { s.act { it.setPinned(id, !chat.pinned) } }
                if (!chat.notes) Quick(Icons.Filled.Edit, tr("Rename"), false, Modifier.weight(1f)) { rename = true }
            }
        }
        Section {
            SettingRow(Icons.Filled.Timer, tr("Disappearing messages"), ttlText(chat.ttl), Tile.violet) { timer = true }
            SettingRow(Icons.Filled.Wallpaper, tr("Chat theme"), Look.parse(chat.theme)?.let { tr(it.preset.label) } ?: tr("Same as others"), Tile.pink) { s.screen = Screen.Theme(id) }
            if (!chat.group && !chat.notes) SettingRow(Icons.Filled.VerifiedUser, tr("Verify identity"), tr(if (chat.verified) "Verified" else "Not verified"), Tile.green) { s.screen = Screen.Safety(id) }
            if (!chat.group && !chat.notes) SettingRow(Icons.Filled.ContentCopy, tr("Copy ID"), tile = Tile.blue) { s.copy(id); s.toast = tr("ID copied") }
        }
        val edit = remember(s.tick) { s.ghost?.canEditGroup(id) == true }
        val owner = remember(s.tick) { s.ghost?.isGroupOwner(id) == true }
        if (edit) InviteSection(s, id)
        if (chat.group) Section(tr("Members (%d)", chat.members.size)) {
            val people = remember(chat.members, s.tick) { chat.members.mapNotNull { m -> s.ghost?.person(m) } }
            if (edit) SettingRow(Icons.Filled.PersonAdd, tr("Add people"), tile = Tile.green) { adding = true }
            people.forEach { p ->
                val known = p.id != me && s.chats.any { it.id == p.id }
                PersonRow(
                    p.name, s.photo(p.id, p.photo), sub = if (p.id == chat.admin) tr("Owner") else if (p.id in chat.admins) tr("Admin") else null,
                    trailing = {
                        if (edit && p.id != me && p.id != chat.admin) Box {
                            var open by remember { mutableStateOf(false) }
                            val admin = p.id in chat.admins
                            IconButton({ open = true }) { Icon(Icons.Outlined.MoreVert, tr("Menu"), tint = MaterialTheme.colorScheme.onSurfaceVariant) }
                            DropdownMenu(open, { open = false }, shape = RoundedCornerShape(16.dp)) {
                                if (owner) DropdownMenuItem({ Text(tr(if (admin) "Remove as admin" else "Make admin")) }, { open = false; s.act { it.setAdmin(id, p.id, !admin) } }, leadingIcon = { Icon(Icons.Outlined.Shield, null) })
                                if (owner || !admin) DropdownMenuItem({ Text(tr("Remove from group")) }, { open = false; removing = p }, leadingIcon = { Icon(Icons.Outlined.PersonRemove, null) })
                            }
                        }
                    },
                    lead = if (p.id == me) ({ MyAvatar(s, 46.dp) }) else null,
                    onClick = if (known) ({ s.screen = Screen.Conversation(p.id) }) else null,
                )
            }
        }
        Section {
            val red = MaterialTheme.colorScheme.error
            if (chat.group && !chat.left) SettingRow(Icons.AutoMirrored.Filled.Logout, tr("Leave group"), tile = Tile.red, color = red) { leaving = true }
            if (!chat.group && !chat.notes) SettingRow(Icons.Filled.Block, tr(if (chat.blocked) "Unblock" else "Block"), tile = Tile.red, color = red) { if (chat.blocked) s.act { it.setBlocked(id, false) } else blocking = true }
            SettingRow(Icons.Filled.Delete, tr("Delete chat"), tile = Tile.red, color = red) { deleting = true }
        }
    }
    if (timer) Choice(tr("Disappearing messages"), TTL_CHOICES, chat.ttl, { ttlText(it) }, { timer = false }) { t -> if (t != chat.ttl) s.act { it.setTtl(id, t) } }
    if (rename) RenameDialog(s, chat) { rename = false }
    if (adding) {
        var picks by remember { mutableStateOf(setOf<String>()) }
        AlertDialog(
            onDismissRequest = { adding = false },
            title = { Text(tr("Add people")) },
            text = { PickPeople(s, chat.members, picks, Modifier.heightIn(max = 340.dp)) { picks = it } },
            confirmButton = { TextButton({ adding = false; s.act { it.addMembers(id, picks.toList()) } }, enabled = picks.isNotEmpty()) { Text(tr("Add")) } },
            dismissButton = { TextButton({ adding = false }) { Text(tr("Cancel")) } },
        )
    }
    removing?.let { p -> Confirm(tr("Remove %s from the group?", p.name), null, tr("Remove"), { removing = null }) { s.act { it.removeMember(id, p.id) } } }
    if (blocking) BlockDialog(chat.name, { blocking = false }) { s.act { it.setBlocked(id, true) } }
    if (leaving) Confirm(tr("Leave this group?"), null, tr("Leave group"), { leaving = false }) { s.act { it.leaveGroup(id) } }
    if (deleting) DeleteChats(s, listOf(id), { deleting = false }) { s.screen = Screen.Chats }
}

/** The way in for anyone who has the link. */
@Composable
private fun InviteSection(s: AppState, id: String) {
    val link = remember(s.tick) { s.ghost?.invite(id) }
    val ctx = LocalContext.current
    var showing by remember { mutableStateOf(false) }
    Section(tr("Invite link"), tr("Anyone with the link can join while one of your devices is online.")) {
        SwitchRow(Icons.Filled.Link, tr("Allow joining by link"), link != null, Tile.blue) { on -> s.act { it.setInvite(id, on) } }
        if (link != null) {
            SettingRow(Icons.Filled.QrCode2, tr("Show QR code"), tile = Tile.violet) { showing = true }
            SettingRow(Icons.Filled.ContentCopy, tr("Copy link"), tile = Tile.teal) { s.copy(link); s.toast = tr("Link copied") }
            SettingRow(Icons.Filled.Share, tr("Share"), tile = Tile.green) {
                ctx.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, link), null))
            }
            SettingRow(Icons.Filled.Refresh, tr("Make a new link"), tile = Tile.orange, sub = tr("The old one stops working")) { s.act { it.setInvite(id, true) }; s.toast = tr("New link made") }
        }
    }
    if (showing && link != null) AlertDialog(
        onDismissRequest = { showing = false },
        text = { Box(Modifier.fillMaxWidth(), Alignment.Center) { QrImage(link, 240.dp) } },
        confirmButton = { TextButton({ showing = false }) { Text(tr("Close")) } },
    )
}

@Composable
fun Quick(icon: ImageVector, label: String, on: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val back by animateColorAsState(if (on) MaterialTheme.colorScheme.primaryContainer else cardColor, label = "quick")
    Surface(onClick, modifier.press(source), shape = RoundedCornerShape(18.dp), color = back, interactionSource = source) {
        Column(Modifier.padding(vertical = 12.dp, horizontal = 4.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Icon(icon, null, tint = MaterialTheme.colorScheme.primary)
            Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Compared in person: if both see the same number, nobody sits in between. */
@Composable
fun SafetyScreen(s: AppState, id: String) {
    val chat = s.chats.firstOrNull { it.id == id } ?: run { s.screen = Screen.Chats; return }
    val me = s.me ?: return
    var scanning by remember { mutableStateOf(false) }
    var pasting by remember { mutableStateOf(false) }
    val number = remember(id) { safetyNumber(me, id) }
    val devices = remember(id, s.tick) { s.ghost?.deviceKeys(id).orEmpty() }
    fun compare(said: String) {
        if (sameIdentity(me, id, said)) {
            s.act { it.setVerified(id, true) }
            s.toast = tr("They match. Identity verified.")
        } else s.toast = tr("They don't match. Don't trust this chat yet.")
    }
    Page(tr("Verify identity"), s) {
        Column(
            Modifier.fillMaxWidth().background(strongColor, RoundedCornerShape(28.dp)).padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            QrImage(number, 200.dp)
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                number.split(" ").chunked(4).forEach { row ->
                    Text(row.joinToString("   "), color = onStrong, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.titleMedium)
                }
            }
        }
        if (chat.verified) Row(Modifier.align(Alignment.CenterHorizontally), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Icon(Icons.Filled.Verified, null, tint = Brand.green)
            Text(tr("Verified"), style = MaterialTheme.typography.titleSmall)
        }
        Text(
            tr("Meet %s or call them, and compare this number. If it is the same on both sides, no one is in between.", chat.name), Modifier.fillMaxWidth().padding(horizontal = 12.dp),
            textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        BigButton(tr("Scan to compare")) { scanning = true }
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
            TextButton({ pasting = true }) { Text(tr("Paste to compare")) }
            TextButton({ s.act { it.setVerified(id, !chat.verified) } }) { Text(tr(if (chat.verified) "Remove verification" else "Mark as verified")) }
        }
        Section(tr("Public keys")) {
            KeyRow(s, tr("%s's public key", chat.name), id)
            KeyRow(s, tr("Your public key"), me)
            devices.forEachIndexed { i, key -> KeyRow(s, tr("%s's device %s", chat.name, "${i + 1}"), key) }
        }
    }
    if (scanning) ScanDialog(tr("Scan the safety number on your friend's phone"), { scanning = false }) { code ->
        scanning = false
        compare(code)
    }
    if (pasting) {
        var said by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { pasting = false },
            title = { Text(tr("Paste to compare")) },
            text = {
                OutlinedTextField(
                    said, { said = it }, Modifier.fillMaxWidth(), label = { Text(tr("Their number or public key")) }, maxLines = 4, shape = RoundedCornerShape(16.dp),
                    supportingText = { Text(tr("Get it some other way than this chat.")) },
                )
            },
            confirmButton = { TextButton({ pasting = false; compare(said) }, enabled = said.isNotBlank()) { Text(tr("Compare")) } },
            dismissButton = { TextButton({ pasting = false }) { Text(tr("Cancel")) } },
        )
    }
}

@Composable
private fun KeyRow(s: AppState, label: String, key: String) = Row(
    Modifier.fillMaxWidth().clickable(onClickLabel = tr("Copy")) { s.copy(key); s.toast = tr("Copied") }.padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically,
) {
    Column(Modifier.weight(1f).padding(end = 12.dp)) {
        Text(label, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(key, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodyMedium)
    }
    Icon(Icons.Filled.ContentCopy, null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
}
