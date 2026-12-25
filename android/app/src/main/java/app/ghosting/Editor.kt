package app.ghosting

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.fonts.Font
import android.os.Build
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateRotation
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Undo
import androidx.compose.material.icons.filled.BorderColor
import androidx.compose.material.icons.filled.Brush
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.EmojiEmotions
import androidx.compose.material.icons.filled.FormatBold
import androidx.compose.material.icons.filled.FormatColorFill
import androidx.compose.material.icons.filled.HorizontalRule
import androidx.compose.material.icons.filled.TextFields
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.content.res.ResourcesCompat
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.sin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Everything on a photo is measured as if it were this wide, so it looks the same on the screen and in the real pixels. */
private const val WIDE = 1000f

private enum class Tool(val label: String) { PEN("Pen"), MARKER("Marker"), LINE("Straight line") }

/** All of these are on the phone already, or in the app. */
private enum class Face(val label: String, private val family: String?) {
    ROUNDED("Rounded", null), CLEAN("Clean", "sans-serif"), SERIF("Classic", "serif"), TYPE("Typewriter", "monospace"), HAND("Handwriting", "cursive");

    fun typeface(ctx: Context, bold: Boolean): Typeface {
        val base = when {
            family != null -> Typeface.create(family, Typeface.NORMAL)
            // Our Mitr has only Thai letters: a soft face of the phone's own for the rest, or English would look like CLEAN.
            Build.VERSION.SDK_INT >= 29 -> Typeface.CustomFallbackBuilder(android.graphics.fonts.FontFamily.Builder(Font.Builder(ctx.resources, R.font.mitr_regular).build()).build()).setSystemFallback("casual").build()
            else -> ResourcesCompat.getFont(ctx, R.font.mitr_regular)
        }
        return Typeface.create(base, if (bold) Typeface.BOLD else Typeface.NORMAL)
    }
}

private val INKS = listOf(0xFFFFFFFF, 0xFF000000, 0xFFE5484D, 0xFFFF8A1F, 0xFFFFD54A, 0xFF35B76A, 0xFF29B6D8, 0xFF2C6BED, 0xFF8E5BD9, 0xFFEB5FA4).map { Color(it) }

/** Something on top of the photo. */
private sealed interface Mark { fun draw(c: Canvas) }

private class Line(val tool: Tool, color: Color, width: Float, first: Offset) : Mark {
    val points = mutableStateListOf(first)
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        this.color = (if (tool == Tool.MARKER) color.copy(alpha = 0.45f) else color).toArgb()
        strokeWidth = if (tool == Tool.MARKER) width * 3 else width
    }

    fun to(p: Offset) { if (tool == Tool.LINE && points.size > 1) points[1] = p else points.add(p) }

    override fun draw(c: Canvas) {
        val path = Path()
        path.moveTo(points[0].x, points[0].y)
        // Through the middle between two points, so corners turn into curves.
        for (i in 1 until points.size) ((points[i - 1] + points[i]) / 2f).let { path.quadTo(points[i - 1].x, points[i - 1].y, it.x, it.y) }
        points.last().let { path.lineTo(it.x, it.y + if (points.size == 1) 0.1f else 0f) }
        c.drawPath(path, paint)
    }
}

/** Words or a sticker that can be moved, turned and resized. */
private class Piece(var at: Offset) : Mark {
    private var moved by mutableIntStateOf(0)
    var turn = 0f
        private set
    var zoom = 1f
        private set
    var sticker: Bitmap? = null
    var text by mutableStateOf("")
    var face by mutableStateOf(Face.ROUNDED)
    var type by mutableStateOf<Typeface?>(null)
    var bold by mutableStateOf(false)
    var filled by mutableStateOf(false)
    var color by mutableStateOf(Color.White)
    var size by mutableFloatStateOf(80f)

    private val lines by derivedStateOf {
        val p = TextPaint(Paint.ANTI_ALIAS_FLAG)
        p.textSize = size
        p.typeface = type
        p.color = (if (!filled) color else if (color.luminance() > 0.5f) Color.Black else Color.White).toArgb()
        if (!filled) p.setShadowLayer(size / 14, 0f, size / 30, 0x73000000)
        val width = ceil(Layout.getDesiredWidth(text, p)).toInt().coerceIn(1, (WIDE * 0.9f).toInt())
        StaticLayout.Builder.obtain(text, 0, text.length, p, width).setAlignment(Layout.Alignment.ALIGN_CENTER).setIncludePad(true).build()
    }
    private val edge get() = if (sticker != null) 0f else size * 0.3f
    private val width get() = sticker?.let { 300f } ?: (lines.width + 2 * edge)
    private val height get() = sticker?.let { 300f * it.height / it.width } ?: (lines.height + edge)

