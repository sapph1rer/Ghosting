package app.ghosting

import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Chat
import androidx.compose.material.icons.filled.BugReport
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.GppMaybe
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material.icons.filled.MarkChatUnread
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.outlined.AddPhotoAlternate
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.ghosting_ffi.Ghost
import uniffi.ghosting_ffi.NoteView
import uniffi.ghosting_ffi.ReportView

// Reporting a problem and reading the answer, all in Settings; and the inbox of the support desk, for whoever has its key.

/** For those who would rather write from outside of the app. */
private const val SUPPORT = "orion_you34@proton.me"
private const val MAX_PICTURES = 3
private const val MAX_NOTE = 10_000
private val KINDS = listOf("bug", "idea", "security", "other")

private fun kindName(k: String) = tr(when (k) { "bug" -> "Something is broken"; "idea" -> "Idea"; "security" -> "Security"; else -> "Other" })

/** Asks for news now and then while the page is open. */
@Composable
private fun Look(s: AppState, ask: (Ghost) -> Unit) = LaunchedEffect(Unit) {
    while (true) {
        s.act(ask)
        delay(2000)
    }
}

/** What to write, with pictures below it. */
@Composable
private fun Editor(s: AppState, hint: String, lines: Int, pictures: SnapshotStateList<ByteArray>?, busy: Boolean, onSend: (String, () -> Unit) -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var text by remember { mutableStateOf("") }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null && pictures != null) scope.launch {
            bg { reportPicture(readPicked(ctx, uri)) }.onSuccess { if (pictures.size < MAX_PICTURES) pictures.add(it) }.onFailure { s.toast = errorText(it) }
        }
    }
    Column(Modifier.padding(16.dp), Arrangement.spacedBy(12.dp)) {
        OutlinedTextField(text, { text = it.take(MAX_NOTE) }, Modifier.fillMaxWidth(), placeholder = { Text(hint) }, minLines = lines, shape = RoundedCornerShape(14.dp))
        if (!pictures.isNullOrEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            pictures.forEach { b ->
                val small = remember(b) { decodeImage(b, 400)?.asImageBitmap() }
                if (small != null) Image(small, tr("Remove"), Modifier.height(84.dp).clip(RoundedCornerShape(12.dp)).clickable(onClickLabel = tr("Remove")) { pictures.remove(b) }, contentScale = ContentScale.FillHeight)
            }
        }
        if (pictures != null && pictures.size < MAX_PICTURES) TextButton({ pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }) {
            Icon(Icons.Outlined.AddPhotoAlternate, null, Modifier.padding(end = 8.dp))
            Text(tr("Add a picture"))
        }
        BigButton(tr("Send"), enabled = text.isNotBlank(), busy = busy) { onSend(text) { text = "" } }
    }
}

