package app.ghosting

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.DoneAll
import androidx.compose.material.icons.outlined.Schedule
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import uniffi.ghosting_ffi.MsgState

object Brand {
    val violet = Color(0xFF6A4FE8)
    val green = Color(0xFF2E9E5B)
}

/** Badges, round buttons, ticks: the colour of the chosen theme, and what stands on it. */
val strongColor: Color @Composable get() = LocalSkin.current.strong
val onStrong: Color @Composable get() = on(LocalSkin.current.strong)

/** Thai in Mitr, a step lighter than asked because it is a heavy face. It has no other letters, so the rest stays in the phone's own font. */
private val Thai = FontFamily(Font(R.font.mitr_regular), Font(R.font.mitr_regular, FontWeight.Medium), Font(R.font.mitr_medium, FontWeight.SemiBold))
private val Type = Typography().run {
    fun TextStyle.thai() = copy(fontFamily = Thai)
    Typography(
        displayLarge.thai(), displayMedium.thai(), displaySmall.thai(), headlineLarge.thai(), headlineMedium.thai(), headlineSmall.thai(),
        titleLarge.thai(), titleMedium.thai(), titleSmall.thai(), bodyLarge.thai(), bodyMedium.thai(), bodySmall.thai(),
        labelLarge.thai(), labelMedium.thai(), labelSmall.thai(),
    )
}

/** Colours of the little icon tiles. */
object Tile {
    val blue = Color(0xFF3A7BF2)
    val violet = Color(0xFF7C5CE6)
    val green = Color(0xFF34A85A)
    val orange = Color(0xFFEE8A2C)
    val red = Color(0xFFE5484D)
    val teal = Color(0xFF1FA3A8)
    val pink = Color(0xFFD9508A)
    val grey = Color(0xFF7A8494)
}

/** Whether the app (not necessarily the phone) is showing dark colours. */
val LocalDark = staticCompositionLocalOf { false }

@Composable
fun GhostTheme(mode: ThemeMode, look: Look, content: @Composable () -> Unit) {
    val dark = when (mode) {
        ThemeMode.SYSTEM -> isSystemInDarkTheme()
        ThemeMode.LIGHT -> false
        ThemeMode.DARK -> true
    }
    val ctx = LocalContext.current
    val view = LocalView.current
    SideEffect {
        val window = (ctx as? android.app.Activity)?.window ?: return@SideEffect
        WindowCompat.getInsetsController(window, view).apply {
            isAppearanceLightStatusBars = !dark
            isAppearanceLightNavigationBars = !dark
        }
    }
    val colors = if (dark) darkColorScheme(
        background = Color(0xFF17191C), onBackground = Color(0xFFF1F2F3), surface = Color(0xFF17191C), onSurface = Color(0xFFF1F2F3), onSurfaceVariant = Color(0xFF9DA2A8),
        surfaceContainerLowest = Color(0xFF101113), surfaceContainerLow = Color(0xFF202327), surfaceContainer = Color(0xFF26292E),
        surfaceContainerHigh = Color(0xFF2B2E33), surfaceContainerHighest = Color(0xFF383C42), surfaceVariant = Color(0xFF2B2E33),
        outline = Color(0xFF82878E), outlineVariant = Color(0xFF33373C), inverseSurface = Color(0xFFE2E4E6), inverseOnSurface = Color(0xFF17191C),
    ) else lightColorScheme(
        background = Color.White, onBackground = Color(0xFF15171A), surface = Color.White, onSurface = Color(0xFF15171A), onSurfaceVariant = Color(0xFF666A70),
        surfaceContainerLowest = Color.White, surfaceContainerLow = Color(0xFFF2F3F4), surfaceContainer = Color(0xFFF7F8F8),
        surfaceContainerHigh = Color(0xFFEBECEE), surfaceContainerHighest = Color(0xFFE0E2E5), surfaceVariant = Color(0xFFEBECEE),
        outline = Color(0xFF7E8288), outlineVariant = Color(0xFFE3E5E8), inverseSurface = Color(0xFF2B2E33), inverseOnSurface = Color(0xFFF1F2F3),
    )
    CompositionLocalProvider(LocalDark provides dark) {
        MaterialTheme(colorScheme = colors, typography = Type) {
            Dressed(look) { Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background, content = content) }
        }
    }
}