    fun change(pan: Offset, by: Float, degrees: Float, area: Offset) {
        at = (at + pan).let { Offset(it.x.coerceIn(0f, area.x), it.y.coerceIn(0f, area.y)) }
        zoom = (zoom * by).coerceIn(0.2f, 6f)
        turn += degrees
        moved++
    }

    fun hit(p: Offset): Boolean {
        val d = p - at
        val a = Math.toRadians(-turn.toDouble())
        val x = (d.x * cos(a) - d.y * sin(a)).toFloat()
        val y = (d.x * sin(a) + d.y * cos(a)).toFloat()
        return abs(x) <= width * zoom / 2 + 30 && abs(y) <= height * zoom / 2 + 30 // a finger is wide
    }

    override fun draw(c: Canvas) {
        moved
        c.save()
        c.translate(at.x, at.y)
        c.rotate(turn)
        c.scale(zoom, zoom)
        c.translate(-width / 2, -height / 2)
        val s = sticker
        if (s != null) c.drawBitmap(s, null, RectF(0f, 0f, width, height), Paint(Paint.FILTER_BITMAP_FLAG))
        else {
            if (filled) c.drawRoundRect(0f, 0f, width, height, size * 0.35f, size * 0.35f, Paint(Paint.ANTI_ALIAS_FLAG).also { it.color = color.toArgb() })
            c.translate(edge, edge / 2)
            lines.draw(c)
        }
        c.restore()
    }
}

/** The photo with everything on it, in its own pixels. */
private fun Bitmap.with(marks: List<Mark>): Bitmap {
    if (marks.isEmpty()) return this
    val out = copy(Bitmap.Config.ARGB_8888, true)
    val c = Canvas(out)
    c.scale(width / WIDE, width / WIDE)
    marks.forEach { it.draw(c) }
    return out
}

