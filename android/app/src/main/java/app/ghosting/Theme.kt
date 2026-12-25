package app.ghosting

import android.graphics.Bitmap
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.BlurOn
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** Little drawings behind the messages. */
enum class Pattern(val label: String, val icons: List<ImageVector>) {
    NONE("None", emptyList()),
    GHOSTING("Ghosting", Icons.Outlined.run { listOf(Lock, EmojiEmotions, StarOutline, ChatBubbleOutline, Key, FavoriteBorder, Pets, Cloud, MusicNote, RocketLaunch, LocalCafe, Bedtime, PhotoCamera) }),
    NATURE("Nature", Icons.Outlined.run { listOf(Eco, Park, LocalFlorist, WbSunny, WaterDrop, Forest, Spa, Grass, Cloud) }),
    SPACE("Space", Icons.Outlined.run { listOf(RocketLaunch, Bedtime, StarOutline, Public, AutoAwesome, SatelliteAlt, NightsStay, Flare) }),
    LOVE("Love", Icons.Outlined.run { listOf(FavoriteBorder, Cake, CardGiftcard, LocalFlorist, EmojiEmotions, VolunteerActivism, Celebration) }),
    FOOD("Food", Icons.Outlined.run { listOf(LocalCafe, LocalPizza, Icecream, Fastfood, RamenDining, Cookie, BakeryDining, LunchDining) }),
    TRAVEL("Travel", Icons.Outlined.run { listOf(Flight, Luggage, Map, Train, PhotoCamera, Explore, Hiking, DirectionsBike, Terrain) }),
    SEA("Sea", Icons.Outlined.run { listOf(Sailing, BeachAccess, WaterDrop, Anchor, Surfing, SetMeal, WbSunny, Pool) }),
    MUSIC("Music", Icons.Outlined.run { listOf(MusicNote, Headphones, Piano, Mic, Album, GraphicEq, Radio) }),
    GAMES("Games", Icons.Outlined.run { listOf(SportsEsports, Extension, Casino, SportsSoccer, EmojiEvents, SmartToy, VideogameAsset, SportsBasketball) }),
    ANIMALS("Animals", Icons.Outlined.run { listOf(Pets, CrueltyFree, FlutterDash, BugReport, EmojiNature, SetMeal) }),
    SCHOOL("School", Icons.Outlined.run { listOf(Science, Calculate, MenuBook, Edit, Lightbulb, School, Biotech, Psychology) }),
}

/** Ready-made looks: the background and my bubbles, by day and by night. The computer has the same ones. */
/** The two of the logo: grey is dark by day, and light by night. */
private const val CHARCOAL = 0x2B2F35L
private const val GHOST = 0xD2D4D6L

enum class Preset(val label: String, val back: Long, val night: Long, val mine: Long, val mineNight: Long, val pattern: Pattern) {
    CLASSIC("Classic", 0xE2E4E7, 0x0E0F11, CHARCOAL, 0x4A4F56, Pattern.GHOSTING),
    MINT("Mint", 0xD2EBDD, 0x11201A, 0x1C7C50, 0x27664A, Pattern.NATURE),
    LAVENDER("Lavender", 0xE3DCF6, 0x1B1828, 0x6A4FD0, 0x54459E, Pattern.SPACE),
    ROSE("Rose", 0xF9DDE5, 0x25161C, 0xC23A6B, 0x8E3556, Pattern.LOVE),
    PEACH("Peach", 0xFCE3D1, 0x251A12, 0xB4550F, 0x86482A, Pattern.FOOD),
    SAND("Sand", 0xEFE6D2, 0x201C14, 0x836419, 0x695627, Pattern.TRAVEL),
    OCEAN("Ocean", 0xCBE8EE, 0x0F2025, 0x0E7486, 0x1D5F6E, Pattern.SEA),
    LEMON("Lemon", 0xF6F1C6, 0x21200F, 0x756A0A, 0x5F5920, Pattern.MUSIC),
    CHERRY("Cherry", 0xF7D9D6, 0x251413, 0xBF3B32, 0x8B3631, Pattern.ANIMALS),
    MIDNIGHT("Midnight", 0xDFE3FA, 0x0D0F1E, 0x4A5CD0, 0x38459B, Pattern.SPACE),
    BLUE("Blue", 0xD5E4F1, 0x131C26, 0x1B78CC, 0x2B5F92, Pattern.GAMES),
    PLAIN("Plain", 0xFFFFFF, 0x111214, CHARCOAL, 0x4A4F56, Pattern.NONE),
}

