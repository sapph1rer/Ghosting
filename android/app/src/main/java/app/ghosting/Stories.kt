package app.ghosting

import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.animation.animateColorAsState
import androidx.compose.material.icons.filled.Palette
import android.content.Context
import android.graphics.Bitmap
import android.graphics.SurfaceTexture
import android.media.MediaPlayer
import android.system.Os
import android.system.OsConstants
import android.view.Surface
import android.view.TextureView
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Group
import androidx.compose.material.icons.filled.PhotoCamera
import androidx.compose.material.icons.filled.TextFields
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.delay
import uniffi.ghosting_ffi.FileReader
import uniffi.ghosting_ffi.FileView
import uniffi.ghosting_ffi.Ghost
import uniffi.ghosting_ffi.MsgKind
import uniffi.ghosting_ffi.MsgState
import uniffi.ghosting_ffi.MsgView
import uniffi.ghosting_ffi.StoriesView

/** What the engine calls the chat that files of stories are in. */
private const val STORIES = "stories"
private const val SHOWN_MILLIS = 6000
private const val MAX_TEXT = 700
/** The same list as in engine/src/chat/story.rs; the first letter of the id says which one the author chose. */
private val PAPERS = listOf(0xFF33383F, 0xFF3D5AFE, 0xFF7B49C8, 0xFFC04468, 0xFF2C8570, 0xFFC97320)
private fun paper(id: String) = Color(PAPERS[id.first().code % PAPERS.size])

/** Round pictures above the chats: mine, then everyone who told something in the last day. */
@Composable
fun StoryRow(s: AppState) {
    val all = remember(s.tick) { s.ghost?.stories() ?: emptyList() }
    val people = remember(s.chats) { s.ghost?.storyPeople() ?: emptyList() }
    var adding by remember { mutableStateOf(false) }
    var showing by remember { mutableStateOf<String?>(null) }
    if (all.isEmpty() && people.isEmpty()) return
    val mine = all.firstOrNull { it.mine }
    LazyRow(Modifier.fillMaxWidth(), contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        item(key = "me") {
            Circle(tr("My story"), if (mine == null) null else false, { if (mine != null) showing = mine.who.id else adding = true }) {
                MyAvatar(s, 56.dp)
                Box(
                    Modifier.align(Alignment.BottomEnd).size(24.dp).background(MaterialTheme.colorScheme.background, CircleShape).padding(2.dp).background(strongColor, CircleShape)
                        .clickable(onClickLabel = tr("Add to my story")) { adding = true },
                    Alignment.Center,
                ) { Icon(Icons.Filled.Add, tr("Add to my story"), Modifier.size(15.dp), tint = onStrong) }
            }
        }
        items(all.filter { !it.mine }, key = { it.who.id }) { p ->
            Circle(p.who.name, p.items.any { it.state != MsgState.READ }, { showing = p.who.id }, Modifier.animateItem()) { Avatar(p.who.name, 56.dp, photo = s.photo(p.who.id, p.who.photo)) }
        }
    }
    if (adding) AddStory(s) { adding = false }
    showing?.let { who -> StoryViewer(s, all, who) { showing = null } }
}

