package app.ghosting

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Forward
import androidx.compose.material.icons.automirrored.outlined.Reply
import androidx.compose.material.icons.automirrored.outlined.Undo
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.Block
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.GroupAdd
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material.icons.outlined.Person
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.Timer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.SecureFlagPolicy
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.ghosting_ffi.ChatView
import uniffi.ghosting_ffi.FileReader
import uniffi.ghosting_ffi.FileView
import uniffi.ghosting_ffi.LinkView
import uniffi.ghosting_ffi.MsgKind
import uniffi.ghosting_ffi.MsgView
import uniffi.ghosting_ffi.PersonView
import uniffi.ghosting_ffi.ReactionView
import uniffi.ghosting_ffi.inviteName
import uniffi.ghosting_ffi.links
import uniffi.ghosting_ffi.shortId

/** A message under the finger, and where it is on the screen. */
class Held(val m: MsgView, val at: Rect)

/** Offered first; the same ones as on the computer. */
private val REACTIONS = listOf("👍", "❤️", "😂", "😮", "😢", "🙏", "🔥")

/** One to three emoji and nothing else: shown large, without a bubble. */
fun bigEmoji(text: String): Boolean {
    if (text.length > 40) return false
    val emoji = text.codePoints().allMatch { it in 0x1F000..0x1FAFF || it in 0x2600..0x27BF || it in 0x2B00..0x2BFF || it == 0x200D || it == 0xFE0F }
    if (!emoji || text.isEmpty()) return false
    val it = android.icu.text.BreakIterator.getCharacterInstance().apply { setText(text) }
    var n = 0
    while (it.next() != android.icu.text.BreakIterator.DONE) n++
    return n <= 3
}

/** A bigger picture is shown as a file: it would not fit in memory whole. */
private val WHOLE = 15UL shl 20
private val MsgView.isVisual get() = kind == MsgKind.FILE && fileState == FileView.READY && ((isImage(text) && size <= WHOLE) || isVideo(text)) && !isSticker(text)
private val MsgView.isBare get() = (kind == MsgKind.FILE && isSticker(text) && fileState == FileView.READY) || (kind == MsgKind.TEXT && bigEmoji(text))