/** Besides a hue (0 to 359): the theme's own colour, grey (white behind the messages), black. */
const val OWN = -1
const val GREY = 360
const val BLACK = 361

private fun rgb(v: Long) = Color(0xFF000000 or v)
private fun contrast(a: Color, b: Color) = (maxOf(a.luminance(), b.luminance()) + 0.05f) / (minOf(a.luminance(), b.luminance()) + 0.05f)

/** What can be read on this colour. */
fun on(c: Color) = if (c.luminance() > 0.3f) Color(0xFF111214) else Color.White

/** A bubble in this hue, just dark enough for white text. */
private fun bubbleOf(hue: Int, dark: Boolean): Color {
    val sat = if (hue >= GREY) 0.1f else if (dark) 0.45f else 0.68f
    var l = if (dark) 0.38f else 0.52f
    while (contrast(Color.hsl(hue % 360f, sat, l), Color.White) < (if (dark) 6.5f else 4.6f)) l -= 0.01f
    return Color.hsl(hue % 360f, sat, l)
}

private fun backOf(hue: Int, dark: Boolean) = when (hue) {
    GREY -> if (dark) rgb(0x1D1F23) else Color.White
    BLACK -> Color.Black
    else -> if (dark) Color.hsl(hue.toFloat(), 0.3f, 0.1f) else Color.hsl(hue.toFloat(), 0.55f, 0.9f)
}

/** The colours a look comes down to. `on(strong)` can be read on `strong`; `mine` carries white text; `accent` is for text and icons on the page. */
class Skin(val back: Color, val ink: Color, val strong: Color, val mine: Color, val theirs: Color, val accent: Color)

/** How chats look. Kept as text: the common one in the app's settings, one chat's own inside the encrypted profile. */
data class Look(
    val preset: Preset = Preset.CLASSIC, val bubble: Int = OWN, val back: Int = OWN, val pattern: Pattern? = null, val strength: Int = 50,
    val photo: Boolean = false, val blur: Boolean = false, val dim: Int = 20,
) {
    val drawn get() = pattern ?: preset.pattern

    fun encode() = listOf(preset.name, bubble, back, pattern?.name ?: "", strength, if (photo) 1 else 0, if (blur) 1 else 0, dim).joinToString(",")

    fun skin(dark: Boolean): Skin {
        val day = if (bubble == OWN) rgb(preset.mine) else bubbleOf(bubble, false)
        val mine = if (!dark) day else if (bubble == OWN) rgb(preset.mineNight) else bubbleOf(bubble, true)
        val back = if (back != OWN) backOf(back, dark) else rgb(if (dark) preset.night else preset.back)
        // Dark grey would not be seen on a dark page.
        val grey = maxOf(day.red, day.green, day.blue) - minOf(day.red, day.green, day.blue) < 0.1f
        val strong = if (dark && grey) rgb(GHOST) else day
        val theirs = when {
            dark -> lerp(if (photo) rgb(0x17191C) else back, Color.White, 0.13f)
            !photo && back.luminance() > 0.93f -> Color(0xFFEBECEE)
            else -> Color.White
        }
        return Skin(back, lerp(mine, if (back.luminance() < 0.2f) Color.White else Color.Black, 0.35f), strong, mine, theirs, if (dark && !grey) lerp(strong, Color.White, 0.5f) else strong)
    }

    companion object {
        fun parse(s: String): Look? {
            val p = s.split(',')
            val preset = Preset.entries.find { it.name == p[0] } ?: return null
            fun n(i: Int, or: Int, range: IntRange) = p.getOrNull(i)?.toIntOrNull()?.takeIf { it in range } ?: or
            return Look(preset, n(1, OWN, OWN..GREY), n(2, OWN, OWN..BLACK), Pattern.entries.find { it.name == p.getOrNull(3) }, n(4, 50, 0..100), n(5, 0, 0..1) == 1, n(6, 0, 0..1) == 1, n(7, 20, 0..80))
        }
    }
}

