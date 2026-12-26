package app.ghosting

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.automirrored.outlined.VolumeOff
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.Verified
import androidx.compose.material.icons.outlined.AlternateEmail
import androidx.compose.material.icons.outlined.Archive
import androidx.compose.material.icons.outlined.Block
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.CreateNewFolder
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.DoneAll
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.EmojiEmotions
import androidx.compose.material.icons.outlined.Gif
import androidx.compose.material.icons.outlined.GroupAdd
import androidx.compose.material.icons.outlined.Image
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material.icons.outlined.Mic
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.Notifications
import androidx.compose.material.icons.outlined.NotificationsOff
import androidx.compose.material.icons.outlined.Person
import androidx.compose.material.icons.outlined.Poll
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.SelectAll
import androidx.compose.material.icons.outlined.Timer
import androidx.compose.material.icons.outlined.Unarchive
import androidx.compose.material.icons.outlined.Videocam
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import uniffi.ghosting_ffi.ChatView
import uniffi.ghosting_ffi.FolderView
import uniffi.ghosting_ffi.HitView
import uniffi.ghosting_ffi.MsgKind
import uniffi.ghosting_ffi.inviteName

private enum class Folder(val label: String) { ALL("All"), UNREAD("Unread"), PEOPLE("Personal"), GROUPS("Groups") }