/** A line of the conversation: the bubble, who wrote it, and the reactions. Drag it right to answer. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun MessageRow(
    s: AppState, c: ChatView, m: MsgView, first: Boolean, last: Boolean, fresh: Boolean, quoted: MsgView?, lit: Boolean, hidden: Boolean, from: PersonView?,
    onJump: (String) -> Unit, onReply: () -> Unit, onHold: (Rect) -> Unit, onSave: () -> Unit,
) {
    val live = c.accepted && !c.left && m.kind != MsgKind.DELETED
    val haptic = LocalHapticFeedback.current
    var drag by remember { mutableFloatStateOf(0f) }
    val reach = with(LocalDensity.current) { 64.dp.toPx() }
    val shift by animateFloatAsState(drag, spring(Spring.DampingRatioLowBouncy, Spring.StiffnessMedium), label = "drag")
    val glow by animateColorAsState(if (lit) strongColor.copy(alpha = 0.3f) else Color.Transparent, tween(500), label = "lit")
    // Something new grows out of its own corner.
    val born = remember { Animatable(if (fresh) 0f else 1f) }
    LaunchedEffect(Unit) { born.animateTo(1f, spring(0.72f, Spring.StiffnessMediumLow)) }
    val place = remember { arrayOfNulls<LayoutCoordinates>(1) }
    val hold = {
        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
        place[0]?.takeIf { it.isAttached }?.let { onHold(Rect(it.positionInRoot(), it.size.toSize())) }
        Unit
    }
    Box(
        Modifier.fillMaxWidth().background(glow).padding(top = if (first) 7.dp else 2.dp)
            .draggable(
                rememberDraggableState {
                    val before = drag >= reach * 0.9f
                    drag = (drag + it).coerceIn(0f, reach)
                    if (!before && drag >= reach * 0.9f) haptic.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                },
                Orientation.Horizontal, enabled = live,
                onDragStopped = { if (drag >= reach * 0.9f) onReply(); drag = 0f },
            ),
    ) {
        if (shift > 1f) {
            val k = (shift / reach).coerceIn(0f, 1f)
            Box(Modifier.align(Alignment.CenterStart).padding(start = 8.dp).graphicsLayer { alpha = k; scaleX = k; scaleY = k }.size(34.dp).background(Color(0x6636393E), CircleShape), Alignment.Center) {
                Icon(Icons.AutoMirrored.Outlined.Reply, null, Modifier.size(20.dp), tint = Color.White)
            }
        }
        Row(
            Modifier.fillMaxWidth().graphicsLayer {
                translationX = shift
                alpha = born.value.coerceIn(0f, 1f)
                scaleX = 0.7f + 0.3f * born.value
                scaleY = scaleX
                transformOrigin = TransformOrigin(if (m.mine) 1f else 0f, 1f)
            },
            horizontalArrangement = if (m.mine) Arrangement.End else Arrangement.Start, verticalAlignment = Alignment.Bottom,
        ) {
            if (c.group && !m.mine) {
                if (last) Avatar(m.senderName, 34.dp, photo = from?.let { s.photo(it.id, it.photo) }) else Spacer(Modifier.width(34.dp))
            }
            Column(horizontalAlignment = if (m.mine) Alignment.End else Alignment.Start) {
                Box(Modifier.onGloballyPositioned { place[0] = it }.graphicsLayer { alpha = if (hidden) 0f else 1f }) {
                    Bubble(
                        s, c, m, first, last, quoted, onJump, onSave,
                        Modifier.combinedClickable(
                            onLongClickLabel = tr("More"), onLongClick = hold,
                            onDoubleClick = if (live) ({ haptic.performHapticFeedback(HapticFeedbackType.Confirm); s.act { it.react(c.id, m.id, "❤️") } }) else null,
                        ) {},
                        hold,
                    )
                }
                if (m.reactions.isNotEmpty()) Row(Modifier.padding(horizontal = TAIL + 2.dp, vertical = 3.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    m.reactions.forEach { r -> key(r.emoji) { Reaction(r) { if (live) s.act { it.react(c.id, m.id, r.emoji) } } } }
                }
            }
        }
    }
}

@Composable
private fun Reaction(r: ReactionView, onClick: () -> Unit) {
    val k = remember { Animatable(0.3f) }
    LaunchedEffect(r.count) { k.snapTo(minOf(k.value, 0.7f)); k.animateTo(1f, spring(0.4f, Spring.StiffnessMedium)) }
    val source = remember { MutableInteractionSource() }
    Row(
        Modifier.graphicsLayer { scaleX = k.value; scaleY = k.value }.press(source)
            .background(if (r.mine) SolidColor(MaterialTheme.colorScheme.primary) else SolidColor(MaterialTheme.colorScheme.surfaceContainerHigh), CircleShape)
            .clip(CircleShape).clickable(source, ripple(), onClick = onClick).semantics { selected = r.mine }.padding(horizontal = 9.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(r.emoji, fontSize = 15.sp)
        if (r.count > 1u) Text(
            " ${r.count}", style = MaterialTheme.typography.labelLarge,
            color = if (r.mine) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurface,
        )
    }
}

/** The bubble itself. Every tappable part inside also answers a long press, or it would swallow it. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Bubble(
    s: AppState, c: ChatView, m: MsgView, first: Boolean, last: Boolean, quoted: MsgView?,
    onJump: (String) -> Unit, onSave: () -> Unit, touch: Modifier, onHold: () -> Unit,
) {
    val gone = m.kind == MsgKind.DELETED
    val bare = m.isBare && m.reply == null
    val visual = m.isVisual
    val once = m.kind == MsgKind.ONCE || m.kind == MsgKind.OPENED
    val shape = remember(m.mine, first, last, bare, once, s.corner) { if (once) RoundedCornerShape(30.dp) else BubbleShape(m.mine, first, last && !bare, s.corner) }
    val fg = if (m.mine && !bare && !once) Color.White else MaterialTheme.colorScheme.onSurface
    val skin = LocalSkin.current
    val body = messageStyle(s.textSize)
    fun Modifier.tap(label: String? = null, onClick: () -> Unit) = combinedClickable(onClickLabel = label, onLongClick = onHold, onClick = onClick)
    val meta: @Composable () -> Unit = {
        Row(verticalAlignment = Alignment.CenterVertically) {
        if (m.id in c.pins) Icon(Icons.Outlined.PushPin, tr("Pinned message"), Modifier.padding(end = 3.dp).size(12.dp), tint = (if (bare) Color.White else fg).copy(alpha = 0.72f))
        Meta(m, if (bare) Color.White else fg.copy(alpha = 0.72f), Modifier)
        }
    }
    val side = if (visual) 3.dp else 11.dp
    // Of a voice message the size says little, and its length is only known once it is here.
    val size = if (isVoice(m.text)) "" else "${sizeLabel(m.size)} · "
    Box(
        Modifier.widthIn(max = 316.dp)
            .then(if (once) Modifier.padding(start = if (m.mine) 0.dp else TAIL, end = if (m.mine) TAIL else 0.dp).background(MaterialTheme.colorScheme.surfaceContainerHigh, shape) else if (bare) Modifier else if (m.mine) Modifier.background(skin.mine, shape) else Modifier.background(skin.theirs, shape))
            .clip(shape).then(touch)
            .then(if (once) Modifier else Modifier.padding(start = side + if (m.mine) 0.dp else TAIL, end = side + if (m.mine) TAIL else 0.dp, top = if (visual) 3.dp else 7.dp, bottom = if (visual) 3.dp else 6.dp)),
    ) {
        Stack(
            head = {
                if (c.group && !m.mine && first && !bare) Row(
                    Modifier.padding(start = if (once) 14.dp else if (visual) 9.dp else 0.dp, top = if (once) 6.dp else if (visual) 3.dp else 0.dp, bottom = if (once) 0.dp else 2.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(whoText(m.senderName), Modifier.weight(1f, fill = false), style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold, color = nameColor(m.senderName), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (m.senderDev) DevTag(Modifier.padding(start = 4.dp))
                }
                if (m.reply != null) Quote(quoted, if (m.mine) Color.White else MaterialTheme.colorScheme.primary, fg, Modifier.tap { quoted?.let { onJump(it.id) } })
            },
        ) {
            when {
                gone -> TextAndMeta(AnnotatedString(tr("Message deleted")), fg.copy(alpha = 0.75f), body.copy(fontStyle = FontStyle.Italic), meta)
                m.kind == MsgKind.TEXT && m.isBare -> Column(horizontalAlignment = Alignment.End) {
                    Text(m.text, fontSize = 52.sp, lineHeight = 62.sp)
                    BareMeta(m)
                }
                m.kind == MsgKind.TEXT -> {
                    val invite = remember(m.text) { m.text.trim().takeIf { it.startsWith("ghosting-join:") }?.let { inviteName(it) } }
                    if (invite != null) Invite(s, invite, m, fg, Modifier.tap(tr("Join"), {}), meta)
                    else {
                        val found = remember(m.text) { links(m.text) }
                        val ctx = LocalContext.current
                        var asking by remember { mutableStateOf<String?>(null) }
                        val open = { url: String -> if (s.ghost?.proxy() == TOR) asking = url else s.openLink(ctx, url) }
                        TextAndMeta(marked(m, found, if (m.mine) Color.White else MaterialTheme.colorScheme.primary), fg, body, meta, found, onHold, open)
                        asking?.let { url ->
                            Confirm(tr("Open without Tor?"), "$url\n\n" + tr("Your browser opens it, so the website sees your IP address."), tr("Open"), { asking = null }) { s.openLink(ctx, url) }
                        }
                    }
                }
                m.kind == MsgKind.CONTACT -> Contact(s, m, fg, { label, onClick -> Modifier.tap(label, onClick) }, meta)
                m.kind == MsgKind.POLL -> Poll(s, c, m, fg, body, { label, onClick -> Modifier.tap(label, onClick) }, meta)
                once -> Once(s, c, m) { label, onClick -> Modifier.tap(label, onClick) }
                m.fileState != FileView.READY -> FileLine(
                    if (isVoice(m.text)) tr("Voice message") else m.text, when {
                        m.fileState == FileView.LOST -> tr("No longer available")
                        !c.accepted -> size + tr("Not downloaded")
                        m.fileState == FileView.OFFERED -> size + tr("Tap to download")
                        else -> size + tr("Downloading…")
                    },
                    fg, if (m.fileState == FileView.OFFERED && c.accepted) Modifier.tap(tr("Tap to download")) { s.act { it.fetch(c.id, m.id) } } else Modifier, meta,
                ) {
                    if (m.fileState == FileView.WAITING && c.accepted) {
                        if (m.progress > 0u) CircularProgressIndicator({ m.progress.toFloat() / 100 }, Modifier.size(28.dp), color = fg, strokeWidth = 3.dp, trackColor = fg.copy(alpha = 0.2f))
                        else CircularProgressIndicator(Modifier.size(24.dp), color = fg, strokeWidth = 2.5.dp)
                    } else Icon(if (m.fileState == FileView.LOST) Icons.Outlined.Block else if (m.fileState == FileView.OFFERED) Icons.Outlined.Download else Icons.Outlined.Description, null, tint = fg)
                }
                isAudio(m.text) -> Audio(s, c.id, m, fg, meta)
                isSticker(m.text) || visual -> Visual(s, c.id, m, onSave) { label, onClick -> Modifier.tap(label, onClick) }
                else -> FileLine(m.text, sizeLabel(m.size), fg, Modifier.tap(tr("Save"), onSave), meta) { Icon(Icons.Outlined.Description, null, tint = fg) }
            }
        }
    }
}

/** Something to look at once or twice: a ring with the looks left, bright as long as it can be opened. */
@Composable
private fun Once(s: AppState, c: ChatView, m: MsgView, tap: @Composable (String, () -> Unit) -> Modifier) {
    val video = isVideo(m.text)
    val live = m.kind == MsgKind.ONCE && !m.mine && c.accepted
    val ready = live && m.fileState == FileView.READY
    val offered = live && m.fileState == FileView.OFFERED
    val name = tr(if (ready) { if (video) "View video" else "View photo" } else if (video) "Video" else "Photo")
    val note = when {
        m.kind == MsgKind.OPENED -> tr("Opened")
        m.fileState == FileView.LOST -> tr("No longer available")
        m.mine -> if (m.looked) tr("Opened once") else null
        ready -> if (m.looked) tr("One look left") else null
        !c.accepted -> tr("Not downloaded")
        offered -> sizeLabel(m.size)
        else -> if (m.progress > 0u) "${m.progress}%" else tr("Downloading…")
    }
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    val bright = ready || offered
    // As high as a line of text.
    Row(
        (if (ready) tap(name) { s.look(c.id, m) } else if (offered) tap(tr("Tap to download")) { s.act { it.fetch(c.id, m.id) } } else Modifier)
            .padding(start = 9.dp, end = 13.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LookRing(if (m.kind == MsgKind.OPENED) 0 else m.looks.toInt().coerceAtLeast(1), if (bright) ONCE else quiet, 25.dp)
        Text(name, Modifier.padding(start = 8.dp, end = 10.dp), color = if (bright) MaterialTheme.colorScheme.onSurface else quiet, style = messageStyle(s.textSize), fontWeight = if (bright) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1)
        if (offered) Icon(Icons.Outlined.Download, null, Modifier.size(14.dp), tint = quiet)
        if (note != null) Text("$note · ", Modifier.weight(1f, false), color = quiet, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Meta(m, quiet, Modifier, MaterialTheme.colorScheme.primary)
    }
}

/** In the browser, or in the app that is there for this website. */
private fun AppState.openLink(ctx: Context, url: String) {
    runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE)) }.onFailure { toast = tr("Nothing here can open this link") }
}