val LocalLook = staticCompositionLocalOf { Look() }
val LocalSkin = staticCompositionLocalOf { Look().skin(false) }

/** Down to a few pixels and back up again in steps: smooth enough behind text, on every Android. */
private fun blurred(b: Bitmap): Bitmap {
    var w = b.width
    var h = b.height
    var now = b
    val steps = mutableListOf<Pair<Int, Int>>()
    while (minOf(w, h) > 48) { w /= 2; h /= 2; steps.add(w to h) }
    for ((x, y) in steps + steps.reversed()) now = Bitmap.createScaledBitmap(now, x, y, true)
    return now
}

/** The chat background: one colour with small drawings on it, or my own picture. */
@Composable
fun Wallpaper(look: Look, photo: ImageBitmap?, modifier: Modifier = Modifier, scale: Float = 1f) {
    val dark = LocalDark.current
    val skin = remember(look, dark) { look.skin(dark) }
    if (look.photo && photo != null) return Box(modifier.clipToBounds().background(skin.back)) {
        val shown by produceState(photo.takeIf { !look.blur }, photo, look.blur) { value = if (look.blur) bg { blurred(photo.asAndroidBitmap()).asImageBitmap() }.getOrNull() else photo }
        shown?.let { Image(it, null, Modifier.matchParentSize(), contentScale = ContentScale.Crop) }
        Box(Modifier.matchParentSize().background(Color.Black.copy(alpha = look.dim / 100f)))
    }
    val drawn = look.drawn
    if (drawn == Pattern.NONE || look.strength == 0) return Box(modifier.background(skin.back))
    key(drawn) {
        val icons = drawn.icons.map { rememberVectorPainter(it) }
        val ink = ColorFilter.tint(skin.ink)
        val strength = look.strength / 100f * if (dark) 0.26f else 0.34f
        Box(modifier.clipToBounds().background(skin.back).drawWithCache {
            val unit = 1.dp.toPx() * scale
            val step = 50 * unit
            val side = 25 * unit
            // Drawn once into a picture; every frame after that is a single copy.
            val sheet = ImageBitmap(maxOf(1, size.width.toInt()), maxOf(1, size.height.toInt()))
            CanvasDrawScope().draw(this, layoutDirection, Canvas(sheet), size) {
                var n = 0
                for (row in 0..(size.height / step).toInt() + 1) for (col in -1..(size.width / step).toInt() + 1) {
                    val i = n++
                    // Every other row is shifted, and nothing stands quite straight.
                    val x = col * step + (if (row % 2 == 0) 0f else step / 2) + (i * 7 % 11 - 5) * unit
                    val y = row * step + (i * 5 % 13 - 6) * unit
                    translate(x, y) {
                        rotate((i * 47 % 60 - 30).toFloat(), Offset(side / 2, side / 2)) {
                            with(icons[(i * 5 + row) % icons.size]) { draw(Size(side, side), strength, ink) }
                        }
                    }
                }
            }
            onDrawBehind { drawImage(sheet) }
        })
    }
}

