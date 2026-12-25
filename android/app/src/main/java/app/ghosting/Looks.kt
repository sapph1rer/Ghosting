package app.ghosting

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import kotlinx.coroutines.delay

/** What can still be looked at once or twice stands out in this. */
val ONCE = Color(0xFFC63BC9)

private val DOTS = listOf(-60, -30, 0, 30, 60).map { (it * PI / 180).toFloat() }

/** Half a ring, half dots, and how many looks are left inside; none left: a tick. */
@Composable
fun LookRing(left: Int, color: Color, across: Dp = 30.dp) = Box(
    Modifier.size(across).drawBehind {
        val w = size.width * 0.09f
        val r = (size.width - w) / 2
        drawArc(color, 90f, 180f, false, Offset(w / 2, w / 2), Size(2 * r, 2 * r), style = Stroke(w, cap = StrokeCap.Round))
        DOTS.forEach { drawCircle(color, w * 0.6f, center + Offset(cos(it), sin(it)) * r) }
    },
    Alignment.Center,
) {
    val font = with(LocalDensity.current) { (across * 0.5f).toSp() }
    if (left > 0) Text("$left", color = color, fontSize = font, lineHeight = font, fontWeight = FontWeight.Bold)
    else Icon(Icons.Filled.Check, null, Modifier.size(across * 0.5f), tint = color)
}

/** The same as a small icon in front of a line of text. */
val RingIcon: ImageVector by lazy {
    ImageVector.Builder("looks", 24.dp, 24.dp, 24f, 24f).apply {
        val ink = SolidColor(Color.Black)
        path(stroke = ink, strokeLineWidth = 2f, strokeLineCap = StrokeCap.Round) { moveTo(12f, 21f); arcToRelative(9f, 9f, 0f, false, true, 0f, -18f) }
        path(stroke = ink, strokeLineWidth = 2f, strokeLineCap = StrokeCap.Round) { moveTo(10.5f, 9.5f); lineTo(12.5f, 8f); lineTo(12.5f, 16f) }
        DOTS.forEach { a ->
            path(fill = ink) {
                moveTo(12 + 9 * cos(a) - 1.2f, 12 + 9 * sin(a))
                arcToRelative(1.2f, 1.2f, 0f, true, true, 2.4f, 0f)
                arcToRelative(1.2f, 1.2f, 0f, true, true, -2.4f, 0f)
            }
        }
    }.build()
}

/** How often what is about to be sent can be looked at: 0 as often as they like, 1 or 2. */
@Composable
fun LooksButton(looks: Int, onChange: (Int) -> Unit) = Row(verticalAlignment = Alignment.CenterVertically) {
    var hint by remember { mutableIntStateOf(0) }
    val back by animateColorAsState(if (looks > 0) Color.White else Color.Black.copy(alpha = 0.42f), label = "looks")
    val label = tr(listOf("View once", "Can be viewed once", "Can be viewed twice")[looks])
    Box(
        Modifier.size(52.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.12f)).background(back)
            .clickable(role = Role.Button) { onChange((looks + 1) % 3); hint++ }.semantics { contentDescription = label },
        Alignment.Center,
    ) { LookRing(looks.coerceAtLeast(1), if (looks > 0) ONCE else Color.White) }
    LaunchedEffect(hint) { if (hint > 0) { delay(2200); hint = 0 } }
    AnimatedVisibility(hint > 0 && looks > 0, enter = fadeIn(), exit = fadeOut()) {
        Text(label, Modifier.padding(start = 10.dp), color = Color.White, style = MaterialTheme.typography.labelLarge)
    }
}