/** Everything inside takes the colours of this look; a chat can have its own. */
@Composable
fun Dressed(look: Look, content: @Composable () -> Unit) {
    val dark = LocalDark.current
    val skin = remember(look, dark) { look.skin(dark) }
    val soft = lerp(skin.strong, if (dark) MaterialTheme.colorScheme.background else Color.White, if (!dark) 0.84f else if (skin.strong.luminance() > 0.3f) 0.8f else 0.6f)
    val onSoft = lerp(skin.strong, if (dark) Color.White else Color.Black, if (dark) 0.85f else 0.45f)
    CompositionLocalProvider(LocalLook provides look, LocalSkin provides skin) {
        MaterialTheme(
            MaterialTheme.colorScheme.copy(
                primary = skin.accent, onPrimary = if (dark) lerp(skin.strong, Color.Black, 0.75f) else Color.White,
                primaryContainer = soft, onPrimaryContainer = onSoft, secondaryContainer = soft, onSecondaryContainer = onSoft,
            ),
            content = content,
        )
    }
}

/** Behind settings pages: cards stand out from it. */
val pageColor: Color @Composable get() = if (LocalDark.current) MaterialTheme.colorScheme.background else MaterialTheme.colorScheme.surfaceContainerLow
val cardColor: Color @Composable get() = if (LocalDark.current) MaterialTheme.colorScheme.surfaceContainerLow else Color.White

/** How far the tail of a bubble sticks out. Every bubble keeps this space so they line up. */
val TAIL = 7.dp

/** A chat bubble: tight corners inside a run of messages, a tail on the last one. */
class BubbleShape(private val mine: Boolean, private val first: Boolean, private val last: Boolean, private val round: Int = 18) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline = with(density) {
        val t = TAIL.toPx()
        val big = minOf(round.dp.toPx(), size.height / 2)
        val small = minOf(6.dp.toPx(), big)
        val (w, h) = size
        val top = if (first) big else small
        // Drawn with the tail on the left, then mirrored for mine.
        val p = Path().apply {
            moveTo(t + top, 0f)
            lineTo(w - big, 0f)
            arcTo(Rect(w - 2 * big, 0f, w, 2 * big), -90f, 90f, false)
            lineTo(w, h - big)
            arcTo(Rect(w - 2 * big, h - 2 * big, w, h), 0f, 90f, false)
            if (last) {
                val r = minOf(14.dp.toPx(), h / 2)
                lineTo(t + r * 0.6f, h)
                cubicTo(t + 3.dp.toPx(), h, t - 1.dp.toPx(), h, 0.5f, h - 0.5f)
                cubicTo(t * 0.7f, h - r * 0.35f, t, h - r * 0.7f, t, h - r)
            } else {
                lineTo(t + small, h)
                arcTo(Rect(t, h - 2 * small, t + 2 * small, h), 90f, 90f, false)
            }
            lineTo(t, top)
            arcTo(Rect(t, 0f, t + 2 * top, 2 * top), 180f, 90f, false)
            close()
        }
        if (mine) p.transform(androidx.compose.ui.graphics.Matrix().apply { translate(w, 0f); scale(-1f, 1f) })
        Outline.Generic(p)
    }
}

/** Shrinks a little under the finger. */
fun Modifier.press(source: MutableInteractionSource): Modifier = composed {
    val down by source.collectIsPressedAsState()
    val k by animateFloatAsState(if (down) 0.92f else 1f, spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMedium), label = "press")
    graphicsLayer { scaleX = k; scaleY = k }
}

@Composable
fun IconTile(icon: ImageVector, color: Color, size: Dp = 32.dp) = Box(Modifier.size(size).background(color, RoundedCornerShape(size * 0.3f)), Alignment.Center) {
    Icon(icon, null, Modifier.size(size * 0.62f), tint = Color.White)
}

@Composable
fun BarTitle(text: String) = Text(text, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)