@Composable
private fun NoteCard(who: String, n: NoteView, picture: @Composable () -> Unit = {}) = Surface(
    Modifier.fillMaxWidth(), RoundedCornerShape(20.dp), if (n.desk) MaterialTheme.colorScheme.primaryContainer else cardColor,
) {
    Column(Modifier.padding(16.dp), Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(who, Modifier.weight(1f), style = MaterialTheme.typography.labelLarge)
            Text(listTime(n.ts), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (n.text.isNotEmpty()) SelectionContainer { Text(n.text) }
        if (n.info.isNotEmpty()) SelectionContainer { Text(n.info, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        picture()
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ReportScreen(s: AppState) {
    val g = s.ghost ?: return
    Look(s) { it.lookReports() }
    val mine = remember(s.tick) { g.reports() }
    val info = remember { g.report("Ghosting ${BuildConfig.VERSION_NAME}, Android ${Build.VERSION.RELEASE}, ${Build.MODEL}") }
    var kind by remember { mutableIntStateOf(0) }
    var details by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    val pictures = remember { mutableStateListOf<ByteArray>() }
    Page(tr("Report a problem"), s) {
        Section(note = tr("Encrypted on this device. Only the Ghosting team can read it, and it doesn't say who you are.")) {
            FlowRow(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp), Arrangement.spacedBy(8.dp)) {
                KINDS.forEachIndexed { i, k -> FilterChip(i == kind, { kind = i }, { Text(kindName(k)) }) }
            }
            Editor(s, tr("What happened, and what did you do before it?"), 5, pictures, busy) { text, _ ->
                busy = true
                var id = ""
                s.work({ s.toast = tr("Thank you! The answer will appear here."); s.screen = Screen.Report(id) }) {
                    try { id = it.sendReport(null, KINDS[kind], text, if (details) info else "", pictures.toList()) } finally { busy = false }
                }
            }
            SwitchRow(Icons.Filled.Info, tr("Send details about the app"), details, Tile.grey, sub = tr("They help to find the cause")) { details = it }
            if (details) Text(info, Modifier.padding(start = 16.dp, end = 16.dp, bottom = 16.dp), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (mine.isNotEmpty()) Section(tr("My reports")) {
            mine.forEach { r ->
                val (icon, tile, state) = when {
                    r.fresh -> Triple(Icons.Filled.MarkChatUnread, Tile.green, "New answer")
                    r.waiting -> Triple(Icons.Filled.Schedule, Tile.orange, "Sending…")
                    r.closed -> Triple(Icons.Filled.CheckCircle, Tile.grey, "Closed")
                    else -> Triple(Icons.AutoMirrored.Filled.Chat, Tile.blue, "Open now")
                }
                ReportRow(r, icon, tile, tr(state)) { s.screen = Screen.Report(r.id) }
            }
        }
        SelectionContainer { Text("${tr("Or by e-mail:")} $SUPPORT", Modifier.fillMaxWidth(), textAlign = TextAlign.Center, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
    }
}

@Composable
private fun ReportRow(r: ReportView, icon: androidx.compose.ui.graphics.vector.ImageVector, tile: androidx.compose.ui.graphics.Color, state: String, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
) {
    IconTile(icon, tile)
    Column(Modifier.weight(1f)) {
        Text(r.text.lineSequence().first(), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(state, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    Text(listTime(r.ts), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
private fun DeleteButton(label: String, onDelete: () -> Unit) {
    var sure by remember { mutableStateOf(false) }
    TextButton({ if (sure) onDelete() else sure = true }, Modifier.fillMaxWidth()) { Text(tr(if (sure) "Really delete?" else label), color = MaterialTheme.colorScheme.error) }
}

@Composable
fun ReportThread(s: AppState, id: String) {
    val g = s.ghost ?: return
    Look(s) { it.lookReports(); it.readReport(id) }
    val r = remember(s.tick) { g.reports().find { it.id == id } } ?: return
    var busy by remember { mutableStateOf(false) }
    val pictures = remember { mutableStateListOf<ByteArray>() }
    Page(kindName(r.kind), s) {
        r.notes.forEach { n ->
            NoteCard(if (n.desk) "Ghosting" else tr("You"), n) {
                if (n.pictures > 0u) Text("${tr("Photo")} × ${n.pictures}", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Section(note = tr(if (r.waiting) "Sent as soon as you are connected." else if (r.closed) "This one is closed. Writing again opens it again." else "The answer will appear here.")) {
            Editor(s, tr("Add something"), 2, pictures, busy) { text, done ->
                busy = true
                s.work({ pictures.clear(); done() }) {
                    try { it.sendReport(id, r.kind, text, "", pictures.toList()) } finally { busy = false }
                }
            }
        }
        DeleteButton("Delete from this device") { s.act { it.forgetReport(id) }; s.back() }
    }
}

// ---------- the desk ----------

@Composable
fun DeskScreen(s: AppState) {
    val g = s.ghost ?: return
    Look(s) { it.lookDesk() }
    val all = remember(s.tick) { g.cases() }
    var closed by remember { mutableStateOf(false) }
    Page(tr("Support inbox"), s) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(!closed, { closed = false }, { Text(tr("Open now")) })
            FilterChip(closed, { closed = true }, { Text(tr("Closed")) })
        }
        val shown = all.filter { it.closed == closed }
        if (shown.isEmpty()) Text(tr("Nothing here"), Modifier.fillMaxWidth().padding(32.dp), textAlign = TextAlign.Center, color = MaterialTheme.colorScheme.onSurfaceVariant)
        else Section {
            shown.forEach { c ->
                val icon = when (c.kind) { "bug" -> Icons.Filled.BugReport; "idea" -> Icons.Filled.Lightbulb; "security" -> Icons.Filled.GppMaybe; else -> Icons.AutoMirrored.Filled.Chat }
                ReportRow(c, icon, if (c.fresh) Tile.red else Tile.grey, kindName(c.kind) + if (c.web) " · " + tr("Website") else "") { s.screen = Screen.Desk(c.id) }
            }
        }
    }
}

@Composable
fun CaseScreen(s: AppState, id: String) {
    val g = s.ghost ?: return
    DisposableEffect(id) {
        s.act { it.openCase(id) }
        onDispose { s.act { it.openCase(null) } }
    }
    Look(s) { it.lookDesk() }
    val notes = remember(s.tick) { g.caseNotes() }
    val head = remember(s.tick) { g.cases().find { it.id == id } }
    Page(head?.let { kindName(it.kind) } ?: "", s) {
        if (notes == null) {
            Box(Modifier.fillMaxWidth().padding(32.dp), Alignment.Center) { CircularProgressIndicator() }
            return@Page
        }
        notes.forEachIndexed { i, n ->
            NoteCard(tr(if (n.desk) "You" else "The other side"), n) {
                val b = remember(i, n.pictures) { if (n.pictures > 0u) g.casePicture(i.toUInt())?.let { decodeImage(it, 1600)?.asImageBitmap() } else null }
                if (b != null) Image(b, tr("Photo"), Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)), contentScale = ContentScale.FillWidth)
            }
        }
        Section { Editor(s, tr("Write an answer"), 3, null, false) { text, done -> s.act { it.answerCase(text); done() } } }
        if (head != null) TextButton({ s.act { it.closeCase(id, !head.closed) } }, Modifier.fillMaxWidth()) { Text(tr(if (head.closed) "Open again" else "Close this report")) }
        DeleteButton("Delete") { s.act { it.deleteCase(id) }; s.back() }
    }
}
