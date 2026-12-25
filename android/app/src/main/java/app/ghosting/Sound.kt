package app.ghosting

import uniffi.ghosting_ffi.FileReader
import android.content.Context
import android.graphics.SurfaceTexture
import android.media.MediaDataSource
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.Surface
import android.view.TextureView
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.delay
import java.util.Locale
import kotlin.concurrent.thread
import android.graphics.Bitmap
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.window.SecureFlagPolicy

/** Decrypted sound and video are only ever in memory, a piece at a time: the player reads them from here, not from a file. */
class Piecewise(private val file: FileReader) : MediaDataSource() {
    private val size = file.size().toLong()
    override fun getSize() = size
    override fun readAt(position: Long, buffer: ByteArray, offset: Int, size: Int): Int {
        if (size == 0) return 0
        val part = try { file.read(position.toULong(), size.toUInt()) } catch (e: Exception) { throw java.io.IOException(e) }
        if (part.isEmpty()) return -1
        part.copyInto(buffer, offset)
        return part.size
    }
    override fun close() = file.destroy()
}

fun playTime(ms: Int): String = String.format(Locale.ROOT, "%d:%02d", ms / 60000, ms / 1000 % 60)

/** One sound at a time, whichever message it belongs to. */
class SoundPlayer {
    private var player: MediaPlayer? = null
    var id by mutableStateOf<String?>(null)
        private set
    var playing by mutableStateOf(false)
        private set
    var at by mutableIntStateOf(0)
        private set
    var total by mutableIntStateOf(0)
        private set

    /** Off the main thread. */
    fun prepare(file: FileReader): MediaPlayer = MediaPlayer().apply {
        try {
            setDataSource(Piecewise(file))
            prepare()
        } catch (e: Exception) {
            release()
            throw e
        }
    }

    fun play(id: String, p: MediaPlayer) {
        stop()
        this.id = id
        player = p
        total = p.duration.coerceAtLeast(0)
        p.setOnCompletionListener { if (player === p) stop() }
        p.start()
        playing = true
    }

    fun toggle() {
        val p = player ?: return
        if (playing) p.pause() else p.start()
        playing = !playing
    }

    fun seek(part: Float) {
        player?.seekTo((total * part).toInt())
        tick()
    }

    fun tick() { at = player?.currentPosition ?: 0 }

    fun stop() {
        player?.release()
        player = null
        id = null
        playing = false
        at = 0
        total = 0
    }
}

/** Records a voice message into memory. AAC with ADTS headers can be written to a pipe, so no file is needed. */
class VoiceRecorder(ctx: Context) {
    private val pipe = ParcelFileDescriptor.createPipe()
    private var bytes = ByteArray(0)
    private val reader = thread { bytes = ParcelFileDescriptor.AutoCloseInputStream(pipe[0]).use { it.readBytes() } }
    @Suppress("DEPRECATION")
    private val recorder = if (Build.VERSION.SDK_INT >= 31) MediaRecorder(ctx) else MediaRecorder()
    private val start = SystemClock.elapsedRealtime()

    init {
        try {
            recorder.setAudioSource(MediaRecorder.AudioSource.MIC)
            recorder.setOutputFormat(MediaRecorder.OutputFormat.AAC_ADTS)
            recorder.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            recorder.setAudioChannels(1)
            recorder.setAudioSamplingRate(44100)
            recorder.setAudioEncodingBitRate(48000)
            recorder.setOutputFile(pipe[1].fileDescriptor)
            recorder.prepare()
            recorder.start()
        } catch (e: Exception) {
            finish()
            throw e
        }
    }

    val millis get() = (SystemClock.elapsedRealtime() - start).toInt()
    /** 0..1 */
    fun level() = runCatching { recorder.maxAmplitude / 32767f }.getOrDefault(0f)

    /** Stops the microphone; the recording, or nothing if it was too short. */
    fun finish(): ByteArray? {
        val long = millis > 500
        val ok = runCatching { recorder.stop() }.isSuccess // throws when nothing was recorded yet
        recorder.release()
        pipe[1].close()
        reader.join()
        return bytes.takeIf { ok && long && it.isNotEmpty() }
    }
}