/** The text with its links and the people mentioned in it standing out, me most of all. */
private fun marked(m: MsgView, links: List<LinkView>, color: Color) = buildAnnotatedString {
    append(m.text)
    links.forEach { addStyle(SpanStyle(color, textDecoration = TextDecoration.Underline), it.start.toInt(), it.end.toInt()) }
    m.marks.forEach { addStyle(SpanStyle(color, fontWeight = FontWeight.SemiBold, background = if (it.me) color.copy(alpha = 0.2f) else Color.Unspecified), it.start.toInt(), it.end.toInt()) }
}

@Composable
private fun Invite(s: AppState, name: String, m: MsgView, fg: Color, modifier: Modifier, meta: @Composable () -> Unit) {
    var asking by remember { mutableStateOf(false) }
    Column(Modifier.widthIn(min = 200.dp)) {
        FileLine(name, tr("Invite to a group"), fg, modifier, {}) { Icon(Icons.Outlined.GroupAdd, null, tint = fg) }
        Row(verticalAlignment = Alignment.Bottom) {
            if (!m.mine) TextButton({ asking = true }) { Text(tr("Join"), color = fg, fontWeight = FontWeight.SemiBold) }
            Spacer(Modifier.weight(1f))
            meta()
        }
    }
    if (asking) JoinDialog(s, m.text.trim()) { asking = false }
}

