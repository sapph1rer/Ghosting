package app.ghosting

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.system.Os
import android.system.OsConstants
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsTopHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.automirrored.outlined.Reply
import androidx.compose.material.icons.automirrored.outlined.VolumeOff
import androidx.compose.material.icons.filled.Bookmark
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PhotoCamera
import androidx.compose.material.icons.filled.Poll
import androidx.compose.material.icons.filled.Verified
import androidx.compose.material.icons.outlined.AttachFile
import androidx.compose.material.icons.outlined.Call
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.EmojiEmotions
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.Notifications
import androidx.compose.material.icons.outlined.NotificationsOff
import androidx.compose.material.icons.outlined.Palette
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.Schedule
import androidx.compose.material.icons.outlined.Timer
import androidx.compose.material.icons.outlined.Videocam
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import java.io.File
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.ghosting_ffi.ChatView
import uniffi.ghosting_ffi.Ghost
import uniffi.ghosting_ffi.MsgKind
import uniffi.ghosting_ffi.MsgView
import uniffi.ghosting_ffi.PersonView

val TTL_CHOICES: List<ULong?> = listOf(null, 30UL, 300UL, 3600UL, 86400UL, 604800UL)

/** Messages this close together from one person hang together as one group. */
private const val RUN_SECONDS = 600UL

private fun together(a: MsgView?, b: MsgView?) = a != null && b != null && a.sender == b.sender && a.kind != MsgKind.SYSTEM && b.kind != MsgKind.SYSTEM &&
    maxOf(a.ts, b.ts) - minOf(a.ts, b.ts) < RUN_SECONDS && dayLabel(a.ts) == dayLabel(b.ts)

/** "@" and what follows it, right before the cursor. */
private val AT = Regex("(?<![A-Za-z0-9])@([^@\\n]{0,32})$")