/** Write, draw and stick things on a photo, choose how often it can be looked at, send. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PhotoEditor(photo: Bitmap, onBack: () -> Unit, onSend: (PickedFile, Int) -> Unit, once: Boolean) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val marks = remember { mutableStateListOf<Mark>() }
    val area = Offset(WIDE, WIDE * photo.height / photo.width)
    var tool by remember { mutableStateOf<Tool?>(null) }
    var ink by remember { mutableStateOf(INKS[2]) }
    var width by remember { mutableFloatStateOf(10f) }
    var writing by remember { mutableStateOf<Piece?>(null) }
    var stickers by remember { mutableStateOf(false) }
    var dragging by remember { mutableStateOf(false) }
    var trash by remember { mutableStateOf(false) }
    var looks by remember { mutableIntStateOf(0) }
    var leaving by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var shown by remember { mutableIntStateOf(1) } // pixels across
    fun leave() { if (marks.isEmpty()) onBack() else leaving = true }
    BackHandler { if (writing != null) writing = null else if (tool != null) tool = null else leave() }
    fun stick(b: Bitmap) { stickers = false; marks.add(Piece(area / 2f).apply { sticker = b }) }

    Box(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Box(Modifier.fillMaxSize().padding(top = 70.dp, bottom = 92.dp), Alignment.Center) {
            Box(
                Modifier.aspectRatio(photo.width.toFloat() / photo.height).clip(RoundedCornerShape(18.dp)).onSizeChanged { shown = it.width.coerceAtLeast(1) }
                    .pointerInput(Unit) {
                        awaitEachGesture {
                            val first = awaitFirstDown()
                            val unit = WIDE / size.width
                            val pen = tool
                            if (pen != null) {
                                val line = Line(pen, ink, width, first.position * unit)
                                marks.add(line)
                                do {
                                    val c = awaitPointerEvent().changes.firstOrNull { it.id == first.id } ?: break
                                    c.historical.forEach { line.to(it.position * unit) }
                                    line.to(c.position * unit)
                                    c.consume()
                                } while (c.pressed)
                                return@awaitEachGesture
                            }
                            fun under(p: Offset) = marks.asReversed().firstOrNull { it is Piece && it.hit(p * unit) } as Piece?
                            var piece = under(first.position)
                            var way = Offset.Zero
                            var last = first.position
                            var moved = false
                            do {
                                val e = awaitPointerEvent()
                                if (e.changes.count { it.pressed } > 1) { if (piece == null) piece = under(e.calculateCentroid()); moved = true }
                                val pan = e.calculatePan()
                                way += pan
                                if (way.getDistance() > viewConfiguration.touchSlop) moved = true
                                e.changes.firstOrNull { it.pressed }?.let { last = it.position }
                                if (piece != null && moved) {
                                    dragging = true
                                    piece.change(pan * unit, e.calculateZoom(), e.calculateRotation(), area)
                                    trash = last.y > size.height - 84.dp.toPx() && abs(last.x - size.width / 2) < 56.dp.toPx()
                                }
                                e.changes.forEach { it.consume() }
                            } while (e.changes.any { it.pressed })
                            if (piece != null && trash) marks.remove(piece)
                            else if (piece != null && !moved && piece.sticker == null) writing = piece
                            dragging = false
                            trash = false
                        }
                    },
            ) {
                Image(photo.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
                Box(
                    Modifier.matchParentSize().drawBehind {
                        drawIntoCanvas {
                            val c = it.nativeCanvas
                            c.save()
                            c.scale(size.width / WIDE, size.width / WIDE)
                            marks.forEach { m -> if (m !== writing) m.draw(c) }
                            c.restore()
                        }
                    },
                )
                androidx.compose.animation.AnimatedVisibility(dragging, Modifier.align(Alignment.BottomCenter), fadeIn() + scaleIn(), fadeOut() + scaleOut()) {
                    val k by animateFloatAsState(if (trash) 1.35f else 1f, spring(0.5f, Spring.StiffnessMedium), label = "trash")
                    val back by animateColorAsState(if (trash) Color(0xFFE5484D) else Color.Black.copy(alpha = 0.5f), label = "trash")
                    Box(Modifier.padding(16.dp).size(52.dp).graphicsLayer { scaleX = k; scaleY = k }.background(back, CircleShape), Alignment.Center) { Icon(Icons.Filled.Delete, tr("Delete"), tint = Color.White) }
                }
            }
        }
        if (writing == null) Row(Modifier.fillMaxWidth().padding(12.dp), Arrangement.SpaceBetween) {
            GlassButton(Icons.Filled.Close, tr("Retake"), onClick = ::leave)
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                AnimatedVisibility(marks.isNotEmpty(), enter = fadeIn() + scaleIn(), exit = fadeOut() + scaleOut()) { GlassButton(Icons.AutoMirrored.Filled.Undo, tr("Undo")) { marks.removeAt(marks.lastIndex) } }
                GlassButton(Icons.Filled.TextFields, tr("Text")) { tool = null; writing = Piece(area / 2f) }
                GlassButton(Icons.Filled.EmojiEmotions, tr("Stickers")) { tool = null; stickers = true }
                GlassButton(Icons.Filled.Brush, tr("Draw"), on = tool != null) { tool = if (tool == null) Tool.PEN else null }
            }
        }
        if (writing == null) AnimatedContent(
            tool != null, Modifier.align(Alignment.BottomCenter).fillMaxWidth(), label = "bar",
            transitionSpec = { slideInVertically { it / 2 } + fadeIn() togetherWith slideOutVertically { it / 2 } + fadeOut() },
        ) { drawing ->
            if (drawing) Column(Modifier.background(Color.Black.copy(alpha = 0.72f)).padding(vertical = 10.dp), Arrangement.spacedBy(6.dp)) {
                Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    listOf(Tool.PEN to Icons.Filled.Brush, Tool.MARKER to Icons.Filled.BorderColor, Tool.LINE to Icons.Filled.HorizontalRule).forEach { (t, i) -> GlassButton(i, tr(t.label), on = tool == t) { tool = t } }
                    Sizer(width, 3f..40f, ink, Modifier.weight(1f)) { width = it }
                }
                Inks(ink) { ink = it }
            } else Row(Modifier.fillMaxWidth().padding(20.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                if (once) LooksButton(looks) { looks = it } else Spacer(Modifier)
                SendButton(busy) {
                    busy = true
                    scope.launch {
                        bg { PickedFile(photoName("jpg"), photo.with(marks).encode()) }.onSuccess { onSend(it, looks) }
                        busy = false
                    }
                }
            }
        }
        androidx.compose.animation.AnimatedVisibility(writing != null, enter = fadeIn(), exit = fadeOut()) {
            var last by remember { mutableStateOf<Piece?>(null) }
            writing?.let { last = it }
            last?.let { p ->
                Writer(ctx, p, shown / WIDE) {
                    if (p.text.isBlank()) marks.remove(p) else if (p !in marks) marks.add(p)
                    writing = null
                }
            }
        }
    }
    if (stickers) ModalBottomSheet({ stickers = false }, sheetGesturesEnabled = false) { // dragging belongs to the emoji list
        StickerSheet(::stick)
    }
    if (leaving) Confirm(tr("Discard changes?"), null, tr("Discard"), { leaving = false }, onBack)
}

@Composable
private fun Inks(now: Color, onPick: (Color) -> Unit) = Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp, vertical = 4.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    INKS.forEachIndexed { i, c ->
        val k by animateFloatAsState(if (c == now) 1.18f else 0.86f, spring(0.5f, Spring.StiffnessMedium), label = "ink")
        Box(
            Modifier.size(34.dp).graphicsLayer { scaleX = k; scaleY = k }.border(2.5.dp, Color.White, CircleShape).padding(2.dp).background(c, CircleShape).clip(CircleShape)
                .semantics { contentDescription = tr("Color") + " ${i + 1}"; selected = c == now }.clickable { onPick(c) },
        )
    }
}

/** How thick or how big. */
@Composable
private fun Sizer(value: Float, range: ClosedFloatingPointRange<Float>, color: Color, modifier: Modifier, onChange: (Float) -> Unit) = Slider(
    value, onChange, modifier.semantics { contentDescription = tr("Size") }, valueRange = range,
    colors = SliderDefaults.colors(thumbColor = if (color == Color.Black) Color.White else color, activeTrackColor = if (color == Color.Black) Color.White else color, inactiveTrackColor = Color.White.copy(alpha = 0.25f)),
)