/** Everything about how chats look, with a preview on top. `chat`: only that one, else all without a look of their own. */
@Composable
fun ThemeScreen(s: AppState, chat: String?) {
    val c = chat?.let { id -> s.chats.firstOrNull { it.id == id } }
    var look by remember { mutableStateOf(c?.theme?.let(Look::parse) ?: s.look) }
    fun save(l: Look = look) {
        look = l
        if (chat == null) s.changeLook(l) else s.act { it.setTheme(chat, l.encode()) }
    }
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        val g = s.ghost
        if (uri != null && g != null) scope.launch {
            bg {
                val small = decodeImage(cleanImage(readPicked(ctx, uri)).bytes, 1600) ?: error(tr("Couldn't read the file"))
                g.setWallpaper(small.encode())
                small.asImageBitmap()
            }.onSuccess { s.wallpaper = it; save(look.copy(photo = true)) }.onFailure { s.toast = errorText(it) }
        }
    }
    val choose = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
    Page(if (c == null) tr("Chat theme") else tr("Theme of this chat"), s) {
        Preview(s, look)
        Section(tr("Themes")) {
            val at = rememberLazyListState(maxOf(0, look.preset.ordinal - 1))
            LazyRow(state = at, contentPadding = PaddingValues(14.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                items(Preset.entries) { p ->
                    val l = Look(p, strength = look.strength, blur = look.blur, dim = look.dim)
                    Card(tr(p.label), look == l, l, null) { save(l) }
                }
            }
        }
        Section(tr("Bubble colour")) { Hues(look.bubble, false, { look = look.copy(bubble = it) }) { save() } }
        Section(tr("Background")) {
            Hues(if (look.photo) null else look.back, true, { look = look.copy(back = it, photo = false) }) { save() }
            SettingRow(Icons.Outlined.Image, tr("My own picture"), if (look.photo) tr("Change") else null, Tile.violet) { if (look.photo || s.wallpaper == null) choose() else save(look.copy(photo = true)) }
            if (look.photo) {
                SwitchRow(Icons.Filled.BlurOn, tr("Blur"), look.blur, Tile.teal) { save(look.copy(blur = it)) }
                Level(tr("Darken"), look.dim, 0..80, { "$it%" }, { look = look.copy(dim = it) }) { save() }
            }
        }
        if (!look.photo) Section(tr("Drawings")) {
            LazyRow(contentPadding = PaddingValues(14.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                items(Pattern.entries) { p -> Card(tr(p.label), look.drawn == p, look.copy(pattern = p), s.wallpaper) { save(look.copy(pattern = p)) } }
            }
            if (look.drawn != Pattern.NONE) Level(tr("Strength"), look.strength, 0..100, { "$it%" }, { look = look.copy(strength = it) }) { save() }
        }
        if (chat == null) Section(tr("Messages")) {
            Level(tr("Text size"), s.textSize, 12..26, { "$it" }, { s.textSize = it }) { s.saveSizes() }
            Level(tr("Round corners"), s.corner, 0..24, { "$it" }, { s.corner = it }) { s.saveSizes() }
        }
        if (c != null && c.theme.isNotEmpty()) TextButton({ s.act { it.setTheme(c.id, "") }; look = s.look }, Modifier.fillMaxWidth()) { Text(tr("Same as other chats")) }
        if (chat == null && (look != Look() || s.textSize != 16 || s.corner != 18)) TextButton({ s.textSize = 16; s.corner = 18; s.saveSizes(); save(Look()) }, Modifier.fillMaxWidth()) { Text(tr("Reset")) }
    }
}

@Composable
private fun Preview(s: AppState, look: Look) = Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp))) {
    Wallpaper(look, s.wallpaper, Modifier.matchParentSize())
    val skin = look.skin(LocalDark.current)
    Column(Modifier.fillMaxWidth().padding(10.dp), Arrangement.spacedBy(4.dp)) {
        listOf(false to "Hi! Did you see the new themes? 👻", true to "Yes, this one looks great", true to "I'll keep it").forEachIndexed { i, (mine, text) ->
            Box(Modifier.fillMaxWidth(), if (mine) Alignment.CenterEnd else Alignment.CenterStart) {
                Text(
                    tr(text), Modifier.widthIn(max = 270.dp).background(if (mine) skin.mine else skin.theirs, BubbleShape(mine, i != 2, i != 1, s.corner))
                        .padding(start = if (mine) 12.dp else TAIL + 12.dp, end = if (mine) TAIL + 12.dp else 12.dp, top = 7.dp, bottom = 7.dp),
                    color = if (mine) Color.White else MaterialTheme.colorScheme.onSurface, style = messageStyle(s.textSize),
                )
            }
        }
    }
}