/** Somebody to write to: straight to our chat, or first the question whether to add them. */
@Composable
private fun Contact(s: AppState, m: MsgView, fg: Color, tap: @Composable (String, () -> Unit) -> Modifier, meta: @Composable () -> Unit) {
    val id = m.contact ?: return
    var asking by remember { mutableStateOf(false) }
    val known = s.chats.any { it.id == id }
    val sub = tr(if (id == s.me) "You" else if (known) "Open chat" else "Add contact")
    val open = { if (known) s.screen = Screen.Conversation(id) else asking = true }
    FileLine(m.text, sub, fg, if (id == s.me) Modifier else tap(sub, open), meta) { Icon(Icons.Outlined.Person, null, tint = fg) }
    if (asking) AlertDialog(
        onDismissRequest = { asking = false },
        title = { Text(tr("Add %s?", m.text)) },
        text = { Text(tr("The name is what the sender calls them. Compare the ID if it matters: %s", shortId(id))) },
        confirmButton = { TextButton({ asking = false; s.act { s.screen = Screen.Conversation(it.addContact(id, m.text)) } }) { Text(tr("Add contact")) } },
        dismissButton = { TextButton({ asking = false }) { Text(tr("Cancel")) } },
    )
}

/** Pick an answer; the results show once I voted or it is closed. */
@Composable
private fun Poll(s: AppState, c: ChatView, m: MsgView, fg: Color, style: TextStyle, tap: @Composable (String?, () -> Unit) -> Modifier, meta: @Composable () -> Unit) {
    val p = m.poll ?: return
    val open = !p.closed && c.accepted && !c.left && !c.blocked
    val done = p.options.any { it.mine } || !open
    var chosen by remember { mutableStateOf(setOf<Int>()) }
    var who by remember { mutableStateOf(false) }
    fun vote(list: Set<Int>) = s.act { it.vote(c.id, m.id, list.sorted().map(Int::toByte).toByteArray()) }
    Column(Modifier.width(264.dp).padding(top = 2.dp), Arrangement.spacedBy(8.dp)) {
        Text(m.text, color = fg, style = style, fontWeight = FontWeight.SemiBold)
        Text(tr(if (p.closed) "Final results" else if (p.multi) "Poll · several answers" else "Poll"), color = fg.copy(alpha = 0.72f), style = MaterialTheme.typography.labelMedium)
        p.options.forEachIndexed { i, o ->
            if (done) {
                val part by animateFloatAsState(if (p.voters == 0u) 0f else o.votes.toFloat() / p.voters.toFloat(), tween(500), label = "votes")
                Column {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("${(part * 100).roundToInt()}%", Modifier.width(44.dp), color = fg, style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
                        Text(o.text, Modifier.weight(1f), color = fg, style = style)
                        if (o.mine) Icon(Icons.Outlined.Check, tr("Your vote"), Modifier.size(18.dp), tint = fg)
                    }
                    Box(Modifier.padding(start = 44.dp, top = 3.dp).fillMaxWidth().height(4.dp).background(fg.copy(alpha = 0.2f), CircleShape)) {
                        Box(Modifier.fillMaxWidth(part.coerceIn(0f, 1f)).fillMaxHeight().background(fg, CircleShape))
                    }
                }
            } else Row(
                tap(null) { if (p.multi) chosen = if (i in chosen) chosen - i else chosen + i else vote(setOf(i)) }.fillMaxWidth().semantics { selected = i in chosen }.padding(vertical = 7.dp),
                Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
            ) {
                val shape = if (p.multi) RoundedCornerShape(6.dp) else CircleShape
                Box(Modifier.size(22.dp).border(2.dp, fg.copy(alpha = 0.6f), shape).background(if (i in chosen) fg else Color.Transparent, shape), Alignment.Center) {
                    if (i in chosen) Icon(Icons.Outlined.Check, null, Modifier.size(16.dp), tint = if (m.mine) LocalSkin.current.mine else LocalSkin.current.theirs)
                }
                Text(o.text, Modifier.weight(1f), color = fg, style = style)
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                if (!done && p.multi) tr("Vote") else tr("%d voted", p.voters),
                tap(null) { if (!done && p.multi) { if (chosen.isNotEmpty()) vote(chosen) } else if (p.voters > 0u) who = true }.padding(vertical = 6.dp),
                color = if (!done && p.multi && chosen.isEmpty()) fg.copy(alpha = 0.5f) else fg, style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.weight(1f))
            meta()
        }
    }
    if (who) AlertDialog(
        onDismissRequest = { who = false },
        title = { Text(m.text) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
                p.options.forEach { o ->
                    Column {
                        Text("${o.text} · ${o.votes}", color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)
                        o.names.forEach { Text(whoText(it), style = MaterialTheme.typography.bodyLarge) }
                    }
                }
            }
        },
        confirmButton = { TextButton({ who = false }) { Text(tr("Close")) } },
    )
}