/** `fresh`: a bright ring, a quiet one, or none. */
@Composable
private fun Circle(name: String, fresh: Boolean?, onClick: () -> Unit, modifier: Modifier = Modifier, picture: @Composable androidx.compose.foundation.layout.BoxScope.() -> Unit) = Column(
    modifier.width(72.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(16.dp)).clickable(onClick = onClick).padding(vertical = 4.dp),
    Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
) {
    val ring = when (fresh) { true -> strongColor; false -> MaterialTheme.colorScheme.outlineVariant; null -> Color.Transparent }
    Box(Modifier.size(64.dp).border(if (fresh == true) 2.5.dp else 1.5.dp, ring, CircleShape), Alignment.Center, content = { Box(content = picture) })
    Text(name, style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = if (fresh == true) FontWeight.SemiBold else null)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AddStory(s: AppState, onClose: () -> Unit) {
    var how by remember { mutableStateOf("") }
    val people = remember { s.ghost?.storyPeople() ?: emptyList() }
    var hidden by remember { mutableStateOf(s.ghost?.storyHidden()?.toSet() ?: emptySet()) }
    val seeing = people.count { it.id !in hidden }
    when (how) {
        "" -> ModalBottomSheet(onClose) {
            Column(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 32.dp), Arrangement.spacedBy(12.dp)) {
                Text(tr("New story"), Modifier.padding(start = 8.dp), style = MaterialTheme.typography.titleLarge)
                Section(note = tr("Gone after 24 hours. End-to-end encrypted.")) {
                    SettingRow(Icons.Filled.PhotoCamera, tr("Photo or video"), tile = Tile.pink) { how = "camera" }
                    SettingRow(Icons.Filled.TextFields, tr("Text"), tile = Tile.violet) { how = "text" }
                }
                Section { SettingRow(Icons.Filled.Group, tr("Who can see it"), if (seeing == people.size) tr("All contacts") else "$seeing / ${people.size}", Tile.green) { how = "people" } }
            }
        }
        "camera" -> CameraDialog(onClose, { f, _ -> onClose(); s.work({ s.toast = tr("Story shared") }) { it.storyFile(f.name, f.bytes) } }, onClip = { fd, _ ->
            onClose()
            s.work({ s.toast = tr("Story shared") }) {
                Os.lseek(fd.fileDescriptor, 0, OsConstants.SEEK_SET)
                it.storyFd(photoName("mp4", "video"), fd.detachFd()) // Rust closes it
            }
        }, once = false)
        "text" -> TextStory(onClose) { t, on -> onClose(); s.act { it.storyText(t, on.toUByte()); s.toast = tr("Story shared") } }
        else -> AlertDialog(
            onDismissRequest = { how = "" },
            title = { Text(tr("Who can see it")) },
            text = {
                LazyColumn(Modifier.heightIn(max = 380.dp)) {
                    items(people, key = { it.id }) { p ->
                        val on = p.id !in hidden
                        PersonRow(p.name, s.photo(p.id, p.photo), Modifier.semantics { selected = on }, trailing = { Tick(on) }) { hidden = if (on) hidden + p.id else hidden - p.id }
                    }
                }
            },
            confirmButton = { TextButton({ s.act { it.setStoryHidden(hidden.toList()) }; how = "" }) { Text(tr("Save")) } },
        )
    }
}

@Composable
private fun TextStory(onClose: () -> Unit, onSend: (String, Int) -> Unit) = Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
    var text by remember { mutableStateOf("") }
    var on by remember { mutableIntStateOf(0) }
    val back by animateColorAsState(Color(PAPERS[on]), label = "paper")
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { delay(150); runCatching { focus.requestFocus() } }
    Box(Modifier.fillMaxSize().background(back).statusBarsPadding().navigationBarsPadding().imePadding()) {
        BasicTextField(
            text, { text = it.take(MAX_TEXT) }, Modifier.align(Alignment.Center).fillMaxWidth().padding(28.dp).focusRequester(focus),
            textStyle = storyStyle(text), cursorBrush = SolidColor(Color.White),
            decorationBox = { inner -> Box(Modifier.fillMaxWidth(), Alignment.Center) { if (text.isEmpty()) Text(tr("What's new?"), color = Color.White.copy(alpha = 0.6f), style = storyStyle("")); inner() } },
        )
        GlassButton(Icons.Filled.Close, tr("Close"), Modifier.padding(12.dp), onClick = onClose)
        GlassButton(Icons.Filled.Palette, tr("Color"), Modifier.align(Alignment.TopEnd).padding(12.dp)) { on = (on + 1) % PAPERS.size }
        if (text.isNotBlank()) Box(Modifier.align(Alignment.BottomEnd).padding(20.dp)) { SendButton(false) { onSend(text, on) } }
    }
}

@Composable
private fun storyStyle(text: String) = MaterialTheme.typography.headlineMedium.copy(
    color = Color.White, textAlign = TextAlign.Center, fontSize = (if (text.length < 80) 30 else if (text.length < 250) 22 else 16).sp, lineHeight = (if (text.length < 80) 42 else if (text.length < 250) 32 else 24).sp,
)