/** Message text in the chosen size. */
@Composable
fun messageStyle(size: Int) = MaterialTheme.typography.bodyLarge.copy(fontSize = size.sp, lineHeight = (size * 1.45f).sp)

/** A tiny chat to pick by how it looks. */
@Composable
private fun Card(label: String, on: Boolean, look: Look, photo: ImageBitmap?, onClick: () -> Unit) = Column(
    Modifier.width(84.dp).selectable(on, remember { MutableInteractionSource() }, null, role = Role.RadioButton, onClick = onClick),
    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp),
) {
    val skin = look.skin(LocalDark.current)
    Box(Modifier.fillMaxWidth().height(104.dp).border(2.5.dp, if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(16.dp)).padding(4.dp).clip(RoundedCornerShape(12.dp))) {
        Wallpaper(look, photo, Modifier.matchParentSize(), 0.5f)
        Canvas(Modifier.fillMaxSize()) { tinyChat(skin.theirs, skin.mine) }
    }
    Text(label, style = MaterialTheme.typography.labelMedium, color = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

/** The theme's own colour, a few ready ones, and a slider for all the rest. `now` null: none is chosen. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun Hues(now: Int?, back: Boolean, onChange: (Int) -> Unit, onDone: () -> Unit) {
    val dark = LocalDark.current
    val list = listOf(OWN, GREY) + (if (back) listOf(BLACK) else emptyList()) + (0 until 360 step 30)
    LazyRow(contentPadding = PaddingValues(14.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        items(list) { h ->
            val color = if (h == OWN) MaterialTheme.colorScheme.surfaceContainerHighest else if (back) backOf(h, dark) else bubbleOf(h, dark)
            val on = h == now
            val name = when (h) { OWN -> tr("From the theme"); GREY -> tr(if (back && !dark) "White" else "Grey"); BLACK -> tr("Black"); else -> "$h°" }
            Box(
                Modifier.size(46.dp).border(2.5.dp, if (on) MaterialTheme.colorScheme.primary else Color.Transparent, CircleShape).padding(5.dp)
                    .background(color, CircleShape).border(1.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.35f), CircleShape).clip(CircleShape)
                    .selectable(on, role = Role.RadioButton) { onChange(h); onDone() }.semantics { contentDescription = name },
                Alignment.Center,
            ) { if (h == OWN) Icon(Icons.Outlined.AutoAwesome, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
    }
    var hue by remember { mutableIntStateOf(now?.takeIf { it in 0..359 } ?: 210) }
    val rainbow = remember(back, dark) { Brush.horizontalGradient((0..359 step 20).map { if (back) backOf(it, false) else bubbleOf(it, dark) }) }
    Box(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 12.dp), Alignment.Center) {
        Box(Modifier.fillMaxWidth().padding(horizontal = 8.dp).height(16.dp).background(rainbow, CircleShape))
        val bar = remember { SliderState(hue.toFloat(), trackRange = 0f..359f) }
        SideEffect { bar.value = hue.toFloat() }
        Slider(
            bar, { hue = it.roundToInt(); onChange(hue) }, Modifier.semantics { contentDescription = tr("Any colour") }, onValueChangeFinished = onDone,
            thumb = { Thumb(if (back) backOf(hue, dark) else bubbleOf(hue, dark), 26.dp) }, track = { Box(Modifier.fillMaxWidth().height(16.dp)) },
        )
    }
}

@Composable
private fun Thumb(color: Color, size: Dp) = Box(Modifier.size(size).background(color, CircleShape).border(3.dp, Color.White, CircleShape).border(1.dp, Color.Black.copy(alpha = 0.25f), CircleShape))

@Composable
private fun Level(label: String, now: Int, range: IntRange, show: (Int) -> String, onChange: (Int) -> Unit, onDone: () -> Unit) = Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
    Row {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        Text(show(now), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.primary)
    }
    Slider(now.toFloat(), { onChange(it.roundToInt()) }, Modifier.semantics { contentDescription = label }, valueRange = range.first.toFloat()..range.last.toFloat(), onValueChangeFinished = onDone)
}