/** A look at a view-once photo; `note` says how many are left. Screenshots are always blocked here. */
@Composable
fun OnceViewer(photo: Bitmap, note: String, onClose: () -> Unit) = Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false, securePolicy = SecureFlagPolicy.SecureOn)) {
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        Image(photo.asImageBitmap(), tr("View-once photo"), Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
        Row(Modifier.fillMaxWidth().padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClose) { Icon(Icons.Outlined.Close, tr("Close"), tint = Color.White) }
            Text(note, color = Color.White, style = MaterialTheme.typography.labelLarge)
        }
    }
}

/** Name and quote above, the message below; the quote is as wide as the message, or the other way round. */
@Composable
private fun Stack(head: @Composable () -> Unit, body: @Composable () -> Unit) = Layout(listOf(head, { Box(propagateMinConstraints = true) { body() } })) { (above, below), con ->
    val least = (above.maxOfOrNull { it.maxIntrinsicWidth(con.maxHeight) } ?: 0).coerceAtMost(con.maxWidth)
    val main = below[0].measure(con.copy(minWidth = least, minHeight = 0))
    val heads = above.map { it.measure(Constraints(maxWidth = main.width, minWidth = if (it === above.last()) main.width else 0)) }
    layout(main.width, heads.sumOf { it.height } + main.height) {
        var y = 0
        heads.forEach { it.place(0, y); y += it.height }
        main.place(0, y)
    }
}

/** The time sits on the last line when there is room, otherwise below. */
@Composable
private fun TextAndMeta(
    text: AnnotatedString, color: Color, style: TextStyle, meta: @Composable () -> Unit,
    links: List<LinkView> = emptyList(), onHold: () -> Unit = {}, onOpen: (String) -> Unit = {},
) {
    val lines = remember { arrayOfNulls<TextLayoutResult>(1) }
    val (hold, open) = rememberUpdatedState(onHold) to rememberUpdatedState(onOpen)
    // Only a finger on a link is taken; everything else goes on to the bubble.
    val touch = if (links.isEmpty()) Modifier else Modifier.semantics {
        customActions = links.map { l -> CustomAccessibilityAction(tr("Open link") + " " + l.url) { open.value(l.url); true } }
    }.pointerInput(links) {
        awaitEachGesture {
            val down = awaitFirstDown()
            val link = lines[0]?.let { t ->
                val i = t.getOffsetForPosition(down.position)
                links.firstOrNull { l -> (i - 1..i).any { it in l.start.toInt() until l.end.toInt() && t.getBoundingBox(it).contains(down.position) } }
            } ?: return@awaitEachGesture
            down.consume()
            var held = true
            val up = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) { waitForUpOrCancellation().also { held = false } }
            if (held) {
                hold.value()
                waitForUpOrCancellation()?.consume()
            } else if (up != null) {
                up.consume()
                open.value(link.url)
            }
        }
    }
    Layout({ Text(text, touch, color = color, style = style, onTextLayout = { lines[0] = it }); meta() }) { (t, m), con ->
        val a = t.measure(con.copy(minWidth = 0, minHeight = 0))
        val b = m.measure(Constraints())
        val end = lines[0]?.let { it.getLineRight(it.lineCount - 1).roundToInt() } ?: a.width
        val need = end + 10.dp.roundToPx() + b.width
        val beside = need <= con.maxWidth
        val w = maxOf(a.width, if (beside) need else b.width, con.minWidth)
        val h = if (beside) a.height else a.height + b.height
        layout(w, h) {
            a.place(0, 0)
            b.place(w - b.width, h - b.height)
        }
    }
}

/** Timer, time, and how far my message got. */
@Composable
private fun Meta(m: MsgView, color: Color, modifier: Modifier, read: Color = Color(0xFF86F3FF)) = Row(modifier, verticalAlignment = Alignment.CenterVertically) {
    m.expires?.let {
        Icon(Icons.Outlined.Timer, null, Modifier.size(12.dp), tint = color)
        Text(" ${ttlText(maxOf(1UL, it - minOf(it, nowSecs())))}  ", style = MaterialTheme.typography.labelSmall, color = color)
    }
    Text(if (m.edited) tr("edited") + " " + clock(m.ts) else clock(m.ts), style = MaterialTheme.typography.labelSmall, color = color)
    if (m.mine && m.kind != MsgKind.DELETED) StateIcon(m.state, color, Modifier.padding(start = 3.dp).size(15.dp), read)
}