private fun Folder.has(c: ChatView) = when (this) {
    Folder.ALL -> true
    Folder.UNREAD -> c.unread > 0u
    Folder.PEOPLE -> !c.group
    Folder.GROUPS -> c.group
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatListScreen(s: AppState) {
    var focused by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    // The four that are always there, then my own.
    val folders = remember(s.tick) { s.ghost?.folders() ?: emptyList() }
    var folder by rememberSaveable { mutableIntStateOf(0) }
    if (folder >= Folder.entries.size + folders.size) folder = 0
    // Put into a folder by hand, a chat stays there, archived or not.
    fun inFolder(i: Int, c: ChatView) = if (i < Folder.entries.size) !c.archived && Folder.entries[i].has(c) else c.id in folders[i - Folder.entries.size].chats
    var archive by rememberSaveable { mutableStateOf(false) }
    val archived = s.chats.filter { it.archived }
    if (archived.isEmpty()) archive = false
    // Which folder to change; -1 = a new one.
    var changing by remember { mutableStateOf<Int?>(null) }
    // Long-press a chat to start picking; then a tap picks more.
    var picked by remember { mutableStateOf(setOf<String>()) }
    val selected = s.chats.filter { it.id in picked }
    var renaming by remember { mutableStateOf<ChatView?>(null) }
    var deleting by remember { mutableStateOf(false) }
    val searching = focused || query.isNotEmpty()
    val focus = LocalFocusManager.current
    val stop = { query = ""; focus.clearFocus() }
    BackHandler(archive) { archive = false }
    BackHandler(searching, stop)
    BackHandler(selected.isNotEmpty()) { picked = emptySet() }
    val hits = remember(s.tick, query) { if (query.isBlank()) emptyList() else s.ghost?.search(query) ?: emptyList() }
    val shown = s.chats.filter { if (searching) query.isBlank() || it.title.contains(query.trim(), ignoreCase = true) else if (archive) it.archived else inFolder(folder, it) }
    val list = rememberLazyListState()
    Scaffold(
        topBar = {
            AnimatedContent(selected.isNotEmpty(), transitionSpec = { fadeIn(tween(160)) togetherWith fadeOut(tween(160)) }, label = "bar") { picking ->
                if (picking) SelectionBar(
                    s, selected,
                    onClear = { picked = emptySet() },
                    onAll = { picked = shown.map { it.id }.toSet() },
                    onRename = { renaming = selected.firstOrNull() },
                    onDelete = { deleting = true },
                ) else Column {
                    Row(Modifier.statusBarsPadding().fillMaxWidth().padding(start = 22.dp, end = 14.dp, top = 6.dp, bottom = 6.dp).height(48.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                        AnimatedContent(s.online, Modifier.weight(1f), transitionSpec = { slideInVertically { it } + fadeIn() togetherWith slideOutVertically { -it } + fadeOut() }, label = "online") { on ->
                            if (archive) Row(verticalAlignment = Alignment.CenterVertically) {
                                IconButton({ archive = false }) { Icon(Icons.AutoMirrored.Outlined.ArrowBack, tr("Back")) }
                                BarTitle(tr("Archived"))
                            } else if (on) BarTitle("Ghosting") else Row(verticalAlignment = Alignment.CenterVertically) {
                                CircularProgressIndicator(Modifier.padding(end = 12.dp).size(18.dp), strokeWidth = 2.5.dp)
                                BarTitle(tr("Connecting…"))
                            }
                        }
                        if (!s.lockOff) BarButton(Icons.Outlined.Lock, tr("Lock")) { s.lock() }
                    }
                    SearchPill(query, { query = it }, searching, { focused = it }, stop)
                    if (!searching) UpdateBar(s)
                    if (!searching && !archive) BackupBar(s)
                    AnimatedVisibility(s.chats.isNotEmpty() && !searching && !archive) {
                        Surface(Modifier.padding(horizontal = 14.dp, vertical = 5.dp).fillMaxWidth(), CircleShape, MaterialTheme.colorScheme.surfaceContainerLow) {
                            Row(Modifier.padding(4.dp).height(34.dp), verticalAlignment = Alignment.CenterVertically) {
                                val count = { i: Int -> if (i == Folder.UNREAD.ordinal) 0 else s.chats.count { inFolder(i, it) && it.unread > 0u } }
                                if (folders.isEmpty()) Segments(Folder.entries.size, folder, Modifier.weight(1f)) {
                                    Folder.entries.forEach { f -> FolderTab(tr(f.label), count(f.ordinal), f.ordinal == folder, Modifier.weight(1f)) { folder = f.ordinal } }
                                } else Row(Modifier.weight(1f).clip(CircleShape).horizontalScroll(rememberScrollState()).selectableGroup()) {
                                    (Folder.entries.map { tr(it.label) } + folders.map { it.name }).forEachIndexed { i, name ->
                                        val on = i == folder
                                        val back by animateColorAsState(if (on) MaterialTheme.colorScheme.surfaceContainerHighest else Color.Transparent, label = "back")
                                        FolderTab(name, count(i), on, Modifier.clip(CircleShape).background(back).padding(horizontal = 14.dp), if (i < Folder.entries.size) null else ({ changing = i - Folder.entries.size })) { folder = i }
                                    }
                                }
                                IconButton({ changing = -1 }, Modifier.size(34.dp)) { Icon(Icons.Outlined.CreateNewFolder, tr("New folder"), Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant) }
                            }
                        }
                    }
                }
            }
        },
        contentWindowInsets = WindowInsets(0),
        floatingActionButton = {
            // Out of the way while reading down the list.
            AnimatedVisibility(selected.isEmpty() && !searching && !(list.lastScrolledForward && list.canScrollBackward), enter = scaleIn() + fadeIn(), exit = scaleOut() + fadeOut()) {
                Box(Modifier.padding(bottom = tabSpace() - 12.dp)) { RoundButton(Icons.Filled.Edit, tr("New chat"), 56.dp) { s.screen = Screen.NewChat } }
            }
        },
    ) { pad ->
        Column(Modifier.padding(top = pad.calculateTopPadding())) {
            val stories = !searching && !archive && folder == 0
            if (shown.isEmpty() && hits.isEmpty() && (archived.isEmpty() || !stories)) Empty(s, if (searching) tr("No results") else if (s.chats.isEmpty()) tr("No chats yet") else tr("Nothing here"), s.chats.isEmpty() && !searching)
            else LazyColumn(Modifier.fillMaxSize().imePadding(), list, contentPadding = PaddingValues(top = 4.dp, bottom = tabSpace() + 56.dp)) {
                if (stories) item(key = "stories") { StoryRow(s) }
                if (stories && archived.isNotEmpty()) item(key = "archive") { ArchiveRow(archived, Modifier.animateItem()) { archive = true } }
                items(shown, key = { it.id }) { c ->
                    val on = c.id in picked
                    val toggle = { picked = if (on) picked - c.id else picked + c.id }
                    SwipeRow(s, c, selected.isEmpty(), Modifier.animateItem()) {
                        ChatRow(s, c, on, onLongClick = toggle) {
                            if (selected.isEmpty()) s.screen = Screen.Conversation(c.id) else toggle()
                        }
                    }
                }
                if (hits.isNotEmpty()) item { Label(tr("Messages")) }
                items(hits) { h -> HitRow(h, query.trim()) { s.screen = Screen.Conversation(h.chat, h.msg) } }
            }
        }
    }
    renaming?.let { chat -> RenameDialog(s, chat) { renaming = null; picked = emptySet() } }
    changing?.let { at -> FolderDialog(s, at, folders.getOrNull(at)) { changing = null } }
    if (deleting) DeleteChats(s, selected.map { it.id }, { deleting = false }) { picked = emptySet() }
}

@Composable
private fun SearchPill(query: String, onChange: (String) -> Unit, active: Boolean, onFocus: (Boolean) -> Unit, onStop: () -> Unit) = Surface(
    Modifier.padding(horizontal = 14.dp, vertical = 5.dp).fillMaxWidth().height(46.dp), CircleShape, MaterialTheme.colorScheme.surfaceContainerHigh,
) {
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    Row(verticalAlignment = Alignment.CenterVertically) {
        Crossfade(active, label = "search") {
            if (it) IconButton(onStop, Modifier.size(46.dp)) { Icon(Icons.AutoMirrored.Outlined.ArrowBack, tr("Back"), tint = quiet) }
            else Box(Modifier.size(46.dp), Alignment.Center) { Icon(Icons.Outlined.Search, null, tint = quiet) }
        }
        BasicTextField(
            query, onChange, Modifier.weight(1f).onFocusChanged { onFocus(it.isFocused) }, singleLine = true,
            textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface), cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
            decorationBox = { inner ->
                Box(Modifier.fillMaxHeight(), Alignment.CenterStart) {
                    if (query.isEmpty()) Text(tr("Search"), color = quiet, style = MaterialTheme.typography.bodyLarge)
                    inner()
                }
            },
        )
        if (query.isNotEmpty()) IconButton({ onChange("") }, Modifier.size(46.dp)) { Icon(Icons.Outlined.Close, tr("Clear"), tint = quiet) }
    }
}

/** One line instead of all the chats that are out of the way. */
@Composable
private fun ArchiveRow(chats: List<ChatView>, modifier: Modifier, onClick: () -> Unit) = Row(
    modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 8.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
) {
    Box(Modifier.size(56.dp), Alignment.Center) { Icon(Icons.Outlined.Archive, null, tint = MaterialTheme.colorScheme.onSurfaceVariant) }
    Column(Modifier.weight(1f)) {
        Text(tr("Archived"), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
        Text(chats.joinToString { it.title }, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    Text(chats.size.toString(), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/** The name of a folder and what is in it. `at` = -1: a new one. */
@Composable
private fun FolderDialog(s: AppState, at: Int, now: FolderView?, onClose: () -> Unit) {
    var name by remember { mutableStateOf(now?.name ?: "") }
    var picks by remember { mutableStateOf(now?.chats?.toSet() ?: emptySet()) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(tr(if (now == null) "New folder" else "Edit folder")) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Field(name, tr("Name")) { name = it.take(40) }
                LazyColumn(Modifier.heightIn(max = 320.dp)) {
                    items(s.chats.filter { it.accepted }, key = { it.id }) { c ->
                        val on = c.id in picks
                        PersonRow(c.title, s.photo(c.id, c.photo), Modifier.semantics { selected = on }, trailing = { Tick(on) }, lead = { ChatAvatar(s, c, 46.dp) }) { picks = if (on) picks - c.id else picks + c.id }
                    }
                }
            }
        },
        confirmButton = { TextButton({ s.act { it.setFolder(if (now == null) null else at.toUInt(), name, picks.toList()) }; onClose() }, enabled = name.isNotBlank()) { Text(tr("Save")) } },
        dismissButton = {
            if (now != null) TextButton({ s.act { it.deleteFolder(at.toUInt()) }; onClose() }) { Text(tr("Delete"), color = MaterialTheme.colorScheme.error) }
            TextButton(onClose) { Text(tr("Cancel")) }
        },
    )
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun FolderTab(label: String, count: Int, on: Boolean, modifier: Modifier, onLongClick: (() -> Unit)? = null, onClick: () -> Unit) {
    val ink by animateColorAsState(if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant, label = "ink")
    Row(
        Modifier.fillMaxHeight().clip(CircleShape).combinedClickable(role = Role.Tab, onLongClick = onLongClick, onLongClickLabel = onLongClick?.let { tr("Edit folder") }, onClick = onClick).semantics { selected = on }.then(modifier),
        Arrangement.Center, Alignment.CenterVertically,
    ) {
        Text(label, color = ink, style = MaterialTheme.typography.labelLarge, maxLines = 1)
        if (count > 0) Box(Modifier.padding(start = 5.dp).defaultMinSize(18.dp, 18.dp).background(if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceContainerHighest, CircleShape).padding(horizontal = 5.dp), Alignment.Center) {
            Text(count.toString(), color = if (on) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.Bold)
        }
    }
}

/** A ghost that floats while there is nothing to show. */
@Composable
fun FloatingGhost(size: Dp, mood: String) = Image(remember(mood) { stickerBitmap(mood).asImageBitmap() }, null, Modifier.size(size).floating())

/** Bobs up and down. */
@Composable
fun Modifier.floating(): Modifier {
    val y by rememberInfiniteTransition(label = "float").animateFloat(-6f, 6f, infiniteRepeatable(tween(1600, easing = FastOutSlowInEasing), RepeatMode.Reverse), label = "y")
    return graphicsLayer { translationY = y.dp.toPx(); rotationZ = y / 3 }
}

@Composable
private fun Empty(s: AppState, text: String, start: Boolean) = Column(
    Modifier.fillMaxSize().padding(32.dp), horizontalAlignment = Alignment.CenterHorizontally,
    verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
) {
    FloatingGhost(132.dp, if (start) "boo" else "sad")
    Text(text, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    if (start) FilledTonalButton({ s.screen = Screen.NewChat }) { Text(tr("Start chat")) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SelectionBar(
    s: AppState, selected: List<ChatView>,
    onClear: () -> Unit, onAll: () -> Unit, onRename: () -> Unit, onDelete: () -> Unit,
) {
    var more by remember { mutableStateOf(false) }
    var timer by remember { mutableStateOf(false) }
    val one = selected.singleOrNull()
    val pin = selected.any { !it.pinned }
    val mute = selected.any { !it.muted }
    val archive = selected.any { !it.archived }
    TopAppBar(
        title = { BarTitle(selected.size.toString()) },
        navigationIcon = { IconButton(onClear) { Icon(Icons.Outlined.Close, tr("Cancel")) } },
        actions = {
            IconButton({ s.act { g -> selected.forEach { g.setPinned(it.id, pin) } }; onClear() }) { Icon(Icons.Outlined.PushPin, tr(if (pin) "Pin" else "Unpin")) }
            IconButton({ s.act { g -> selected.forEach { g.setMuted(it.id, mute) } }; onClear() }) {
                Icon(if (mute) Icons.Outlined.NotificationsOff else Icons.Outlined.Notifications, tr(if (mute) "Mute" else "Unmute"))
            }
            IconButton(onDelete) { Icon(Icons.Outlined.Delete, tr("Delete")) }
            IconButton({ more = true }) { Icon(Icons.Outlined.MoreVert, tr("Menu")) }
            DropdownMenu(more, { more = false }, shape = RoundedCornerShape(16.dp)) {
                DropdownMenuItem(
                    { Text(tr(if (archive) "Archive" else "Unarchive")) },
                    { more = false; s.act { g -> selected.forEach { g.setArchived(it.id, archive) } }; onClear() },
                    leadingIcon = { Icon(if (archive) Icons.Outlined.Archive else Icons.Outlined.Unarchive, null) },
                )
                DropdownMenuItem({ Text(tr("Select all")) }, { more = false; onAll() }, leadingIcon = { Icon(Icons.Outlined.SelectAll, null) })
                DropdownMenuItem(
                    { Text(tr("Mark as read")) },
                    { more = false; s.act { g -> selected.forEach { g.markRead(it.id) } }; onClear() },
                    leadingIcon = { Icon(Icons.Outlined.DoneAll, null) },
                )
                DropdownMenuItem({ Text(tr("Disappearing messages")) }, { more = false; timer = true }, leadingIcon = { Icon(Icons.Outlined.Timer, null) })
                if (one != null && !one.notes) {
                    DropdownMenuItem({ Text(tr("Rename")) }, { more = false; onRename() }, leadingIcon = { Icon(Icons.Outlined.Edit, null) })
                    DropdownMenuItem({ Text(tr("Chat info")) }, { more = false; onClear(); s.screen = Screen.Info(one.id) }, leadingIcon = { Icon(Icons.Outlined.Info, null) })
                }
            }
        },
    )
    if (timer) Choice(tr("Disappearing messages"), TTL_CHOICES, one?.ttl, { ttlText(it) }, { timer = false }) { t ->
        s.act { g -> selected.filter { it.ttl != t }.forEach { g.setTtl(it.id, t) } }
        onClear()
    }
}

/** Swipe right to pin, left to mute. The same is in the bar after a long press. */
@Composable
private fun SwipeRow(s: AppState, c: ChatView, enabled: Boolean, modifier: Modifier, content: @Composable () -> Unit) {
    var drag by remember { mutableFloatStateOf(0f) }
    val reach = with(LocalDensity.current) { 84.dp.toPx() }
    val haptic = LocalHapticFeedback.current
    val shift by animateFloatAsState(drag, spring(Spring.DampingRatioNoBouncy, if (drag == 0f) Spring.StiffnessMediumLow else Spring.StiffnessHigh), label = "swipe")
    Box(
        modifier.draggable(
            rememberDraggableState {
                val before = abs(drag) >= reach
                drag = (drag + it).coerceIn(-reach * 1.15f, reach * 1.15f)
                if (!before && abs(drag) >= reach) haptic.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
            },
            Orientation.Horizontal, enabled,
            onDragStopped = {
                if (drag >= reach) s.act { it.setPinned(c.id, !c.pinned) }
                if (drag <= -reach) s.act { it.setMuted(c.id, !c.muted) }
                drag = 0f
            },
        ),
    ) {
        if (shift != 0f) {
            val right = shift > 0
            Box(Modifier.matchParentSize().background(if (right) strongColor else Tile.orange).padding(horizontal = 26.dp), if (right) Alignment.CenterStart else Alignment.CenterEnd) {
                val k = (abs(shift) / reach).coerceIn(0f, 1f)
                Icon(
                    if (right) Icons.Outlined.PushPin else if (c.muted) Icons.Outlined.Notifications else Icons.Outlined.NotificationsOff,
                    null, Modifier.graphicsLayer { scaleX = 0.6f + 0.5f * k; scaleY = scaleX; alpha = k }, tint = if (right) onStrong else Color.White,
                )
            }
        }
        Box(Modifier.graphicsLayer { translationX = shift }.background(MaterialTheme.colorScheme.background)) { content() }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChatRow(s: AppState, c: ChatView, picked: Boolean, onLongClick: () -> Unit, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth()
        .background(MaterialTheme.colorScheme.primary.copy(alpha = animateFloatAsState(if (picked) 0.14f else 0f, label = "picked").value))
        .combinedClickable(onClick = onClick, onLongClick = onLongClick, onLongClickLabel = tr("Select"))
        .semantics { selected = picked }
        .padding(horizontal = 16.dp, vertical = 9.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    Box {
        ChatAvatar(s, c, 56.dp)
        androidx.compose.animation.AnimatedVisibility(picked, Modifier.align(Alignment.BottomEnd), enter = scaleIn(spring(Spring.DampingRatioMediumBouncy)), exit = scaleOut()) {
            Box(Modifier.size(24.dp).background(MaterialTheme.colorScheme.background, CircleShape).padding(2.dp).background(Brand.green, CircleShape), Alignment.Center) {
                Icon(Icons.Outlined.Check, null, Modifier.size(15.dp), tint = Color.White)
            }
        }
    }
    Column(Modifier.weight(1f).padding(start = 14.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                Text(c.title, Modifier.weight(1f, fill = false), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (c.verified) Icon(Icons.Filled.Verified, tr("Verified"), Modifier.padding(start = 4.dp).size(16.dp), tint = Brand.green)
                if (c.dev) DevTag(Modifier.padding(start = 4.dp))
                if (c.muted) Icon(Icons.AutoMirrored.Outlined.VolumeOff, tr("Muted"), Modifier.padding(start = 4.dp).size(15.dp), tint = quiet)
            }
            c.previewState?.let { StateIcon(it, MaterialTheme.colorScheme.primary, Modifier.padding(horizontal = 4.dp).size(16.dp)) }
            Text(
                listTime(c.lastTs), style = MaterialTheme.typography.labelMedium,
                color = if (c.unread > 0u && !c.muted) MaterialTheme.colorScheme.primary else quiet,
            )
        }
        Row(Modifier.heightIn(min = 22.dp), verticalAlignment = Alignment.CenterVertically) {
            Preview(c, s.drafts[c.id], Modifier.weight(1f))
            if (c.pinned && c.unread == 0u) Icon(Icons.Filled.PushPin, tr("Pinned"), Modifier.padding(start = 8.dp).size(16.dp).graphicsLayer { rotationZ = 45f }, tint = quiet.copy(alpha = 0.6f))
            if (c.mentioned) Box(Modifier.padding(start = 8.dp).size(22.dp).background(strongColor, CircleShape), Alignment.Center) { Icon(Icons.Outlined.AlternateEmail, tr("You were mentioned"), Modifier.size(15.dp), tint = onStrong) }
            AnimatedVisibility(c.unread > 0u, enter = scaleIn(spring(Spring.DampingRatioMediumBouncy)) + fadeIn(), exit = scaleOut() + fadeOut()) {
                // Kept while it shrinks away.
                var last by remember { mutableStateOf(c.unread) }
                if (c.unread > 0u) last = c.unread
                Box(
                    Modifier.padding(start = 8.dp).defaultMinSize(22.dp, 22.dp).background(if (c.muted) Color(0xFF6B7076) else strongColor, CircleShape).padding(horizontal = 7.dp),
                    Alignment.Center,
                ) { Text(last.toString(), color = if (c.muted) Color.White else onStrong, style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Bold) }
            }
        }
    }
}

@Composable
private fun HitRow(h: HitView, query: String, onClick: () -> Unit) = Column(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 20.dp, vertical = 10.dp)) {
    Row {
        Text(h.name, Modifier.weight(1f), fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(listTime(h.ts), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    // Start a little before what was found, so it shows in a long message.
    val text = h.text.replace('\n', ' ')
    val from = (text.indexOf(query, ignoreCase = true) - 16).coerceAtLeast(0)
    val cut = (if (from > 0) "…" else "") + text.drop(from)
    val at = cut.indexOf(query, ignoreCase = true)
    val mark = SpanStyle(MaterialTheme.colorScheme.primary, fontWeight = FontWeight.SemiBold)
    Text(buildAnnotatedString { append(cut); if (at >= 0) addStyle(mark, at, minOf(at + query.length, cut.length)) }, maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/** What a message is, in one line: an icon for anything but text. */
fun kindLabel(kind: MsgKind, text: String): Pair<ImageVector?, String> = when {
    kind == MsgKind.DELETED -> Icons.Outlined.Block to tr("Message deleted")
    kind == MsgKind.SYSTEM -> null to rustText(text)
    kind == MsgKind.TEXT -> text.takeIf { it.startsWith("ghosting-join:") }?.let { inviteName(it) }?.let { Icons.Outlined.GroupAdd to tr("Invite to %s", it) } ?: (null to text)
    kind == MsgKind.CONTACT -> Icons.Outlined.Person to text
    kind == MsgKind.POLL -> Icons.Outlined.Poll to text
    kind == MsgKind.ONCE -> RingIcon to tr(if (isVideo(text)) "View-once video" else "View-once photo")
    kind == MsgKind.OPENED -> RingIcon to tr("Opened")
    isSticker(text) -> Icons.Outlined.EmojiEmotions to tr("Sticker")
    isGif(text) -> Icons.Outlined.Gif to "GIF"
    isImage(text) -> Icons.Outlined.Image to tr("Photo")
    isVoice(text) -> Icons.Outlined.Mic to tr("Voice message")
    isVideo(text) -> Icons.Outlined.Videocam to tr("Video")
    else -> Icons.Outlined.Description to text
}

/** Last message in the chat list: who, an icon for attachments, then the text. An unsent draft comes first. */
@Composable
private fun Preview(c: ChatView, draft: String?, modifier: Modifier) = Row(modifier, verticalAlignment = Alignment.CenterVertically) {
    val color = MaterialTheme.colorScheme.onSurfaceVariant
    val style = MaterialTheme.typography.bodyMedium
    if (!c.accepted) return@Row Text(tr("Wants to chat with you"), style = style, color = MaterialTheme.colorScheme.primary, maxLines = 1)
    typingText(c)?.let { return@Row Text(it, style = style, color = MaterialTheme.colorScheme.primary, maxLines = 1, overflow = TextOverflow.Ellipsis) }
    if (draft != null) {
        Text(tr("Draft") + ": ", style = style, color = MaterialTheme.colorScheme.error, maxLines = 1)
        return@Row Text(draft.replace('\n', ' '), style = style, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    if (c.group && c.previewWho.isNotEmpty()) Text("${whoText(c.previewWho)}: ", style = style, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
    val (icon, text) = kindLabel(c.previewKind, c.preview)
    if (icon != null) Icon(icon, null, Modifier.padding(end = 4.dp).size(17.dp), tint = MaterialTheme.colorScheme.primary)
    Text(text, style = style, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

/** Who is writing right now, if anyone. */
fun typingText(c: ChatView): String? = when {
    c.typing.isEmpty() -> null
    !c.group -> tr("typing…")
    c.typing.size == 1 -> tr("%s is typing…", c.typing[0])
    else -> tr("%d are typing…", c.typing.size)
}

@Composable
fun RenameDialog(s: AppState, chat: ChatView, onClose: () -> Unit) {
    var name by remember { mutableStateOf(chat.name) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(tr("Rename")) },
        text = { Field(name, tr("Name")) { name = it } },
        confirmButton = { TextButton({ s.act { it.rename(chat.id, name) }; onClose() }, enabled = name.isNotBlank()) { Text(tr("Save")) } },
        dismissButton = { TextButton(onClose) { Text(tr("Cancel")) } },
    )
}

@Composable
fun DeleteChats(s: AppState, ids: List<String>, onClose: () -> Unit, onDone: () -> Unit) = Confirm(
    if (ids.size == 1) tr("Delete this chat?") else tr("Delete %d chats?", ids.size),
    tr("Deleted from this phone only. Groups you delete, you also leave."), tr("Delete"), onClose,
) {
    s.act { g -> ids.forEach { g.deleteChat(it) } }
    onDone()
}