@Composable
fun ConversationScreen(s: AppState, id: String, goTo: String? = null) {
    val chat = s.chats.firstOrNull { it.id == id } ?: run { s.screen = Screen.Chats; return }
    val look = remember(chat.theme, s.look) { Look.parse(chat.theme) ?: s.look }
    Dressed(look) { Conversation(s, chat, look, goTo) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Conversation(s: AppState, chat: ChatView, look: Look, goTo: String?) {
    val id = chat.id
    val msgs = remember(s.tick, id) { s.ghost?.messages(id) ?: emptyList() }
    // Where the messages I hadn't seen begin.
    val firstNew = remember(id) { msgs.filter { !it.mine && it.kind != MsgKind.SYSTEM }.takeLast(chat.unread.toInt()).firstOrNull()?.id }
    val opened = remember(id) { nowSecs() }
    // It tells the other side, so only when someone is looking.
    LaunchedEffect(s.tick, s.inactive) { if (chat.unread > 0u && !s.inactive) s.ghost?.markRead(id) }
    val byId = remember(msgs) { msgs.associateBy { it.id } }
    // An answer to a story, as long as it is there.
    val stories = remember(s.tick) { s.ghost?.stories()?.flatMap { it.items }?.associateBy { it.id } ?: emptyMap() }
    val people = remember(chat.members, s.tick) { chat.members.mapNotNull { m -> s.ghost?.person(m) }.associateBy { it.id } }
    var reply by remember { mutableStateOf<String?>(null) }
    val typing = remember { FocusRequester() }
    LaunchedEffect(reply) { if (reply != null) runCatching { typing.requestFocus() } }
    var jump by remember(goTo) { mutableStateOf(goTo) }
    var pin by remember { mutableIntStateOf(0) }
    var recorder by remember { mutableStateOf<VoiceRecorder?>(null) }
    var removing by remember { mutableStateOf<MsgView?>(null) }
    var held by remember { mutableStateOf<Held?>(null) }
    var reacting by remember { mutableStateOf<MsgView?>(null) }
    var input by remember { mutableStateOf((s.drafts[id] ?: "").let { TextFieldValue(it, TextRange(it.length)) }) }
    var editing by remember { mutableStateOf<String?>(null) }
    fun type(v: TextFieldValue) {
        if (v.text.length > input.text.length) s.ghost?.setTyping(id)
        input = v
        if (editing != null) return
        if (v.text.isBlank()) s.drafts.remove(id) else s.drafts[id] = v.text
    }
    // What was being typed waits as a draft while an older message is changed.
    fun edit(m: MsgView?) {
        editing = m?.id
        reply = null
        val t = m?.text ?: s.drafts[id] ?: ""
        input = TextFieldValue(t, TextRange(t.length))
    }
    LaunchedEffect(editing) { if (editing != null) runCatching { typing.requestFocus() } }
    var forwarding by remember { mutableStateOf<MsgView?>(null) }
    var blocking by remember { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    var timer by remember { mutableStateOf(false) }
    var attach by remember { mutableStateOf(false) }
    var camera by remember { mutableStateOf(false) }
    var emoji by remember { mutableStateOf(false) }
    var polling by remember { mutableStateOf(false) }
    var naming by remember { mutableStateOf(false) }
    val later = remember(s.tick, id) { s.ghost?.later(id) ?: emptyList() }
    var waiting by remember { mutableStateOf(false) }
    var timing by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    fun send(f: PickedFile, looks: Int = 0) = s.work { it.sendFile(id, f.name, f.bytes, looks.toUByte()) }
    val app = ctx.applicationContext
    /** One after the other, so they arrive in the order they were picked. One that fails doesn't hold up the rest. */
    fun load(uris: List<Uri>, photo: Boolean) {
        if (uris.isNotEmpty()) s.work { g ->
            uris.map { uri ->
                runCatching { sendUri(app, g, id, uri, photo && app.contentResolver.getType(uri)?.startsWith("video/") != true) }
            }.forEach { it.getOrThrow() }
        }
    }
    val pickFile = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { load(listOfNotNull(it), false) }
    val pickPhoto = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { load(it, true) }
    var saving by remember { mutableStateOf<MsgView?>(null) }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val m = saving
        saving = null
        if (uri != null && m != null) s.work({ s.toast = tr("Saved") }) { saveTo(app, uri, it, id, m.id) }
    }
    val onSave = { m: MsgView -> saving = m; save.launch(m.text) }
    fun record() {
        s.sound.stop()
        runCatching { VoiceRecorder(ctx) }.onSuccess { recorder = it }.onFailure { s.toast = tr("No access to the microphone") }
    }
    val mic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (ok) record() else s.toast = tr("No access to the microphone")
    }
    val callable = !chat.notes && chat.accepted && !chat.blocked && !chat.left && (!chat.group || chat.members.size > 1)
    val ring = callPermission(s) { recorder?.finish(); recorder = null; if (chat.group) s.calls.startRoom(id, it) else s.calls.start(id, it) }
    // Leaving the chat or the app throws an unfinished recording away.
    DisposableEffect(Unit) { onDispose { recorder?.finish() } }
    LaunchedEffect(s.inactive) { if (s.inactive) { recorder?.finish(); recorder = null } }
    BackHandler(emoji) { emoji = false }
    BackHandler(reply != null) { reply = null }
    BackHandler(editing != null) { edit(null) }
    val list = rememberLazyListState()
    // Open at the first unread message, a little below the top.
    LaunchedEffect(id) {
        val at = msgs.indexOfLast { it.id == firstNew }
        if (firstNew != null && goTo == null && at >= 0) list.scrollToItem(msgs.size - 1 - at, -list.layoutInfo.viewportSize.height * 2 / 3)
    }
    // The list holds its place when something is added below; follow it only from the bottom, or for my own.
    var count by remember { mutableIntStateOf(msgs.size) }
    LaunchedEffect(msgs.size) {
        val more = msgs.size > count
        count = msgs.size
        if (more && jump == null && (list.firstVisibleItemIndex <= 2 || msgs.last().mine)) list.animateScrollToItem(0)
    }
    LaunchedEffect(jump) {
        val at = msgs.indexOfLast { it.id == jump }
        if (jump == null) return@LaunchedEffect
        if (at >= 0) list.scrollToItem(msgs.size - 1 - at, -list.layoutInfo.viewportSize.height / 3)
        delay(1500) // lit up for this long
        jump = null
    }

    Box(Modifier.fillMaxSize()) {
        Wallpaper(look, s.wallpaper, Modifier.matchParentSize())
        Scaffold(
            containerColor = Color.Transparent,
            topBar = {
                Column {
                    Row(Modifier.statusBarsPadding().fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                        BarButton(Icons.AutoMirrored.Outlined.ArrowBack, tr("Back")) { s.back() }
                        Floating(Modifier.weight(1f)) {
                            Row(Modifier.fillMaxWidth().clickable(onClickLabel = tr("Chat info")) { s.screen = Screen.Info(id) }.padding(3.dp).padding(end = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                                ChatAvatar(s, chat, 42.dp)
                                Column(Modifier.padding(start = 10.dp)) {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Text(chat.title, Modifier.weight(1f, fill = false), maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                                        if (chat.verified) Icon(Icons.Filled.Verified, tr("Verified"), Modifier.padding(start = 4.dp).size(16.dp), tint = Brand.green)
                                        if (chat.dev) DevTag(Modifier.padding(start = 4.dp))
                                        if (chat.muted) Icon(Icons.AutoMirrored.Outlined.VolumeOff, tr("Muted"), Modifier.padding(start = 4.dp).size(15.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    val sub = if (!s.online) tr("Connecting…") else typingText(chat) ?: listOfNotNull(
                                        if (chat.group) tr("%d members", chat.members.size) else null,
                                        chat.ttl?.let { "⏱ " + ttlText(it) },
                                    ).joinToString(" · ")
                                    AnimatedVisibility(sub.isNotEmpty()) {
                                        var last by remember { mutableStateOf(sub) }
                                        if (sub.isNotEmpty()) last = sub
                                        Text(last, style = MaterialTheme.typography.labelMedium, color = if (s.online && chat.typing.isNotEmpty()) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    }
                                }
                            }
                        }
                        if (callable) BarButton(Icons.Outlined.Call, tr("Voice call")) { ring(false) }
                        Box {
                            BarButton(Icons.Outlined.MoreVert, tr("Menu")) { menu = true }
                            DropdownMenu(menu, { menu = false }, shape = RoundedCornerShape(16.dp)) {
                                val pick = { block: () -> Unit -> menu = false; block() }
                                if (callable) DropdownMenuItem({ Text(tr("Video call")) }, { pick { ring(true) } }, leadingIcon = { Icon(Icons.Outlined.Videocam, null) })
                                DropdownMenuItem({ Text(tr(if (chat.group) "Group info" else "Chat info")) }, { pick { s.screen = Screen.Info(id) } }, leadingIcon = { Icon(Icons.Outlined.Info, null) })
                                DropdownMenuItem(
                                    { Text(tr(if (chat.muted) "Unmute" else "Mute")) }, { pick { s.act { it.setMuted(id, !chat.muted) } } },
                                    leadingIcon = { Icon(if (chat.muted) Icons.Outlined.Notifications else Icons.Outlined.NotificationsOff, null) },
                                )
                                DropdownMenuItem({ Text(tr("Chat theme")) }, { pick { s.screen = Screen.Theme(id) } }, leadingIcon = { Icon(Icons.Outlined.Palette, null) })
                                DropdownMenuItem({ Text(tr("Disappearing messages")) }, { pick { timer = true } }, leadingIcon = { Icon(Icons.Outlined.Timer, null) })
                                DropdownMenuItem({ Text(tr("Delete chat")) }, { pick { deleting = true } }, leadingIcon = { Icon(Icons.Outlined.Delete, null) })
                            }
                        }
                    }
                    if (chat.inCall.isNotEmpty() && callable && s.calls.room == null) RoomBar(chat, Modifier.padding(horizontal = 8.dp).padding(bottom = 6.dp)) { ring(false) }
                    val pins = chat.pins.mapNotNull { byId[it] }
                    if (pins.isNotEmpty()) {
                        // The newest first; each tap goes there and shows the one before.
                        val at = pins.size - 1 - pin % pins.size
                        PinBar(pins[at], if (pins.size > 1) "${tr("Pinned message")} ${at + 1}/${pins.size}" else tr("Pinned message")) { jump = pins[at].id; pin++ }
                    }
                }
            },
            bottomBar = {
                Column(Modifier.fillMaxWidth().navigationBarsPadding().imePadding()) {
                    if (chat.blocked) BlockedCard(chat.title) { s.act { it.setBlocked(id, false) } }
                    else if (!chat.accepted) RequestCard(chat.name, { s.act { it.acceptChat(id) } }, { blocking = true }) { deleting = true }
                    else if (chat.left) Pill(tr("You are no longer in this group"), Modifier.padding(16.dp))
                    else Floating(Modifier.padding(8.dp).fillMaxWidth(), RoundedCornerShape(26.dp)) {
                        val rec = recorder
                        val at = if (chat.group && rec == null && input.selection.collapsed) AT.find(input.text.take(input.selection.start)) else null
                        val finish = { recorder = null; rec?.finish()?.let { send(PickedFile("voice_message.aac", it)) } ?: Unit }
                        Column(Modifier.animateContentSize(spring(stiffness = Spring.StiffnessMedium))) {
                            if (s.working > 0) LinearProgressIndicator(Modifier.fillMaxWidth().padding(horizontal = 26.dp).height(2.dp))
                            if (at != null) People(s, people.values.filter { it.id != s.me && it.name.startsWith(at.groupValues[1], ignoreCase = true) }) { p ->
                                val text = input.text.replaceRange(at.range, "@${p.name} ")
                                type(TextFieldValue(text, TextRange(at.range.first + p.name.length + 2)))
                            }
                            if (later.isNotEmpty() && rec == null) Row(
                                Modifier.fillMaxWidth().clickable { waiting = true }.padding(horizontal = 18.dp, vertical = 9.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
                            ) {
                                Icon(Icons.Outlined.Schedule, null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.primary)
                                Text(tr("Scheduled messages") + " · ${later.size}", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                            }
                            if (rec == null) editing?.let { byId[it] }?.let { ReplyBar(it, tr("Edit message"), Icons.Outlined.Edit) { edit(null) } }
                                ?: reply?.let { byId[it] }?.let { ReplyBar(it, whoText(it.senderName)) { reply = null } }
                            Row(verticalAlignment = Alignment.Bottom) {
                                if (rec != null) Box(Modifier.weight(1f)) { Recording(rec, { rec.finish(); recorder = null }, finish) }
                                else {
                                    IconButton({ keyboard?.hide(); emoji = false; attach = true }, Modifier.size(50.dp)) {
                                        Icon(Icons.Outlined.AttachFile, tr("Attach"), Modifier.graphicsLayer { rotationZ = 45f }, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    BasicTextField(
                                        input, ::type,
                                        Modifier.weight(1f).heightIn(min = 50.dp, max = 160.dp).padding(vertical = 13.dp).focusRequester(typing).onFocusChanged { if (it.isFocused) emoji = false },
                                        textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
                                        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                                        decorationBox = { inner ->
                                            Box {
                                                if (input.text.isEmpty()) Text(tr("Message"), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
                                                inner()
                                            }
                                        },
                                    )
                                    IconButton(
                                        {
                                            emoji = !emoji
                                            if (emoji) {
                                                focus.clearFocus()
                                                keyboard?.hide()
                                            }
                                        },
                                        Modifier.size(50.dp),
                                    ) {
                                        Crossfade(emoji, label = "emoji") {
                                            Icon(Icons.Outlined.EmojiEmotions, tr("Emoji, stickers, GIF"), tint = if (it) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
                                        }
                                    }
                                }
                                val ready = rec != null || editing != null || input.text.isNotBlank()
                                AnimatedContent(
                                    ready, Modifier.padding(3.dp), label = "send",
                                    transitionSpec = { scaleIn(spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMedium), 0.4f) + fadeIn(tween(120)) togetherWith scaleOut(tween(120), 0.4f) + fadeOut(tween(120)) },
                                ) { r ->
                                    // Held down: at another time.
                                    if (r) RoundButton(Icons.AutoMirrored.Filled.Send, tr("Send"), 44.dp, if (rec == null && editing == null) ({ timing = true }) else null) {
                                        if (rec != null) return@RoundButton finish()
                                        val t = input.text.trim()
                                        val changing = editing
                                        if (changing != null) {
                                            if (t.isNotEmpty()) {
                                                edit(null)
                                                s.act { it.editMessage(id, changing, t) }
                                            }
                                        } else if (t.isNotEmpty()) {
                                            type(TextFieldValue(""))
                                            val to = reply
                                            reply = null
                                            s.act { it.sendText(id, t, to) }
                                        }
                                    } else RoundButton(Icons.Filled.Mic, tr("Record a voice message"), 44.dp) {
                                        if (ContextCompat.checkSelfPermission(ctx, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) record()
                                        else mic.launch(Manifest.permission.RECORD_AUDIO)
                                    }
                                }
                            }
                        }
                    }
                    AnimatedVisibility(emoji && chat.accepted && !chat.left && !chat.blocked) {
                        Surface(color = MaterialTheme.colorScheme.surfaceContainer) {
                            EmojiPanel(
                                s,
                                onEmoji = { e ->
                                    val at = input.selection
                                    type(TextFieldValue(input.text.replaceRange(at.min, at.max, e), TextRange(at.min + e.length)))
                                },
                                onSend = { send(it) },
                            )
                        }
                    }
                }
            },
        ) { pad ->
            val rev = msgs.asReversed()
            val above = pad.calculateTopPadding()
            val below = pad.calculateBottomPadding()
            Box(Modifier.fillMaxSize()) {
                LazyColumn(Modifier.fillMaxSize(), list, reverseLayout = true, contentPadding = PaddingValues(6.dp, above + 6.dp, 6.dp, below + 2.dp)) {
                    itemsIndexed(rev, key = { _, m -> m.id }) { i, m ->
                        // rev[i + 1] is the message before this one
                        val prev = rev.getOrNull(i + 1)
                        Column(Modifier.animateItem()) {
                            if (prev == null || dayLabel(prev.ts) != dayLabel(m.ts)) Pill(dayLabel(m.ts), Modifier.padding(vertical = 8.dp))
                            if (m.id == firstNew) Pill(tr("New messages"), Modifier.padding(vertical = 8.dp))
                            if (m.kind == MsgKind.SYSTEM) Pill(rustText(m.text), Modifier.padding(vertical = 4.dp))
                            else MessageRow(
                                s, chat, m, first = !together(prev, m), last = !together(m, rev.getOrNull(i - 1)), fresh = m.ts >= opened,
                                quoted = m.reply?.let { byId[it] ?: stories[it] }, lit = jump == m.id, hidden = held?.m?.id == m.id, from = people[m.sender],
                                onJump = { jump = it }, onReply = { if (editing != null) edit(null); reply = m.id }, onHold = { held = Held(m, it) }, onSave = { onSave(m) },
                            )
                        }
                    }
                }
                // The day, while scrolling.
                val top by remember(rev) { derivedStateOf { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index?.let { rev.getOrNull(it) } } }
                androidx.compose.animation.AnimatedVisibility(
                    list.isScrollInProgress && list.canScrollForward, Modifier.align(Alignment.TopCenter).padding(top = above), enter = fadeIn(tween(150)), exit = fadeOut(tween(400, 700)),
                ) { top?.let { Pill(dayLabel(it.ts), Modifier.padding(8.dp)) } }
                val away by remember { derivedStateOf { list.firstVisibleItemIndex > 4 } }
                androidx.compose.animation.AnimatedVisibility(
                    away, Modifier.align(Alignment.BottomEnd).padding(end = 12.dp, bottom = below + 8.dp),
                    enter = scaleIn(spring(Spring.DampingRatioMediumBouncy)) + fadeIn(), exit = scaleOut() + fadeOut(),
                ) {
                    Surface({ scope.launch { list.animateScrollToItem(0) } }, shape = CircleShape, color = MaterialTheme.colorScheme.surfaceContainer, shadowElevation = 3.dp) {
                        Icon(Icons.Outlined.KeyboardArrowDown, tr("Newest message"), Modifier.padding(9.dp).size(26.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
        }
        // Messages scroll under the clock and the icons: keep those readable.
        Box(Modifier.fillMaxWidth().windowInsetsTopHeight(WindowInsets.statusBars).background(LocalSkin.current.back.copy(alpha = 0.88f)))
        held?.let { h ->
            val live = chat.accepted && !chat.left && !chat.blocked && h.m.kind != MsgKind.DELETED
            HoldMenu(s, chat, h, live, { held = null }, onMore = { reacting = h.m }, onReply = { if (editing != null) edit(null); reply = h.m.id }, onEdit = { edit(h.m) }, onForward = { forwarding = h.m }, onSave = { onSave(h.m) }) { removing = h.m }
        }
    }
    reacting?.let { m ->
        ModalBottomSheet({ reacting = null }) {
            Box(Modifier.height(420.dp)) { Emojis { e -> reacting = null; s.act { it.react(id, m.id, e) } } }
        }
    }
    if (timer) Choice(tr("Disappearing messages"), TTL_CHOICES, chat.ttl, { ttlText(it) }, { timer = false }) { t -> if (t != chat.ttl) s.act { it.setTtl(id, t) } }
    if (deleting) DeleteChats(s, listOf(id), { deleting = false }) { s.screen = Screen.Chats }
    if (blocking) BlockDialog(chat.name, { blocking = false }) { s.act { it.setBlocked(id, true); it.deleteChat(id) }; s.screen = Screen.Chats }
    forwarding?.let { ForwardDialog(s, id, it) { forwarding = null } }
    removing?.let { m ->
        val everyone = m.mine && m.kind != MsgKind.DELETED && !chat.left && !chat.blocked
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text(tr("Delete message?")) },
            confirmButton = {
                Column(horizontalAlignment = Alignment.End) {
                    if (everyone) TextButton({ removing = null; s.act { it.deleteMessage(id, m.id, true) } }) { Text(tr("Delete for everyone"), color = MaterialTheme.colorScheme.error) }
                    TextButton({ removing = null; s.act { it.deleteMessage(id, m.id, false) } }) { Text(tr("Delete for me"), color = MaterialTheme.colorScheme.error) }
                    TextButton({ removing = null }) { Text(tr("Cancel")) }
                }
            },
        )
    }
    if (attach) ModalBottomSheet({ attach = false }) {
        Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = 8.dp, bottom = 32.dp)) {
            AttachChoice(Icons.Filled.PhotoCamera, tr("Camera"), Tile.pink, 0) { attach = false; camera = true }
            AttachChoice(Icons.Filled.Image, tr("Gallery"), Tile.violet, 1) {
                attach = false
                pickPhoto.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo, isOrderedSelection = true))
            }
            AttachChoice(Icons.Filled.Description, tr("File"), Tile.blue, 2) { attach = false; pickFile.launch("*/*") }
            AttachChoice(Icons.Filled.Person, tr("Contact"), Tile.orange, 3) { attach = false; naming = true }
            AttachChoice(Icons.Filled.Poll, tr("Poll"), Tile.green, 4) { attach = false; polling = true }
        }
    }
    if (timing) PickTime({ timing = false }) { at ->
        timing = false
        s.act { it.sendLater(id, input.text, at); type(TextFieldValue("")) }
    }
    if (waiting && later.isNotEmpty()) ModalBottomSheet({ waiting = false }) {
        Column(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 32.dp), Arrangement.spacedBy(12.dp)) {
            Section(tr("Scheduled messages"), tr("Kept on this phone and sent when the app is unlocked at that time or later.")) {
                LazyColumn(Modifier.heightIn(max = 420.dp)) {
                    items(later, key = { it.id }) { l ->
                        Row(Modifier.fillMaxWidth().animateItem().padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(l.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                Text("${dayLabel(l.at)}, ${clock(l.at)}", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary)
                            }
                            IconButton({ s.act { it.takeLater(l.id, true) } }) { Icon(Icons.AutoMirrored.Filled.Send, tr("Send now"), tint = MaterialTheme.colorScheme.primary) }
                            IconButton({ s.act { it.takeLater(l.id, false) } }) { Icon(Icons.Outlined.Delete, tr("Delete"), tint = MaterialTheme.colorScheme.error) }
                        }
                    }
                }
            }
        }
    }
    if (naming) ContactDialog(s, id, { naming = false }) { ids -> naming = false; s.act { g -> ids.forEach { g.sendContact(id, it) } } }
    if (polling) PollDialog({ polling = false }) { q, options, multi -> polling = false; s.act { it.sendPoll(id, q, options, multi) } }
    if (camera) CameraDialog({ camera = false }, { f, looks -> camera = false; send(f, looks) }) { fd, looks ->
        camera = false
        s.work {
            Os.lseek(fd.fileDescriptor, 0, OsConstants.SEEK_SET)
            it.sendFd(id, photoName("mp4", "video"), fd.detachFd(), looks.toUByte()) // Rust closes it
        }
    }
}

/** A day, then a time on it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PickTime(onClose: () -> Unit, onPick: (ULong) -> Unit) {
    val soon = remember { java.time.ZonedDateTime.now().plusHours(1) }
    // The calendar counts in UTC days.
    val day = rememberDatePickerState(
        soon.toLocalDate().atStartOfDay(java.time.ZoneOffset.UTC).toInstant().toEpochMilli(),
        selectableDates = object : SelectableDates {
            val today = java.time.LocalDate.now().atStartOfDay(java.time.ZoneOffset.UTC).toInstant().toEpochMilli()
            override fun isSelectableDate(utcTimeMillis: Long) = utcTimeMillis >= today
        },
    )
    val time = rememberTimePickerState(soon.hour, soon.minute, true)
    var second by remember { mutableStateOf(false) }
    val at = day.selectedDateMillis?.let { java.time.Instant.ofEpochMilli(it).atZone(java.time.ZoneOffset.UTC).toLocalDate().atTime(time.hour, time.minute).atZone(java.time.ZoneId.systemDefault()).toEpochSecond() }
    if (!second) DatePickerDialog(onClose, { TextButton({ second = true }, enabled = at != null) { Text(tr("Next")) } }, dismissButton = { TextButton(onClose) { Text(tr("Cancel")) } }) { DatePicker(day) }
    else AlertDialog(
        onDismissRequest = onClose,
        title = { Text(tr("Send later")) },
        text = { Box(Modifier.fillMaxWidth(), Alignment.Center) { TimePicker(time) } },
        confirmButton = { TextButton({ at?.let { onPick(it.toULong()) } }, enabled = at != null && at > nowSecs().toLong()) { Text(tr("Schedule")) } },
        dismissButton = { TextButton({ second = false }) { Text(tr("Back")) } },
    )
}

@Composable
private fun PinBar(m: MsgView, title: String, onClick: () -> Unit) = Floating(Modifier.padding(horizontal = 8.dp).padding(bottom = 6.dp).fillMaxWidth(), RoundedCornerShape(18.dp)) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 7.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Icon(Icons.Outlined.PushPin, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.primary)
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary, maxLines = 1)
            Text(kindLabel(m.kind, m.text).second.replace('\n', ' '), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun ContactDialog(s: AppState, chat: String, onClose: () -> Unit, onSend: (Set<String>) -> Unit) {
    var picks by remember { mutableStateOf(setOf<String>()) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(tr("Send a contact")) },
        text = {
            Column {
                Text(tr("Whoever reads it can add them and see their name and picture."), Modifier.padding(bottom = 10.dp))
                PickPeople(s, listOf(chat), picks, Modifier.heightIn(max = 380.dp)) { picks = it }
            }
        },
        confirmButton = { TextButton({ onSend(picks) }, enabled = picks.isNotEmpty()) { Text(tr("Send")) } },
        dismissButton = { TextButton(onClose) { Text(tr("Cancel")) } },
    )
}

/** What the next message answers or changes. */
@Composable
private fun ReplyBar(m: MsgView, title: String, icon: ImageVector = Icons.AutoMirrored.Outlined.Reply, onClose: () -> Unit) = Row(Modifier.padding(start = 16.dp, top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
    Icon(icon, null, tint = MaterialTheme.colorScheme.primary)
    Box(Modifier.padding(start = 12.dp).size(3.dp, 34.dp).background(MaterialTheme.colorScheme.primary, CircleShape))
    Column(Modifier.weight(1f).padding(horizontal = 10.dp)) {
        Text(title, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary, maxLines = 1)
        Text(kindLabel(m.kind, m.text).second.replace('\n', ' '), style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    IconButton(onClose) { Icon(Icons.Outlined.Close, tr("Cancel"), Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant) }
}

/** The microphone is on: a blinking dot, the time and how loud it was lately. */
@Composable
private fun Recording(r: VoiceRecorder, onCancel: () -> Unit, onSend: () -> Unit) {
    var at by remember { mutableIntStateOf(0) }
    val levels = remember { mutableStateListOf<Float>() }
    LaunchedEffect(r) {
        while (r.millis < MAX_VOICE_MILLIS) {
            at = r.millis
            levels.add(minOf(1f, r.level() * 2.5f))
            if (levels.size > 60) levels.removeAt(0)
            delay(80)
        }
        onSend()
    }
    val blink by rememberInfiniteTransition(label = "rec").animateFloat(1f, 0.2f, infiniteRepeatable(tween(600), RepeatMode.Reverse), label = "blink")
    val ink = MaterialTheme.colorScheme.primary
    Row(Modifier.height(50.dp).padding(start = 18.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(10.dp).graphicsLayer { alpha = blink }.background(MaterialTheme.colorScheme.error, CircleShape))
        Text(playTime(at), Modifier.padding(horizontal = 10.dp), style = MaterialTheme.typography.titleMedium)
        Canvas(Modifier.weight(1f).height(26.dp)) {
            val step = 5.dp.toPx()
            levels.asReversed().forEachIndexed { i, l ->
                val x = size.width - (i + 0.5f) * step
                if (x < 0) return@forEachIndexed
                val h = (3.dp.toPx() + l * size.height).coerceAtMost(size.height)
                drawLine(ink, Offset(x, (size.height - h) / 2), Offset(x, (size.height + h) / 2), 3.dp.toPx(), StrokeCap.Round)
            }
        }
        IconButton(onCancel, Modifier.size(50.dp)) { Icon(Icons.Outlined.Delete, tr("Cancel"), tint = MaterialTheme.colorScheme.error) }
    }
}

/** Someone who isn't a contact wrote first. */
@Composable
private fun RequestCard(name: String, onAccept: () -> Unit, onBlock: () -> Unit, onDelete: () -> Unit) = Surface(
    Modifier.fillMaxWidth(), shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp), color = MaterialTheme.colorScheme.surfaceContainer, shadowElevation = 6.dp,
) {
    Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(6.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(tr("%s wants to chat with you", name), style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
        Text(
            tr("They won't know you've seen this until you accept."), textAlign = TextAlign.Center,
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onBlock, Modifier.weight(1f).height(48.dp), contentPadding = PaddingValues(4.dp)) { Text(tr("Block"), color = MaterialTheme.colorScheme.error) }
            OutlinedButton(onDelete, Modifier.weight(1f).height(48.dp), contentPadding = PaddingValues(4.dp)) { Text(tr("Delete"), color = MaterialTheme.colorScheme.error) }
            Button(onAccept, Modifier.weight(1f).height(48.dp), contentPadding = PaddingValues(4.dp)) { Text(tr("Accept")) }
        }
    }
}

@Composable
private fun BlockedCard(name: String, onUnblock: () -> Unit) = Surface(
    Modifier.fillMaxWidth(), shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp), color = MaterialTheme.colorScheme.surfaceContainer, shadowElevation = 6.dp,
) {
    Row(Modifier.padding(20.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Text(tr("You blocked %s", name), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
        Button(onUnblock) { Text(tr("Unblock")) }
    }
}

@Composable
fun BlockDialog(name: String, onClose: () -> Unit, onBlock: () -> Unit) =
    Confirm(tr("Block %s?", name), tr("You won't get their messages, and they can't add you to groups. They aren't told."), tr("Block"), onClose, onBlock)

@Composable
private fun ForwardDialog(s: AppState, from: String, m: MsgView, onClose: () -> Unit) = PickChats(s, tr("Forward to"), null, tr("Forward"), onClose) { picks ->
    s.work({ s.toast = tr("Forwarded") }) { if (s.me in picks) it.openNotes(); it.forward(from, m.id, picks) }
}

/** What another app handed over. Only text and addresses: nothing is read before a chat is chosen. */
class Shared(val text: String, val files: List<Uri>) {
    companion object {
        fun of(ctx: Context, i: Intent): Shared? {
            // Opened again from the list of recent apps: that was dealt with.
            if (i.action != Intent.ACTION_SEND && i.action != Intent.ACTION_SEND_MULTIPLE || i.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return null
            return runCatching {
                val files = if (i.action == Intent.ACTION_SEND) listOfNotNull(IntentCompat.getParcelableExtra(i, Intent.EXTRA_STREAM, Uri::class.java))
                else IntentCompat.getParcelableArrayListExtra(i, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
                // A path, or a provider of ours, would make this app read out its own files.
                val fine = files.filter { it.scheme == "content" && it.host?.startsWith(ctx.packageName) != true }
                val text = i.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()?.trim().orEmpty()
                Shared(text, fine).takeIf { text.isNotEmpty() || fine.isNotEmpty() }
            }.getOrNull() // what doesn't fit is an app that means no good
        }
    }
}

@Composable
fun ShareDialog(s: AppState, what: Shared) {
    val app = LocalContext.current.applicationContext
    val note = listOfNotNull(what.files.size.takeIf { it > 0 }?.let { tr("%d files", it) }, what.text.ifEmpty { null }).joinToString("\n")
    PickChats(s, tr("Send to"), note, tr("Send"), { s.shared = null }) { picks ->
        s.work({ s.toast = tr("Sent"); picks.singleOrNull()?.let { s.screen = Screen.Conversation(it) } }) { g ->
            if (s.me in picks) g.openNotes()
            picks.flatMap { id ->
                what.files.map { uri -> runCatching { sendUri(app, g, id, uri, app.contentResolver.getType(uri)?.startsWith("image/") == true) } } +
                    listOfNotNull(what.text.ifEmpty { null }?.let { runCatching { g.sendText(id, it, null) } })
            }.forEach { it.getOrThrow() }
        }
    }
}

/** Pictures are cleaned here; everything else goes to Rust without passing through Java. */
private fun sendUri(app: Context, g: Ghost, id: String, uri: Uri, photo: Boolean) {
    if (photo) cleanImage(readPicked(app, uri)).let { g.sendFile(id, it.name, it.bytes, 0u) } else sendPicked(app, g, id, uri)
}

/** Any chats I can write in. */
@Composable
private fun PickChats(s: AppState, title: String, note: String?, yes: String, onClose: () -> Unit, onYes: (List<String>) -> Unit) {
    var picks by remember { mutableStateOf(setOf<String>()) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(title) },
        text = {
            Column {
            note?.let { Text(it, Modifier.padding(bottom = 10.dp), maxLines = 4, overflow = TextOverflow.Ellipsis) }
            LazyColumn(Modifier.heightIn(max = 380.dp)) {
                s.me?.let { me ->
                    item {
                        val on = me in picks
                        PersonRow(
                            tr("Saved messages"), null, Modifier.semantics { selected = on }, trailing = { Tick(on) },
                            lead = { Box(Modifier.size(46.dp).background(strongColor, CircleShape), Alignment.Center) { Icon(Icons.Filled.Bookmark, null, tint = onStrong) } },
                        ) { picks = if (on) picks - me else picks + me }
                    }
                }
                items(s.chats.filter { it.accepted && !it.left && !it.blocked && !it.notes }, key = { it.id }) { c ->
                    val on = c.id in picks
                    PersonRow(c.name, s.photo(c.id, c.photo), Modifier.semantics { selected = on }, trailing = { Tick(on) }) { picks = if (on) picks - c.id else picks + c.id }
                }
            }
            }
        },
        confirmButton = { TextButton({ onClose(); onYes(picks.toList()) }, enabled = picks.isNotEmpty()) { Text(yes) } },
        dismissButton = { TextButton(onClose) { Text(tr("Cancel")) } },
    )
}

/** Members whose name fits what was typed after "@". */
@Composable
private fun People(s: AppState, list: List<PersonView>, onPick: (PersonView) -> Unit) = LazyColumn(Modifier.heightIn(max = 190.dp)) {
    items(list, key = { it.id }) { p ->
        Row(Modifier.fillMaxWidth().clickable { onPick(p) }.padding(horizontal = 16.dp, vertical = 7.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Avatar(p.name, 34.dp, photo = s.photo(p.id, p.photo))
            Text(p.name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun PollDialog(onClose: () -> Unit, onSend: (String, List<String>, Boolean) -> Unit) {
    var question by remember { mutableStateOf("") }
    val options = remember { mutableStateListOf("", "") }
    var multi by remember { mutableStateOf(false) }
    val given = options.map { it.trim() }.filter { it.isNotEmpty() }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(tr("New poll")) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Field(question, tr("Question")) { question = it.take(300) }
                options.forEachIndexed { i, o ->
                    // There is always an empty one at the end, up to twelve.
                    Field(o, tr("Option %d", i + 1)) {
                        options[i] = it.take(100)
                        if (i == options.lastIndex && it.isNotBlank() && options.size < 12) options.add("")
                    }
                }
                SwitchRow(null, tr("Several answers"), multi) { multi = it }
                Text(tr("Everyone in the chat sees who voted for what."), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        },
        confirmButton = { TextButton({ onSend(question.trim(), given, multi) }, enabled = question.isNotBlank() && given.size >= 2) { Text(tr("Send")) } },
        dismissButton = { TextButton(onClose) { Text(tr("Cancel")) } },
    )
}

@Composable
private fun RowScope.AttachChoice(icon: ImageVector, label: String, color: Color, order: Int, onClick: () -> Unit) {
    val k = remember { Animatable(0f) }
    LaunchedEffect(Unit) { delay(60L * order + 60); k.animateTo(1f, spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMediumLow)) }
    Column(
        Modifier.weight(1f).clip(RoundedCornerShape(16.dp)).clickable(onClick = onClick).padding(vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.graphicsLayer { scaleX = k.value; scaleY = k.value }.size(56.dp).background(color, CircleShape), Alignment.Center) {
            Icon(icon, null, Modifier.size(28.dp), tint = Color.White)
        }
        Text(label, style = MaterialTheme.typography.labelMedium, textAlign = TextAlign.Center, maxLines = 2)
    }
}

/** A day, a notice: small text on the wallpaper. */
@Composable
private fun Pill(label: String, modifier: Modifier = Modifier) = Box(modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
    Text(
        label, Modifier.background(if (LocalDark.current) Color(0xB326292E) else Color(0x9E4A4E54), CircleShape).padding(horizontal = 12.dp, vertical = 5.dp),
        color = Color.White, style = MaterialTheme.typography.labelMedium, textAlign = TextAlign.Center,
    )
}