/** The time on top of a picture or the wallpaper. */
@Composable
private fun BareMeta(m: MsgView, modifier: Modifier = Modifier) = Meta(m, Color.White, modifier.background(Color(0x73202327), CircleShape).padding(horizontal = 8.dp, vertical = 2.dp))

@Composable
private fun FileLine(name: String, sub: String, fg: Color, modifier: Modifier, meta: @Composable () -> Unit, icon: @Composable () -> Unit) = Column(horizontalAlignment = Alignment.End) {
    Row(modifier.widthIn(min = 180.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(46.dp).background(fg.copy(alpha = 0.16f), CircleShape), Alignment.Center) { icon() }
        Column(Modifier.padding(start = 11.dp)) {
            Text(name, color = fg, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(sub, color = fg.copy(alpha = 0.72f), style = MaterialTheme.typography.labelMedium)
        }
    }
    meta()
}

/** Photo, GIF, sticker, or the first picture of a video. */
@Composable
private fun Visual(s: AppState, chat: String, m: MsgView, onSave: () -> Unit, tap: @Composable (String?, () -> Unit) -> Modifier) = Box(contentAlignment = Alignment.Center) {
    val scope = rememberCoroutineScope()
    val clip = Modifier.clip(RoundedCornerShape(15.dp))
    if (isGif(m.text)) {
        val gif by produceState<ByteArray?>(null, m.file) { value = bg { s.ghost!!.fileData(chat, m.id) }.getOrNull() }
        Box(clip.size(230.dp).background(Color.Black.copy(alpha = 0.1f))) {
            gif?.let { GifImage(it, Modifier.fillMaxSize()) }
            Box(tap(tr("Save"), onSave).fillMaxSize())
        }
    } else {
        val film = isVideo(m.text)
        val img by produceState(s.pictures[m.file], m.file) {
            if (value == null) value = bg { if (film) videoStill(s.ghost!!.openFile(chat, m.id)) else decodeImage(s.ghost!!.fileData(chat, m.id)) }.getOrNull()?.also { s.pictures.put(m.file, it) }
        }
        var viewing by remember { mutableStateOf(false) }
        var video by remember { mutableStateOf<FileReader?>(null) }
        video?.let { VideoDialog(it, onSave) { video = null } }
        img?.takeIf { viewing }?.let { PhotoViewer(it, onSave) { viewing = false } }
        val sticker = isSticker(m.text)
        val open = tap(if (film) tr("Play") else null) {
            if (film) {
                s.sound.stop()
                scope.launch { bg { s.ghost!!.openFile(chat, m.id) }.onSuccess { video = it }.onFailure { s.toast = errorText(it) } }
            } else viewing = !sticker
        }
        img?.let { b ->
            val most = if (sticker) 168f else 296f
            // Small pictures grow to a size that is easy to see; tall ones stop at 340.
            val k = minOf(most / b.width, 340f / b.height)
            Image(b.asImageBitmap(), if (film) tr("Video") else tr("Photo"), clip.then(open).size((b.width * k).dp, (b.height * k).dp), contentScale = ContentScale.Crop)
        } ?: Box(clip.then(open).size(if (sticker) 168.dp else 230.dp).background(Color.Black.copy(alpha = 0.12f)))
        if (film) Box(Modifier.size(54.dp).background(Color(0x99111214), CircleShape), Alignment.Center) { Icon(Icons.Filled.PlayArrow, null, Modifier.size(32.dp), tint = Color.White) }
        if (film) Text(
            sizeLabel(m.size), Modifier.align(Alignment.TopStart).padding(7.dp).background(Color(0x73202327), CircleShape).padding(horizontal = 8.dp, vertical = 2.dp),
            color = Color.White, style = MaterialTheme.typography.labelSmall,
        )
    }
    BareMeta(m, Modifier.align(Alignment.BottomEnd).padding(6.dp))
}

/** Pinch or double-tap to look closer. */
@Composable
private fun PhotoViewer(photo: Bitmap, onSave: () -> Unit, onClose: () -> Unit) = Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false)) {
    var zoom by remember { mutableFloatStateOf(1f) }
    var pan by remember { mutableStateOf(Offset.Zero) }
    val shown by animateFloatAsState(zoom, label = "zoom")
    val move = rememberTransformableState { z, p, _ ->
        zoom = (zoom * z).coerceIn(1f, 6f)
        pan = if (zoom == 1f) Offset.Zero else pan + p
    }
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        Image(
            photo.asImageBitmap(), tr("Photo"),
            Modifier.fillMaxSize().transformable(move)
                .pointerInput(Unit) { detectTapGestures(onDoubleTap = { zoom = if (zoom > 1f) 1f else 2.5f; pan = Offset.Zero }) }
                .graphicsLayer { scaleX = shown; scaleY = shown; translationX = pan.x; translationY = pan.y },
            contentScale = ContentScale.Fit,
        )
        Row(Modifier.fillMaxWidth().padding(8.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            IconButton(onClose) { Icon(Icons.Outlined.Close, tr("Close"), tint = Color.White) }
            IconButton(onSave) { Icon(Icons.Outlined.Download, tr("Save"), tint = Color.White) }
        }
    }
}

