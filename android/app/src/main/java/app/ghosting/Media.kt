package app.ghosting

import uniffi.ghosting_ffi.FileReader
import android.media.MediaMetadataRetriever
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.drawable.Animatable
import android.media.ExifInterface
import android.os.Build
import android.widget.ImageView
import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.viewinterop.AndroidView
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale

fun isGif(name: String) = name.endsWith(".gif", ignoreCase = true)
private fun hasExt(name: String, vararg list: String) = name.substringAfterLast('.', "").lowercase() in list
fun isVideo(name: String) = hasExt(name, "mp4", "mov", "m4v", "webm", "mkv", "3gp")
fun isAudio(name: String) = hasExt(name, "m4a", "aac", "mp3", "wav", "ogg", "flac")
fun isVoice(name: String) = name.startsWith("voice_") && isAudio(name)
fun isSticker(name: String) = name.startsWith("sticker_") && name.endsWith(".png")

/** A neutral file name: the original one can say where or when a picture was taken. */
fun photoName(ext: String, kind: String = "photo") = "${kind}_" + LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyyMMdd_HHmmss", Locale.ROOT)) + ".$ext"

private fun Bitmap.transformed(rotate: Float, mirror: Boolean): Bitmap {
    if (rotate == 0f && !mirror) return this
    val m = Matrix()
    if (mirror) m.postScale(-1f, 1f)
    m.postRotate(rotate)
    return Bitmap.createBitmap(this, 0, 0, width, height, m, true)
}

fun Bitmap.encode(png: Boolean = false): ByteArray =
    ByteArrayOutputStream().also { compress(if (png) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG, 92, it) }.toByteArray()

/** A camera frame: turned upright (and mirrored like the selfie preview), with no metadata. */
fun cameraPhoto(jpeg: ByteArray, degrees: Int, mirror: Boolean): Bitmap? =
    decodeFine(jpeg)?.let { b ->
        // Rotate first, then mirror left-right as the preview showed it.
        val upright = b.transformed(degrees.toFloat(), false)
        upright.transformed(0f, mirror)
    }

/** The long side of a photo we send: sharp on any phone, a megabyte or three. */
private const val PHOTO_SIDE = 3072

/** Scaled smoothly to the size we send; `decodeImage` can only halve, and halving a photo just over the limit wastes most of it. */
private fun decodeFine(bytes: ByteArray): Bitmap? {
    val b = decodeImage(bytes, PHOTO_SIDE * 2 - 1) ?: return null
    val k = PHOTO_SIDE.toFloat() / maxOf(b.width, b.height)
    return if (k >= 1f) b else Bitmap.createScaledBitmap(b, (b.width * k).toInt().coerceAtLeast(1), (b.height * k).toInt().coerceAtLeast(1), true)
}

/** A picture the right way up, without the note that said how to turn it. */
fun uprightPhoto(bytes: ByteArray): Bitmap? {
    val turn = runCatching {
        when (ExifInterface(ByteArrayInputStream(bytes)).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1)) {
            ExifInterface.ORIENTATION_ROTATE_90 -> 90f
            ExifInterface.ORIENTATION_ROTATE_180 -> 180f
            ExifInterface.ORIENTATION_ROTATE_270 -> 270f
            else -> 0f
        }
    }.getOrDefault(0f)
    return decodeFine(bytes)?.transformed(turn, false)
}

/**
 * Re-encodes a picture from the gallery so EXIF (GPS position, camera, time) never leaves the phone.
 * Returns the new name and bytes; GIFs are sent as they are so they stay animated.
 */
fun cleanImage(f: PickedFile): PickedFile {
    if (isGif(f.name)) return PickedFile(photoName("gif"), f.bytes)
    val bitmap = uprightPhoto(f.bytes) ?: return f
    val png = bitmap.hasAlpha()
    return PickedFile(photoName(if (png) "png" else "jpg"), bitmap.encode(png))
}

/** A square profile photo, small enough to travel inside a message (the engine takes up to 48 KB). */
fun profilePhoto(f: PickedFile): ByteArray {
    val upright = decodeImage(cleanImage(f).bytes, 1280) ?: error(tr("Couldn't read the file"))
    val side = minOf(upright.width, upright.height)
    val square = Bitmap.createBitmap(upright, (upright.width - side) / 2, (upright.height - side) / 2, side, side)
    // JPEG has no transparency; without this a clear background turns black.
    val flat = Bitmap.createBitmap(320, 320, Bitmap.Config.ARGB_8888)
    Canvas(flat).apply {
        drawColor(android.graphics.Color.WHITE)
        drawBitmap(square, null, android.graphics.Rect(0, 0, 320, 320), Paint(Paint.FILTER_BITMAP_FLAG))
    }
    return listOf(85, 70, 50, 30).firstNotNullOf { q ->
        ByteArrayOutputStream().also { flat.compress(Bitmap.CompressFormat.JPEG, q, it) }.toByteArray().takeIf { it.size <= 48 * 1024 || q == 30 }
    }
}

/** The first picture of a video, read from memory. */
fun videoStill(file: FileReader): Bitmap? {
    val r = MediaMetadataRetriever()
    try {
        r.setDataSource(Piecewise(file))
        val b = r.getFrameAtTime(0) ?: return null
        val k = 640f / maxOf(b.width, b.height)
        return if (k >= 1f) b else Bitmap.createScaledBitmap(b, (b.width * k).toInt().coerceAtLeast(1), (b.height * k).toInt().coerceAtLeast(1), true)
    } finally {
        r.release()
    }
}