/** One person after another. Tap the right side for the next one, the left for the one before; hold to stop the clock. */
@Composable
private fun StoryViewer(s: AppState, all: List<StoriesView>, first: String, onClose: () -> Unit) = Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
    // The order stays as it was when this opened; what is in it doesn't.
    val order = remember { all.map { it.who.id } }
    var who by remember { mutableStateOf(first) }
    val person = all.firstOrNull { it.who.id == who }
    fun start(p: StoriesView?) = p?.items?.indexOfFirst { !p.mine && it.state != MsgState.READ }?.coerceAtLeast(0) ?: 0
    var at by remember { mutableStateOf(person?.items?.getOrNull(start(person))?.id) }
    val i = person?.items?.indexOfFirst { it.id == at } ?: -1
    val m = person?.items?.getOrNull(i)
    fun go(step: Int) {
        val next = person?.items?.getOrNull(i + step)
        if (next != null) { at = next.id; return }
        val p = all.firstOrNull { it.who.id == order.getOrNull(order.indexOf(who) + step) }
        if (p == null) { if (step > 0) onClose(); return }
        who = p.who.id
        at = p.items.getOrNull(if (step < 0) p.items.lastIndex else start(p))?.id
    }
    // Taken back or run out while it was open.
    LaunchedEffect(m == null) { if (m == null) onClose() }
    if (person == null || m == null) return@Dialog
    LaunchedEffect(m.id, s.inactive) { if (!m.mine && m.state != MsgState.READ && !s.inactive) s.act { it.seeStory(m.id, "") } }
    LaunchedEffect(m.id, m.fileState) { if (m.fileState == FileView.OFFERED) s.act { it.fetch(STORIES, m.id) } }

    var held by remember { mutableStateOf(false) }
    var writing by remember { mutableStateOf(false) }
    var viewers by remember { mutableStateOf(false) }
    var length by remember(m.id) { mutableStateOf<Int?>(if (m.kind == MsgKind.TEXT) SHOWN_MILLIS + m.text.length * 25 else null) }
    val part = remember(m.id) { Animatable(0f) }
    val stopped = held || writing || viewers || s.inactive
    LaunchedEffect(m.id, length, stopped) {
        val ms = length ?: return@LaunchedEffect
        if (stopped) return@LaunchedEffect
        part.animateTo(1f, tween((ms * (1f - part.value)).toInt(), easing = LinearEasing))
        go(1)
    }
    Box(Modifier.fillMaxSize().background(if (m.kind == MsgKind.TEXT) paper(m.id) else Color.Black)) {
        Box(
            Modifier.fillMaxSize()
                .semantics { onClick(tr("Next")) { go(1); true } }
                .pointerInput(m.id) {
                    detectTapGestures(
                        onPress = { val t = System.currentTimeMillis(); held = true; tryAwaitRelease(); held = false; if (System.currentTimeMillis() - t < 250) go(if (it.x < size.width / 3) -1 else 1) },
                    )
                },
            Alignment.Center,
        ) {
            key(m.id) {
                if (m.kind == MsgKind.TEXT) Text(m.text, Modifier.padding(28.dp), style = storyStyle(m.text))
                else StoryFile(s, m, stopped) { length = it }
            }
        }
        Column(Modifier.statusBarsPadding().padding(horizontal = 10.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp)) {
                person.items.forEachIndexed { n, _ ->
                    Box(Modifier.weight(1f).height(3.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.35f))) {
                        Box(Modifier.fillMaxHeight().fillMaxWidth(if (n < i) 1f else if (n == i) part.value else 0f).background(Color.White))
                    }
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (person.mine) MyAvatar(s, 38.dp) else Avatar(person.who.name, 38.dp, photo = s.photo(person.who.id, person.who.photo))
                Column(Modifier.weight(1f).padding(start = 10.dp)) {
                    Text(if (person.mine) tr("My story") else person.who.name, color = Color.White, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(clock(m.ts), color = Color.White.copy(alpha = 0.8f), style = MaterialTheme.typography.labelMedium)
                }
                if (person.mine) IconButton({ s.act { it.deleteStory(m.id) }; go(1) }) { Icon(Icons.Outlined.Delete, tr("Delete"), tint = Color.White) }
                IconButton(onClose) { Icon(Icons.Outlined.Close, tr("Close"), tint = Color.White) }
            }
        }
        if (person.mine) Viewers(s, m, viewers, { viewers = it }, Modifier.align(Alignment.BottomCenter))
        else key(m.id) { Answer(s, person.who.id, m, { writing = it }, Modifier.align(Alignment.BottomCenter)) }
    }
}

