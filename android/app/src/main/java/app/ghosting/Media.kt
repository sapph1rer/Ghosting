package app.ghosting

import uniffi.ghosting_ffi.FileReader
import android.media.MediaMetadataRetriever
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.graphics.Paint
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

/** Small enough for a report (`proto::desk::MAX_PICTURE`), and without metadata. */
fun reportPicture(f: PickedFile): ByteArray {
    val b = uprightPhoto(f.bytes) ?: error(tr("Couldn't read the file"))
    return listOf(1600, 1200, 900, 600).firstNotNullOfOrNull { side ->
        val k = minOf(1f, side.toFloat() / maxOf(b.width, b.height))
        val flat = Bitmap.createBitmap((b.width * k).toInt().coerceAtLeast(1), (b.height * k).toInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
        Canvas(flat).run {
            drawColor(android.graphics.Color.WHITE)
            drawBitmap(b, null, android.graphics.Rect(0, 0, flat.width, flat.height), Paint(Paint.FILTER_BITMAP_FLAG))
        }
        ByteArrayOutputStream().also { flat.compress(Bitmap.CompressFormat.JPEG, 80, it) }.toByteArray().takeIf { it.size <= 370_000 }
    } ?: error(tr("These pictures are too big"))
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

// ---------- stickers: the same files as on the PC, from assets/stickers ----------

val STICKERS = listOf("boo", "wink", "love", "laugh", "sad", "surprised")

fun stickerPng(mood: String): ByteArray = object {}.javaClass.getResourceAsStream("/$mood.png")!!.use { it.readBytes() }

fun stickerBitmap(mood: String): Bitmap = stickerPng(mood).let { BitmapFactory.decodeByteArray(it, 0, it.size) }
