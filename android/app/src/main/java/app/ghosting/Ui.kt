package app.ghosting

import androidx.compose.material.icons.filled.Bookmark
import uniffi.ghosting_ffi.ChatView
import uniffi.ghosting_ffi.Ghost
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.provider.OpenableColumns
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.filled.Group
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.ghosting_ffi.qr

/** Runs slow work (Argon2id, big files) off the main thread. */
suspend fun <T> bg(block: () -> T): Result<T> = withContext(Dispatchers.Default) { runCatching(block) }

private val avatarColors = listOf(
    0xFF7C9BFF to 0xFF4A63D8, 0xFFEB7A9A to 0xFFC04468, 0xFF4DBBA0 to 0xFF2C8570, 0xFFB07CF0 to 0xFF7B49C8,
    0xFFF0A04B to 0xFFC97320, 0xFF58B5DC to 0xFF2E86AE, 0xFF72BF6A to 0xFF3F8F48, 0xFFE2736B to 0xFFB2443F,
)

/** The colour of someone's name in a group: the same as their avatar. */
@Composable
fun nameColor(name: String): Color = avatarColors[Math.floorMod(name.hashCode(), avatarColors.size)].let { Color(if (LocalDark.current) it.first else it.second) }

@Composable
fun Avatar(name: String, size: Dp = 48.dp, group: Boolean = false, photo: ImageBitmap? = null) {
    if (photo != null) return Image(photo, null, Modifier.size(size).clip(CircleShape), contentScale = ContentScale.Crop)
    val color = avatarColors[Math.floorMod(name.hashCode(), avatarColors.size)].second
    Box(Modifier.size(size).background(Color(color), CircleShape), contentAlignment = Alignment.Center) {
        if (group) Icon(Icons.Filled.Group, null, Modifier.size(size * 0.55f), tint = Color.White)
        else Text(name.firstOrNull()?.uppercase() ?: "?", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = (size.value * 0.4f).sp)
    }
}

/** The same circle for places Compose doesn't reach, such as notifications. */
fun avatarBitmap(name: String, photo: Bitmap?): Bitmap {
    val side = 192
    val out = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
    val c = android.graphics.Canvas(out)
    val p = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG or android.graphics.Paint.FILTER_BITMAP_FLAG)
    if (photo != null) {
        val k = side.toFloat() / minOf(photo.width, photo.height)
        p.shader = android.graphics.BitmapShader(photo, android.graphics.Shader.TileMode.CLAMP, android.graphics.Shader.TileMode.CLAMP).apply {
            setLocalMatrix(android.graphics.Matrix().apply { setScale(k, k); postTranslate((side - photo.width * k) / 2, (side - photo.height * k) / 2) })
        }
    } else p.color = avatarColors[Math.floorMod(name.hashCode(), avatarColors.size)].second.toInt()
    c.drawCircle(side / 2f, side / 2f, side / 2f, p)
    if (photo == null) {
        p.color = android.graphics.Color.WHITE
        p.textSize = side * 0.44f
        p.textAlign = android.graphics.Paint.Align.CENTER
        p.typeface = android.graphics.Typeface.DEFAULT_BOLD
        c.drawText(name.firstOrNull()?.uppercase() ?: "?", side / 2f, side / 2f - (p.ascent() + p.descent()) / 2, p)
    }
    return out
}

/** What to call a chat on the screen. */
val ChatView.title: String get() = if (notes) tr("Saved messages") else name

@Composable
fun ChatAvatar(s: AppState, c: ChatView, size: Dp) =
    if (c.notes) Box(Modifier.size(size).background(strongColor, CircleShape), Alignment.Center) { Icon(Icons.Filled.Bookmark, null, Modifier.size(size * 0.52f), tint = onStrong) }
    else Avatar(c.name, size, c.group, s.photo(c.id, c.photo))

/** QR code drawn from Rust's module grid, on a white card so any camera can read it in dark mode. */
@Composable
fun QrImage(text: String, size: Dp = 220.dp) {
    val code = remember(text) { runCatching { qr(text) }.getOrNull() } ?: return
    Surface(color = Color.White, shape = RoundedCornerShape(20.dp)) {
        Canvas(Modifier.padding(14.dp).size(size)) {
            val n = code.size.toInt()
            val cell = this.size.width / n
            for (i in 0 until n * n) {
                if (code.modules[i].toInt() == 1) {
                    drawRect(Color.Black, Offset((i % n) * cell, (i / n) * cell), Size(cell + 0.5f, cell + 0.5f))
                }
            }
        }
    }
}