/** A line to its author, or just a heart. */
@Composable
private fun Answer(s: AppState, who: String, m: MsgView, onWriting: (Boolean) -> Unit, modifier: Modifier) {
    var text by remember { mutableStateOf("") }
    val focus = LocalFocusManager.current
    val liked = m.reactions.firstOrNull { it.mine }?.emoji ?: ""
    Column(modifier.fillMaxWidth().navigationBarsPadding().imePadding().padding(12.dp), Arrangement.spacedBy(10.dp)) {
        AnimatedVisibility(text.isEmpty(), enter = fadeIn(), exit = fadeOut()) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
                listOf("❤️", "😂", "😮", "😢", "👍", "🔥").forEach { e ->
                    Text(
                        e, Modifier.clip(CircleShape).background(if (liked == e) Color.White.copy(alpha = 0.3f) else Color.Transparent).clickable { s.act { it.seeStory(m.id, e) } }.padding(8.dp),
                        fontSize = 26.sp,
                    )
                }
            }
        }
        Row(Modifier.fillMaxWidth().background(Color.Black.copy(alpha = 0.45f), CircleShape).padding(start = 20.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            BasicTextField(
                text, { text = it }, Modifier.weight(1f).padding(vertical = 14.dp).onFocusChanged { onWriting(it.isFocused) }, singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = Color.White), cursorBrush = SolidColor(Color.White),
                decorationBox = { inner -> Box { if (text.isEmpty()) Text(tr("Reply"), color = Color.White.copy(alpha = 0.7f), style = MaterialTheme.typography.bodyLarge); inner() } },
            )
            IconButton({
                val t = text.trim()
                text = ""
                focus.clearFocus()
                s.act { it.sendText(who, t, m.id) }
                s.toast = tr("Sent")
            }, enabled = text.isNotBlank()) { Icon(Icons.AutoMirrored.Filled.Send, tr("Send"), tint = Color.White.copy(alpha = if (text.isBlank()) 0.4f else 1f)) }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Viewers(s: AppState, m: MsgView, open: Boolean, onOpen: (Boolean) -> Unit, modifier: Modifier) {
    val list = remember(s.tick, m.id) { s.ghost?.storyViewers(m.id) ?: emptyList() }
    Row(
        modifier.navigationBarsPadding().padding(16.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.45f)).clickable { onOpen(true) }.padding(horizontal = 18.dp, vertical = 10.dp),
        Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
    ) {
        Icon(Icons.Outlined.Visibility, null, Modifier.size(20.dp), tint = Color.White)
        Text(tr("Seen by %d", list.size), color = Color.White)
    }
    if (open) ModalBottomSheet({ onOpen(false) }) {
        LazyColumn(Modifier.heightIn(min = 160.dp, max = 420.dp).padding(bottom = 24.dp)) {
            if (list.isEmpty()) item { Text(tr("Nobody has looked yet"), Modifier.padding(24.dp), color = MaterialTheme.colorScheme.onSurfaceVariant) }
            items(list, key = { it.who.id }) { v -> PersonRow(v.who.name, s.photo(v.who.id, v.who.photo), trailing = { Text(v.emoji, fontSize = 22.sp) }, onClick = null) }
        }
    }
}

/** `onLength`: it is on the screen now, and this is how long it stays. */
@Composable
private fun StoryFile(s: AppState, m: MsgView, stopped: Boolean, onLength: (Int) -> Unit) {
    if (m.fileState == FileView.LOST) return LaunchedEffect(Unit) { onLength(2000) }.also { Text(tr("No longer available"), color = Color.White) }
    if (m.fileState != FileView.READY) return CircularProgressIndicator(color = Color.White)
    if (isVideo(m.text)) {
        val film by produceState<FileReader?>(null) { value = bg { s.ghost!!.openFile(STORIES, m.id) }.onFailure { onLength(2000) }.getOrNull() }
        film?.let { Film(it, stopped, onLength) }
    } else {
        val photo by produceState<Bitmap?>(s.pictures[m.file]) {
            if (value == null) value = bg { decodeImage(s.ghost!!.fileData(STORIES, m.id), 2560) }.getOrNull()?.also { s.pictures.put(m.file, it) }
            onLength(if (value == null) 2000 else SHOWN_MILLIS)
        }
        photo?.let { Image(it.asImageBitmap(), tr("Photo"), Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
    }
}

@Composable
private fun Film(file: FileReader, stopped: Boolean, onLength: (Int) -> Unit) {
    val player = remember { MediaPlayer() }
    var ready by remember { mutableStateOf(false) }
    var ratio by remember { mutableFloatStateOf(9f / 16f) }
    DisposableEffect(Unit) {
        player.setOnErrorListener { _, _, _ -> onLength(2000); true }
        player.setOnVideoSizeChangedListener { _, w, h -> if (w > 0 && h > 0) ratio = (w.toFloat() / h).coerceIn(0.1f, 10f) }
        player.setOnPreparedListener { ready = true; onLength(it.duration.coerceAtLeast(1000)) }
        runCatching { player.setDataSource(Piecewise(file)); player.prepareAsync() }.onFailure { onLength(2000) }
        onDispose { player.release() }
    }
    LaunchedEffect(ready, stopped) { if (ready) runCatching { if (stopped) player.pause() else player.start() } }
    AndroidView({ ctx: Context ->
        TextureView(ctx).apply {
            surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                override fun onSurfaceTextureAvailable(t: SurfaceTexture, w: Int, h: Int) { runCatching { player.setSurface(Surface(t)) } }
                override fun onSurfaceTextureSizeChanged(t: SurfaceTexture, w: Int, h: Int) {}
                override fun onSurfaceTextureDestroyed(t: SurfaceTexture): Boolean { runCatching { player.setSurface(null) }; return true }
                override fun onSurfaceTextureUpdated(t: SurfaceTexture) {}
            }
        }
    }, Modifier.aspectRatio(ratio))
}