/** Typing on the photo, in the final font, size and colour. `scale`: screen pixels per unit. */
@Composable
private fun Writer(ctx: Context, p: Piece, scale: Float, onDone: () -> Unit) {
    val focus = remember { FocusRequester() }
    var text by remember(p) { mutableStateOf(TextFieldValue(p.text, TextRange(p.text.length))) }
    LaunchedEffect(p.face, p.bold) { p.type = p.face.typeface(ctx, p.bold) }
    LaunchedEffect(p) { delay(60); runCatching { focus.requestFocus() } }
    val ink = if (!p.filled) p.color else if (p.color.luminance() > 0.5f) Color.Black else Color.White
    Column(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.66f)).imePadding()) {
        Row(Modifier.fillMaxWidth().padding(12.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            GlassButton(Icons.Filled.FormatBold, tr("Bold"), on = p.bold) { p.bold = !p.bold }
            GlassButton(Icons.Filled.FormatColorFill, tr("Background"), on = p.filled) { p.filled = !p.filled }
            Sizer(p.size, 36f..220f, Color.White, Modifier.weight(1f)) { p.size = it }
            TextButton(onDone) { Text(tr("Done"), color = Color.White, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold) }
        }
        Box(Modifier.weight(1f).fillMaxWidth().clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null, onClick = onDone).verticalScroll(rememberScrollState()), Alignment.Center) {
            BasicTextField(
                text, { text = it.copy(text = it.text.take(200)); p.text = text.text },
                Modifier.padding(16.dp).focusRequester(focus).width(IntrinsicSize.Max).then(if (p.filled) Modifier.background(p.color, RoundedCornerShape(14.dp)) else Modifier).padding(12.dp, 6.dp),
                textStyle = TextStyle(ink, with(LocalDensity.current) { (p.size * scale).toSp() }, fontFamily = p.type?.let { FontFamily(it) }, textAlign = TextAlign.Center),
                cursorBrush = SolidColor(if (p.filled) ink else Color.White),
            )
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp), Arrangement.spacedBy(8.dp)) {
            Face.entries.forEach { f ->
                val on = f == p.face
                val back by animateColorAsState(if (on) Color.White else Color.White.copy(alpha = 0.16f), label = "font")
                Box(Modifier.height(38.dp).clip(CircleShape).background(back).semantics { selected = on }.clickable { p.face = f }.padding(horizontal = 16.dp), Alignment.Center) {
                    Text(tr(f.label), color = if (on) Color.Black else Color.White, fontFamily = remember(f) { FontFamily(f.typeface(ctx, false)) })
                }
            }
        }
        Inks(p.color) { p.color = it }
    }
}

/** Our own ghosts, or any emoji. */
@Composable
private fun StickerSheet(onPick: (Bitmap) -> Unit) {
    var tab by remember { mutableIntStateOf(0) }
    Column(Modifier.fillMaxWidth().height(420.dp)) {
        PrimaryTabRow(tab) { listOf("Stickers", "Emoji").forEachIndexed { i, t -> Tab(tab == i, { tab = i }, text = { Text(tr(t)) }) } }
        if (tab == 0) {
            val previews = remember { STICKERS.associateWith { stickerBitmap(it).asImageBitmap() } }
            LazyVerticalGrid(GridCells.Fixed(3), Modifier.fillMaxSize().padding(8.dp)) {
                items(STICKERS) { mood -> Image(previews.getValue(mood), mood, Modifier.aspectRatio(1f).padding(8.dp).clickable { onPick(stickerBitmap(mood)) }) }
            }
        } else Emojis { onPick(emojiBitmap(it)) }
    }
}

private fun emojiBitmap(emoji: String): Bitmap {
    val p = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 440f }
    val w = ceil(p.measureText(emoji)).toInt().coerceIn(1, 1600)
    val m = p.fontMetricsInt
    return Bitmap.createBitmap(w, m.descent - m.ascent, Bitmap.Config.ARGB_8888).also { Canvas(it).drawText(emoji, 0f, -m.ascent.toFloat(), p) }
}