/** The round button that does the main thing: new chat, send. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun RoundButton(icon: ImageVector, label: String, size: Dp, onLongClick: (() -> Unit)? = null, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(
        Modifier.press(source).size(size).shadow(if (size > 50.dp) 6.dp else 0.dp, CircleShape).background(strongColor, CircleShape)
            .clip(CircleShape).combinedClickable(source, ripple(), role = Role.Button, onClickLabel = label, onLongClick = onLongClick, onClick = onClick),
        Alignment.Center,
    ) { Icon(icon, label, tint = onStrong) }
}

/** Bars float: round buttons and pills with the page showing between them. */
@Composable
fun Floating(modifier: Modifier = Modifier, shape: Shape = CircleShape, content: @Composable () -> Unit) =
    Surface(modifier, shape, if (LocalDark.current) MaterialTheme.colorScheme.surfaceContainer else Color.White, shadowElevation = 2.dp, content = content)

@Composable
fun BarButton(icon: ImageVector, label: String, onClick: () -> Unit) = Floating { IconButton(onClick, Modifier.size(46.dp)) { Icon(icon, label) } }

/** Equal parts side by side, with a pill that slides to the chosen one. */
@Composable
fun Segments(count: Int, at: Int, modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) = BoxWithConstraints(modifier.selectableGroup()) {
    val w = maxWidth / count
    val x by animateDpAsState(w * at, spring(0.78f, Spring.StiffnessMediumLow), label = "at")
    Box(Modifier.offset { IntOffset(x.roundToPx(), 0) }.width(w).fillMaxHeight().background(MaterialTheme.colorScheme.primary.copy(alpha = 0.16f), CircleShape))
    Row(Modifier.fillMaxSize(), content = content)
}

@Composable
fun BigButton(text: String, enabled: Boolean = true, modifier: Modifier = Modifier, busy: Boolean = false, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Button(onClick, modifier.press(source).fillMaxWidth().height(52.dp), enabled = enabled && !busy, shape = RoundedCornerShape(16.dp), interactionSource = source) {
        if (busy) CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp) else Text(text, style = MaterialTheme.typography.titleMedium)
    }
}

@Composable
fun Field(value: String, label: String, modifier: Modifier = Modifier, hint: String? = null, onChange: (String) -> Unit) = OutlinedTextField(
    value, onChange, modifier.fillMaxWidth(), label = { Text(label) }, placeholder = hint?.let { { Text(it) } }, singleLine = true, shape = RoundedCornerShape(14.dp),
)

@Composable
fun Confirm(title: String, text: String?, yes: String, onClose: () -> Unit, onYes: () -> Unit) = AlertDialog(
    onDismissRequest = onClose,
    title = { Text(title) },
    text = text?.let { { Text(it) } },
    confirmButton = { TextButton({ onClose(); onYes() }) { Text(yes, color = MaterialTheme.colorScheme.error) } },
    dismissButton = { TextButton(onClose) { Text(tr("Cancel")) } },
)

/** Pick one of a few; picking closes it. */
@Composable
fun <T> Choice(title: String, options: List<T>, now: T, label: (T) -> String, onClose: () -> Unit, onPick: (T) -> Unit) = AlertDialog(
    onDismissRequest = onClose,
    title = { Text(title) },
    text = {
        Column(Modifier.verticalScroll(rememberScrollState())) {
            options.forEach { o ->
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).selectable(o == now, role = Role.RadioButton) { onClose(); onPick(o) }.padding(vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(o == now, null, Modifier.padding(12.dp))
                    Text(label(o), style = MaterialTheme.typography.bodyLarge)
                }
            }
        }
    },
    confirmButton = { TextButton(onClose) { Text(tr("Cancel")) } },
)

/** A clock, one tick, two, or two in colour once it was read. */
@Composable
fun StateIcon(state: MsgState, color: Color, modifier: Modifier, read: Color = Brand.green) = Crossfade(state, modifier, label = "state") {
    val (icon, label) = when (it) {
        MsgState.SENDING -> Icons.Outlined.Schedule to tr("Sending")
        MsgState.SENT -> Icons.Outlined.Check to tr("Sent")
        MsgState.DELIVERED -> Icons.Outlined.DoneAll to tr("Delivered")
        MsgState.READ -> Icons.Outlined.DoneAll to tr("Read")
    }
    Icon(icon, label, tint = if (it == MsgState.READ) read else color)
}