/** 48 kbit/s: far below the size a file may have. */
const val MAX_VOICE_MILLIS = 10 * 60 * 1000

/** What is being looked at once: a photo or a video, never both. */
class Secret(val photo: Bitmap?, val film: FileReader?, val note: String)

/** `note` instead of `onSave`: one to look at once, so nothing can be kept of it and screenshots are blocked. */
@Composable
fun VideoDialog(file: FileReader, onSave: (() -> Unit)?, note: String? = null, onClose: () -> Unit) = Dialog(
    onClose, DialogProperties(usePlatformDefaultWidth = false, securePolicy = if (note != null) SecureFlagPolicy.SecureOn else SecureFlagPolicy.Inherit),
) {
    val player = remember { MediaPlayer() }
    var ready by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf(false) }
    var playing by remember { mutableStateOf(false) }
    var ratio by remember { mutableFloatStateOf(16f / 9f) }
    var at by remember { mutableIntStateOf(0) }
    var total by remember { mutableIntStateOf(0) }
    DisposableEffect(Unit) {
        player.setOnErrorListener { _, _, _ -> failed = true; true }
        player.setOnVideoSizeChangedListener { _, w, h -> if (w > 0 && h > 0) ratio = (w.toFloat() / h).coerceIn(0.1f, 10f) }
        player.setOnPreparedListener { total = it.duration.coerceAtLeast(0); ready = true; it.start(); playing = true }
        player.setOnCompletionListener { playing = false }
        runCatching { player.setDataSource(Piecewise(file)); player.prepareAsync() }.onFailure { failed = true }
        onDispose { player.release() }
    }
    fun toggle() {
        if (!ready || failed) return
        if (playing) player.pause() else player.start()
        playing = !playing
    }
    LaunchedEffect(playing) {
        while (playing) {
            at = player.currentPosition
            delay(100)
        }
        if (ready && !failed) at = player.currentPosition
    }
    Box(Modifier.fillMaxSize().background(Color.Black).safeDrawingPadding(), contentAlignment = Alignment.Center) {
        if (failed) Text(
            tr(if (onSave == null) "Can't play this file" else "Can't play this video. You can save it and open it in another app."), Modifier.padding(32.dp),
            color = Color.White, textAlign = TextAlign.Center,
        ) else AndroidView(
            { ctx ->
                TextureView(ctx).apply {
                    surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                        override fun onSurfaceTextureAvailable(t: SurfaceTexture, w: Int, h: Int) { runCatching { player.setSurface(Surface(t)) } }
                        override fun onSurfaceTextureSizeChanged(t: SurfaceTexture, w: Int, h: Int) {}
                        override fun onSurfaceTextureDestroyed(t: SurfaceTexture): Boolean {
                            runCatching { player.setSurface(null) } // already released when closing
                            return true
                        }
                        override fun onSurfaceTextureUpdated(t: SurfaceTexture) {}
                    }
                }
            },
            Modifier.aspectRatio(ratio).clickable(onClickLabel = tr(if (playing) "Pause" else "Play")) { toggle() },
        )
        if (!ready && !failed) CircularProgressIndicator(color = Color.White)
        Row(Modifier.fillMaxWidth().align(Alignment.TopCenter).padding(8.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            IconButton(onClose) { Icon(Icons.Outlined.Close, tr("Close"), tint = Color.White) }
            if (note != null) Text(note, Modifier.weight(1f), color = Color.White, style = MaterialTheme.typography.labelLarge)
            if (onSave != null) IconButton(onSave) { Icon(Icons.Outlined.Download, tr("Save"), tint = Color.White) }
        }
        if (ready && !failed) Row(Modifier.fillMaxWidth().align(Alignment.BottomCenter).padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(::toggle) { Icon(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, tr(if (playing) "Pause" else "Play"), tint = Color.White) }
            Slider(
                if (total > 0) at / total.toFloat() else 0f, { at = (it * total).toInt(); player.seekTo(at.toLong(), MediaPlayer.SEEK_CLOSEST) },
                Modifier.weight(1f).padding(horizontal = 8.dp), enabled = total > 0,
            )
            Text("${playTime(at)} / ${playTime(total)}", color = Color.White)
        }
    }
}