/** The message being answered, inside the answer. */
@Composable
private fun Quote(m: MsgView?, accent: Color, fg: Color, modifier: Modifier) = Row(
    Modifier.padding(top = 2.dp, bottom = 5.dp).clip(RoundedCornerShape(8.dp)).background(accent.copy(alpha = 0.14f)).then(modifier).height(IntrinsicSize.Min),
) {
    Box(Modifier.width(3.dp).fillMaxHeight().background(accent))
    Column(Modifier.padding(horizontal = 9.dp, vertical = 5.dp)) {
        Text(m?.let { whoText(it.senderName) } ?: tr("Message"), color = accent, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(
            m?.let { kindLabel(it.kind, it.text).second.replace('\n', ' ') } ?: tr("No longer available"),
            color = fg.copy(alpha = 0.85f), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Play button, progress and time. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Audio(s: AppState, chat: String, m: MsgView, fg: Color, meta: @Composable () -> Unit) = Column(Modifier.width(250.dp)) {
    val scope = rememberCoroutineScope()
    val on = s.sound.id == m.id
    val playing = on && s.sound.playing
    val length = if (!isVoice(m.text)) null else produceState(s.lengths[m.id], m.id) {
        if (value == null) value = (bg { s.ghost?.voiceMillis(chat, m.id)?.toInt() }.getOrNull() ?: 0).also { s.lengths[m.id] = it }
    }.value.let { if (it == null) "" else if (it > 0) playTime(it) else null }
    LaunchedEffect(playing) { while (playing && s.sound.id == m.id) { s.sound.tick(); delay(40) } }
    Row(verticalAlignment = Alignment.CenterVertically) {
        FilledIconButton({
            if (on) s.sound.toggle()
            else scope.launch {
                bg { s.sound.prepare(s.ghost!!.openFile(chat, m.id)) }.onSuccess { s.sound.play(m.id, it) }.onFailure { s.toast = tr("Can't play this file") }
            }
        }, Modifier.size(46.dp), colors = IconButtonDefaults.filledIconButtonColors(containerColor = fg.copy(alpha = 0.18f), contentColor = fg)) {
            AnimatedContent(playing, transitionSpec = { scaleIn(initialScale = 0.5f) + fadeIn() togetherWith scaleOut(targetScale = 0.5f) + fadeOut() }, label = "play") {
                Icon(if (it) Icons.Filled.Pause else Icons.Filled.PlayArrow, tr(if (it) "Pause" else "Play"), Modifier.size(28.dp))
            }
        }
        Column(Modifier.padding(start = 10.dp)) {
            if (!isVoice(m.text)) Text(m.text, color = fg, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val part = if (on && s.sound.total > 0) s.sound.at / s.sound.total.toFloat() else 0f
            val bar = remember { SliderState(part) }
            SideEffect { bar.value = part }
            Slider(
                bar, s.sound::seek, modifier = Modifier.height(24.dp), enabled = on,
                thumb = { Box(Modifier.size(13.dp).background(fg, CircleShape)) },
                track = { st ->
                    Box(Modifier.fillMaxWidth().height(3.dp).background(fg.copy(alpha = 0.3f), CircleShape)) {
                        Box(Modifier.fillMaxWidth(st.value.coerceIn(0f, 1f)).height(3.dp).background(fg, CircleShape))
                    }
                },
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(if (on) "${playTime(s.sound.at)} / ${playTime(s.sound.total)}" else length ?: sizeLabel(m.size), Modifier.weight(1f), color = fg.copy(alpha = 0.72f), style = MaterialTheme.typography.labelSmall)
                meta()
            }
        }
    }
}

/** The held message comes forward: reactions above it, what can be done below. */
@Composable
fun HoldMenu(
    s: AppState, c: ChatView, h: Held, live: Boolean,
    onClose: () -> Unit, onMore: () -> Unit, onReply: () -> Unit, onEdit: () -> Unit, onForward: () -> Unit, onSave: () -> Unit, onDelete: () -> Unit,
) {
    val m = h.m
    val t = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    var leaving by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { t.animateTo(1f, spring(0.78f, Spring.StiffnessMediumLow)) }
    fun close(then: () -> Unit = {}) {
        if (leaving) return
        leaving = true
        scope.launch {
            t.animateTo(0f, tween(130))
            onClose()
            then()
        }
    }
    BackHandler { close() }
    val density = LocalDensity.current
    val top = WindowInsets.safeDrawing.getTop(density)
    val bottom = WindowInsets.safeDrawing.getBottom(density)
    val grow = Modifier.graphicsLayer {
        alpha = t.value.coerceIn(0f, 1f)
        scaleX = 0.6f + 0.4f * t.value
        scaleY = scaleX
        transformOrigin = TransformOrigin(if (m.mine) 1f else 0f, 0.5f)
    }
    Layout(
        {
            Surface(grow, shape = CircleShape, color = MaterialTheme.colorScheme.surfaceContainerHigh, shadowElevation = 8.dp) {
                if (live) Row(Modifier.padding(horizontal = 6.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically) {
                    REACTIONS.forEachIndexed { i, e ->
                        val k = remember { Animatable(0f) }
                        LaunchedEffect(Unit) { delay(28L * i); k.animateTo(1f, spring(0.45f, Spring.StiffnessMedium)) }
                        val mine = m.reactions.any { it.mine && it.emoji == e }
                        Box(
                            Modifier.size(41.dp).clip(CircleShape).background(if (mine) MaterialTheme.colorScheme.primary.copy(alpha = 0.3f) else Color.Transparent)
                                .clickable { close { s.act { it.react(c.id, m.id, e) } } },
                            Alignment.Center,
                        ) { Text(e, Modifier.graphicsLayer { scaleX = k.value; scaleY = k.value }, fontSize = 26.sp) }
                    }
                    IconButton({ close(onMore) }, Modifier.size(38.dp)) { Icon(Icons.Outlined.Add, tr("More"), tint = MaterialTheme.colorScheme.onSurfaceVariant) }
                }
            }
            Box { Bubble(s, c, m, true, true, null, {}, {}, Modifier, {}) }
            Surface(grow, shape = RoundedCornerShape(18.dp), color = MaterialTheme.colorScheme.surfaceContainerHigh, shadowElevation = 8.dp) {
                Column(Modifier.width(220.dp).padding(vertical = 6.dp)) {
                    if (live) HoldItem(Icons.AutoMirrored.Outlined.Reply, tr("Reply")) { close(onReply) }
                    if (live && m.mine && m.kind == MsgKind.TEXT) HoldItem(Icons.Outlined.Edit, tr("Edit")) { close(onEdit) }
                    val pinned = m.id in c.pins
                    if (live && (pinned || m.canPin)) HoldItem(Icons.Outlined.PushPin, tr(if (pinned) "Unpin" else "Pin for everyone")) { close { s.act { it.pin(c.id, m.id, !pinned) } } }
                    if (m.kind == MsgKind.TEXT || m.kind == MsgKind.CONTACT || m.kind == MsgKind.POLL || (m.kind == MsgKind.FILE && m.fileState == FileView.READY)) HoldItem(Icons.AutoMirrored.Outlined.Forward, tr("Forward")) { close(onForward) }
                    if (m.kind == MsgKind.TEXT) HoldItem(Icons.Outlined.ContentCopy, tr("Copy")) { close { s.copy(m.text) } }
                    if (m.kind == MsgKind.TEXT) links(m.text).firstOrNull()?.let { l -> HoldItem(Icons.Outlined.Link, tr("Copy link")) { close { s.copy(l.url) } } }
                    if (m.kind == MsgKind.FILE && m.fileState == FileView.READY) HoldItem(Icons.Outlined.Download, tr("Save")) { close(onSave) }
                    m.poll?.takeIf { live && !it.closed }?.let { p ->
                        if (p.options.any { it.mine }) HoldItem(Icons.AutoMirrored.Outlined.Undo, tr("Take back my vote")) { close { s.act { it.vote(c.id, m.id, ByteArray(0)) } } }
                        if (m.mine) HoldItem(Icons.Outlined.Lock, tr("Close poll")) { close { s.act { it.closePoll(c.id, m.id) } } }
                    }
                    HoldItem(Icons.Outlined.Delete, tr("Delete"), MaterialTheme.colorScheme.error) { close(onDelete) }
                }
            }
        },
        Modifier.fillMaxSize().drawBehind { drawRect(Color.Black.copy(alpha = 0.5f * t.value.coerceIn(0f, 1f))) }
            .clickable(remember { MutableInteractionSource() }, null, onClickLabel = tr("Close")) { close() },
    ) { (r, b, u), con ->
        val gap = 8.dp.roundToPx()
        val bar = r.measure(Constraints(maxWidth = con.maxWidth))
        val bubble = b.measure(Constraints(maxWidth = h.at.width.roundToInt().coerceAtLeast(1)))
        val menu = u.measure(Constraints())
        val high = top + gap + bar.height + gap
        val low = con.maxHeight - bottom - gap - menu.height - gap - bubble.height
        val from = h.at.top.roundToInt()
        val y = if (low < high) high else from.coerceIn(high, low)
        fun x(w: Int) = (if (m.mine) h.at.right.roundToInt() - w else h.at.left.roundToInt()).coerceIn(gap, maxOf(gap, con.maxWidth - w - gap))
        layout(con.maxWidth, con.maxHeight) {
            // Read here, so the moving only places again.
            bubble.place(if (m.mine) h.at.right.roundToInt() - bubble.width else h.at.left.roundToInt(), from + ((y - from) * t.value).roundToInt())
            bar.place(x(bar.width), y - gap - bar.height)
            menu.place(x(menu.width), minOf(y + bubble.height + gap, con.maxHeight - bottom - gap - menu.height))
        }
    }
}

@Composable
private fun HoldItem(icon: ImageVector, label: String, color: Color = MaterialTheme.colorScheme.onSurface, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = 13.dp), verticalAlignment = Alignment.CenterVertically,
) {
    Icon(icon, null, Modifier.size(22.dp), tint = color)
    Text(label, Modifier.padding(start = 16.dp), color = color, style = MaterialTheme.typography.bodyLarge)
}