@Composable
fun BackBar(title: String, onBack: () -> Unit, color: Color = Color.Unspecified, actions: @Composable () -> Unit = {}) = Row(
    Modifier.background(color).statusBarsPadding().fillMaxWidth().padding(horizontal = 14.dp, vertical = 7.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
) {
    BarButton(Icons.AutoMirrored.Outlined.ArrowBack, tr("Back"), onBack)
    Text(title, Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
    actions()
}

/** A short message at the bottom that goes away by itself. */
@Composable
fun Toast(s: AppState) {
    val t = s.toast
    // Kept while it fades out.
    var last by remember { mutableStateOf("") }
    if (t != null) last = t
    LaunchedEffect(t) {
        delay(4000)
        if (s.toast == t) s.toast = null
    }
    // fillMaxSize: it is drawn over the screen, so only filling the height puts it at the bottom.
    Box(Modifier.fillMaxSize().navigationBarsPadding().imePadding().padding(start = 24.dp, end = 24.dp, bottom = 80.dp), contentAlignment = Alignment.BottomCenter) {
        AnimatedVisibility(t != null, enter = fadeIn() + slideInVertically { it / 2 }, exit = fadeOut() + slideOutVertically { it / 2 }) {
            Surface(shape = RoundedCornerShape(24.dp), color = MaterialTheme.colorScheme.inverseSurface, shadowElevation = 6.dp) {
                Text(last, Modifier.padding(horizontal = 18.dp, vertical = 12.dp), color = MaterialTheme.colorScheme.inverseOnSurface)
            }
        }
    }
}

private fun local(ts: ULong) = Instant.ofEpochSecond(ts.toLong()).atZone(ZoneId.systemDefault())

fun clock(ts: ULong): String = local(ts).format(DateTimeFormatter.ofPattern("HH:mm"))

fun dayLabel(ts: ULong): String {
    val d = local(ts).toLocalDate()
    return when (LocalDate.now()) {
        d -> tr("Today")
        d.plusDays(1) -> tr("Yesterday")
        else -> d.format(DateTimeFormatter.ofPattern("d MMM yyyy", Lang.locale))
    }
}

/** Chat-list time: clock today, date before. */
fun listTime(ts: ULong): String = when {
    ts == 0UL -> ""
    local(ts).toLocalDate() == LocalDate.now() -> clock(ts)
    else -> local(ts).format(DateTimeFormatter.ofPattern("d MMM", Lang.locale))
}

fun dateTime(ts: ULong): String = local(ts).format(DateTimeFormatter.ofPattern("d MMM yyyy HH:mm", Lang.locale))

fun nowSecs(): ULong = (System.currentTimeMillis() / 1000).toULong()

/** Copies text flagged as sensitive (hidden from clipboard previews) and clears it after a delay. */
object SecureClipboard {
    private val handler = Handler(Looper.getMainLooper())

    fun copy(ctx: Context, text: String, seconds: Int) {
        val clip = ClipData.newPlainText("Ghosting", text)
        clip.description.extras = PersistableBundle().apply {
            putBoolean(if (Build.VERSION.SDK_INT >= 33) ClipDescription.EXTRA_IS_SENSITIVE else "android.content.extra.IS_SENSITIVE", true)
        }
        val cm = ctx.getSystemService(ClipboardManager::class.java)
        cm.setPrimaryClip(clip)
        handler.removeCallbacksAndMessages(null)
        handler.postDelayed({
            if (Build.VERSION.SDK_INT >= 28) cm.clearPrimaryClip() else cm.setPrimaryClip(ClipData.newPlainText("", ""))
        }, seconds * 1000L)
    }
}

/** Pictures are read whole to clean them. Anything else goes to Rust as a descriptor. */
private const val MAX_PICK = 64L shl 20

class PickedFile(val name: String, val bytes: ByteArray)

/** Reads a file the user picked in the system picker. */
fun readPicked(ctx: Context, uri: Uri): PickedFile {
    val cr = ctx.contentResolver
    var name = "file"
    cr.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use {
        if (!it.moveToFirst()) return@use
        name = it.getString(0) ?: name
        // Checked before reading: a long video would not fit in memory.
        if (!it.isNull(1) && it.getLong(1) > MAX_PICK) error("File is too large (MB limit): 64")
    }
    val bytes = cr.openInputStream(uri)?.use { it.readBytes() } ?: error(tr("Couldn't read the file"))
    return PickedFile(name, bytes)
}

/** Encrypts a picked file in Rust; its contents never pass through Java. */
fun sendPicked(ctx: Context, g: Ghost, chat: String, uri: Uri) {
    var name = "file"
    ctx.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) name = it.getString(0) ?: name }
    val fd = ctx.contentResolver.openFileDescriptor(uri, "r")?.detachFd() ?: error(tr("Couldn't read the file"))
    g.sendFd(chat, name, fd, 0u)
}

fun saveTo(ctx: Context, uri: Uri, g: Ghost, chat: String, msg: String) = g.openFile(chat, msg).use { r ->
    r.save(ctx.contentResolver.openFileDescriptor(uri, "wt")?.detachFd() ?: error(tr("Couldn't write the file")))
}

fun writeTo(ctx: Context, uri: Uri, bytes: ByteArray) {
    ctx.contentResolver.openOutputStream(uri, "wt")?.use { it.write(bytes) } ?: error(tr("Couldn't write the file"))
}

fun isImage(name: String) = name.substringAfterLast('.', "").lowercase() in setOf("jpg", "jpeg", "png", "webp", "gif", "heic", "bmp")

/** Decodes an image no bigger than about `max` pixels on its long side, all in memory. */
fun decodeImage(bytes: ByteArray, max: Int = 1280): Bitmap? {
    val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, o)
    var sample = 1
    while (maxOf(o.outWidth, o.outHeight) / sample > max) sample *= 2
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
}

fun sizeLabel(bytes: ULong): String = when {
    bytes < 1024UL -> "$bytes B"
    bytes < 1024UL * 1024UL -> "%.1f KB".format(bytes.toDouble() / 1024)
    else -> "%.1f MB".format(bytes.toDouble() / 1024 / 1024)
}