/** An animated GIF (Android 9+; older phones show the first frame). */
@Composable
fun GifImage(bytes: ByteArray, modifier: Modifier) {
    if (Build.VERSION.SDK_INT >= 28) {
        val drawable by produceState<android.graphics.drawable.Drawable?>(null, bytes) {
            value = bg {
                ImageDecoder.decodeDrawable(ImageDecoder.createSource(ByteBuffer.wrap(bytes))) { d, info, _ ->
                    // Bound the memory a huge GIF can take.
                    var sample = 1
                    while (maxOf(info.size.width, info.size.height) / sample > 640) sample *= 2
                    d.setTargetSampleSize(sample)
                }
            }.getOrNull()
        }
        AndroidView(
            { ImageView(it).apply { scaleType = ImageView.ScaleType.CENTER_CROP } },
            modifier,
            update = { v ->
                v.setImageDrawable(drawable)
                (drawable as? Animatable)?.start()
            },
        )
    } else {
        val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return
        Image(bitmap.asImageBitmap(), "GIF", modifier, contentScale = ContentScale.Crop)
    }
}

// ---------- stickers: our own ghost, drawn in code ----------

val STICKERS = listOf("happy", "wink", "love", "laugh", "sad", "surprised", "angry", "sleepy", "cool")

fun stickerBitmap(mood: String, size: Int = 384): Bitmap {
    val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
    val c = Canvas(bitmap)
    c.scale(size / 100f, size / 100f) // everything below is in a 100x100 box
    val p = Paint(Paint.ANTI_ALIAS_FLAG)
    fun fill(color: Long) = p.apply { style = Paint.Style.FILL; this.color = color.toInt() }
    fun line(color: Long, w: Float) = p.apply { style = Paint.Style.STROKE; this.color = color.toInt(); strokeWidth = w; strokeCap = Paint.Cap.ROUND }
    val ink = 0xFF1F2A44

    val body = Path().apply {
        moveTo(18f, 86f)
        lineTo(18f, 45f)
        cubicTo(18f, 2f, 82f, 2f, 82f, 45f)
        lineTo(82f, 86f)
        quadTo(74f, 96f, 66f, 86f)
        quadTo(58f, 76f, 50f, 86f)
        quadTo(42f, 96f, 34f, 86f)
        quadTo(26f, 76f, 18f, 86f)
        close()
    }
    c.drawPath(body, fill(if (mood == "angry") 0xFFFFD9D2 else 0xFFFFFFFF))
    c.drawPath(body, line(0xFF2C6BED, 3.5f))

    fun eye(x: Float) = c.drawOval(x - 4f, 35f, x + 4f, 47f, fill(ink))
    fun closed(x: Float, up: Boolean) {
        val arc = Path().apply { moveTo(x - 6f, 42f); quadTo(x, if (up) 33f else 50f, x + 6f, 42f) }
        c.drawPath(arc, line(ink, 3.2f))
    }
    fun heart(x: Float, y: Float, r: Float, color: Long) {
        val h = Path().apply {
            moveTo(x, y + r)
            cubicTo(x - 2f * r, y - 0.3f * r, x - 0.8f * r, y - 1.6f * r, x, y - 0.5f * r)
            cubicTo(x + 0.8f * r, y - 1.6f * r, x + 2f * r, y - 0.3f * r, x, y + r)
            close()
        }
        c.drawPath(h, fill(color))
    }
    fun smile(depth: Float) = c.drawPath(Path().apply { moveTo(40f, 57f); quadTo(50f, 57f + depth, 60f, 57f) }, line(ink, 3.2f))
    fun openMouth(r: Float) = c.drawCircle(50f, 61f, r, fill(ink))

    when (mood) {
        "happy" -> { eye(38f); eye(62f); smile(12f) }
        "wink" -> { eye(38f); closed(62f, true); smile(14f) }
        "love" -> { heart(37f, 41f, 7f, 0xFFE5484D); heart(63f, 41f, 7f, 0xFFE5484D); smile(14f) }
        "laugh" -> {
            closed(37f, true); closed(63f, true)
            c.drawArc(38f, 46f, 62f, 70f, 0f, 180f, true, fill(ink))
        }
        "sad" -> {
            eye(38f); eye(62f); smile(-10f)
            c.drawOval(58f, 49f, 65f, 60f, fill(0xFF4BA3C7))
        }
        "surprised" -> { eye(38f); eye(62f); openMouth(7f) }
        "angry" -> {
            eye(38f); eye(62f); smile(-8f)
            c.drawLine(30f, 29f, 44f, 34f, line(ink, 3.5f))
            c.drawLine(70f, 29f, 56f, 34f, line(ink, 3.5f))
        }
        "sleepy" -> {
            closed(37f, false); closed(63f, false); openMouth(3.5f)
            fill(0xFF2C6BED).apply { textSize = 16f; isFakeBoldText = true }
            c.drawText("Z", 78f, 22f, p)
            p.textSize = 11f
            c.drawText("z", 90f, 12f, p)
        }
        "cool" -> {
            c.drawRoundRect(27f, 34f, 47f, 47f, 5f, 5f, fill(ink))
            c.drawRoundRect(53f, 34f, 73f, 47f, 5f, 5f, fill(ink))
            c.drawLine(45f, 37f, 55f, 37f, line(ink, 3f))
            smile(10f)
        }
    }
    return bitmap
}
