package app.ghosting

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.SurfaceTexture
import android.media.MediaDataSource
import android.media.MediaPlayer
import android.os.Build
import android.os.ParcelFileDescriptor
import android.system.Os
import android.view.OrientationEventListener
import android.view.Surface
import android.view.TextureView
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.FocusMeteringAction
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCaptureException
import androidx.camera.core.ImageProxy
import androidx.camera.core.MirrorMode
import androidx.camera.core.Preview
import androidx.camera.core.ZoomState
import androidx.camera.core.resolutionselector.AspectRatioStrategy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.extensions.ExtensionMode
import androidx.camera.extensions.ExtensionsManager
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.video.FallbackStrategy
import androidx.camera.video.FileDescriptorOutputOptions
import androidx.camera.video.Quality
import androidx.camera.video.QualitySelector
import androidx.camera.video.Recorder
import androidx.camera.video.Recording
import androidx.camera.video.VideoCapture
import androidx.camera.video.VideoRecordEvent
import androidx.camera.view.PreviewView
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.Cameraswitch
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.FlashAuto
import androidx.compose.material.icons.filled.FlashOff
import androidx.compose.material.icons.filled.FlashOn
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.outlined.Bedtime
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.content.ContextCompat
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.Observer
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.common.util.concurrent.ListenableFuture
import java.io.File
import java.util.Locale
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull

/** A minute at this rate stays well below the biggest file that can be sent. */
private const val MAX_CLIP_MILLIS = 60_000L
private const val CLIP_BITS = 6_000_000
private const val MAX_CLIP_BYTES = 95L shl 20

private suspend fun <T> ListenableFuture<T>.done(ctx: Context): T =
    suspendCancellableCoroutine { c -> addListener({ c.resumeWith(runCatching { get() }) }, ContextCompat.getMainExecutor(ctx)) }

/** Room for a recording that no other app or file manager can see, gone when it is closed. */
private fun clipRoom(ctx: Context): ParcelFileDescriptor {
    if (Build.VERSION.SDK_INT >= 30) runCatching {
        val fd = Os.memfd_create("clip", 0) // in memory
        return ParcelFileDescriptor.dup(fd).also { Os.close(fd) }
    }
    // Older phones: a file without a name, so nothing is left behind even after a crash.
    val f = File.createTempFile("clip", null, ctx.cacheDir)
    return ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_WRITE).also { f.delete() }
}

/** The camera itself: what is connected to it and how far it zooms. */
@Stable
private class Shooter(private val ctx: Context) {
    val view = PreviewView(ctx).apply {
        scaleType = PreviewView.ScaleType.FILL_CENTER
        // TextureView: a SurfaceView can stay black inside a dialog window.
        implementationMode = PreviewView.ImplementationMode.COMPATIBLE
    }
    var camera by mutableStateOf<Camera?>(null)
        private set
    var hasNight by mutableStateOf(false)
        private set
    /** The widest this side of the phone can do; the phone maker's processing may not reach it. */
    var widest by mutableFloatStateOf(1f)
        private set
    private var capture: ImageCapture? = null
    private var video: VideoCapture<Recorder>? = null
    private var recording: Recording? = null
    /** Surface.ROTATION_*, from how the phone is held, also when the screen doesn't turn. */
    var rotation = Surface.ROTATION_0
        set(v) {
            field = v
            capture?.targetRotation = v
            if (recording == null) video?.targetRotation = v
        }

    private fun sizes(ratio: AspectRatioStrategy) =
        ResolutionSelector.Builder().setAspectRatioStrategy(ratio).setResolutionStrategy(ResolutionStrategy.HIGHEST_AVAILABLE_STRATEGY)

    /**
     * Photos and video are connected one at a time: all at once, many phones shrink the photo.
     * `plain`: without the phone maker's processing.
     */
    suspend fun bind(owner: LifecycleOwner, front: Boolean, filming: Boolean, night: Boolean, plain: Boolean) {
        val provider = ProcessCameraProvider.getInstance(ctx).done(ctx)
        provider.unbindAll()
        camera = null
        val wanted = if (front) CameraSelector.DEFAULT_FRONT_CAMERA else CameraSelector.DEFAULT_BACK_CAMERA
        val other = if (front) CameraSelector.DEFAULT_BACK_CAMERA else CameraSelector.DEFAULT_FRONT_CAMERA
        val side = if (provider.hasCamera(wanted)) wanted else other
        widest = runCatching { provider.getCameraInfo(side).zoomState.value?.minZoomRatio }.getOrNull() ?: 1f
        val preview = { ratio: AspectRatioStrategy ->
            Preview.Builder().setResolutionSelector(ResolutionSelector.Builder().setAspectRatioStrategy(ratio).build()).build().also { it.surfaceProvider = view.surfaceProvider }
        }
        if (filming) {
            val recorder = Recorder.Builder()
                .setQualitySelector(QualitySelector.from(Quality.FHD, FallbackStrategy.lowerQualityOrHigherThan(Quality.FHD)))
                .setTargetVideoEncodingBitRate(CLIP_BITS).build()
            val steady = runCatching { Recorder.getVideoCapabilities(provider.getCameraInfo(side)).isStabilizationSupported }.getOrDefault(false)
            fun film(steady: Boolean) = VideoCapture.Builder(recorder).setMirrorMode(MirrorMode.MIRROR_MODE_ON_FRONT_ONLY)
                .setVideoStabilizationEnabled(steady).setTargetRotation(rotation).build().also { video = it }
            val wide = AspectRatioStrategy.RATIO_16_9_FALLBACK_AUTO_STRATEGY
            camera = runCatching { provider.bindToLifecycle(owner, side, preview(wide), film(steady)) }.getOrElse {
                if (!steady) throw it
                provider.unbindAll()
                provider.bindToLifecycle(owner, side, preview(wide), film(false))
            }
            return
        }
        // What the built-in camera app does with several shots at once (HDR, less noise), where the maker offers it.
        val makers = runCatching { ExtensionsManager.getInstanceAsync(ctx, provider).done(ctx) }.getOrElse { if (it is CancellationException) throw it else null }
        fun has(mode: Int) = makers != null && runCatching { makers.isExtensionAvailable(side, mode) }.getOrDefault(false)
        hasNight = has(ExtensionMode.NIGHT)
        val mode = when {
            plain -> null
            night && hasNight -> ExtensionMode.NIGHT
            else -> listOf(ExtensionMode.AUTO, ExtensionMode.HDR).firstOrNull(::has)
        }
        fun photo() = ImageCapture.Builder().setCaptureMode(ImageCapture.CAPTURE_MODE_MAXIMIZE_QUALITY)
            .setResolutionSelector(sizes(AspectRatioStrategy.RATIO_4_3_FALLBACK_AUTO_STRATEGY).build())
            .setTargetRotation(rotation).build().also { capture = it }
        val std = AspectRatioStrategy.RATIO_4_3_FALLBACK_AUTO_STRATEGY
        camera = mode?.let { m ->
            runCatching { provider.bindToLifecycle(owner, makers!!.getExtensionEnabledCameraSelector(side, m), preview(std), photo()) }.getOrElse { provider.unbindAll(); null }
        } ?: provider.bindToLifecycle(owner, side, preview(std), photo())
    }

    fun release() {
        recording?.stop()
        runCatching { ProcessCameraProvider.getInstance(ctx).get().unbindAll() }
        camera = null
    }

    /** `flash`: 0 off, 1 when it is dark, 2 on. */
    fun shoot(flash: Int, onOpen: () -> Unit, onDone: (ByteArray?, Int) -> Unit) {
        val c = capture ?: return onDone(null, 0)
        val selfie = camera?.cameraInfo?.lensFacing == CameraSelector.LENS_FACING_FRONT
        // A selfie camera has no lamp: the screen lights up instead.
        val lit = if (selfie && camera?.cameraInfo?.hasFlashUnit() != true) { if (flash > 0 && view.screenFlash != null) ImageCapture.FLASH_MODE_SCREEN else ImageCapture.FLASH_MODE_OFF }
        else listOf(ImageCapture.FLASH_MODE_OFF, ImageCapture.FLASH_MODE_AUTO, ImageCapture.FLASH_MODE_ON)[flash]
        runCatching {
            c.screenFlash = view.screenFlash
            c.flashMode = lit
            c.takePicture(ContextCompat.getMainExecutor(ctx), object : ImageCapture.OnImageCapturedCallback() {
                override fun onCaptureStarted() = onOpen()
                override fun onCaptureSuccess(image: ImageProxy) {
                    val degrees = image.imageInfo.rotationDegrees
                    val bytes = image.use { val b = it.planes[0].buffer; ByteArray(b.remaining()).also(b::get) }
                    onDone(bytes, degrees)
                }
                override fun onError(e: ImageCaptureException) = onDone(null, 0)
            })
        }.onFailure { onDone(null, 0) }
    }

    /** `onEnd` gets the recording, or nothing if there is none worth keeping. */
    @SuppressLint("MissingPermission")
    fun film(sound: Boolean, onTime: (Long) -> Unit, onEnd: (ParcelFileDescriptor?, Boolean) -> Unit) {
        val v = video ?: return onEnd(null, true)
        val room = clipRoom(ctx)
        runCatching {
            val out = FileDescriptorOutputOptions.Builder(room).setDurationLimitMillis(MAX_CLIP_MILLIS).setFileSizeLimit(MAX_CLIP_BYTES).build()
            recording = v.output.prepareRecording(ctx, out).run { if (sound) withAudioEnabled() else this }.start(ContextCompat.getMainExecutor(ctx)) { e ->
                val millis = e.recordingStats.recordedDurationNanos / 1_000_000
                onTime(millis)
                if (e is VideoRecordEvent.Finalize) {
                    recording = null
                    val whole = e.error in listOf(
                        VideoRecordEvent.Finalize.ERROR_NONE, VideoRecordEvent.Finalize.ERROR_DURATION_LIMIT_REACHED,
                        VideoRecordEvent.Finalize.ERROR_FILE_SIZE_LIMIT_REACHED, VideoRecordEvent.Finalize.ERROR_SOURCE_INACTIVE,
                    )
                    if (whole && millis > 400) onEnd(room, false)
                    else { room.close(); onEnd(null, !whole && e.error != VideoRecordEvent.Finalize.ERROR_NO_VALID_DATA) }
                }
            }
        }.onFailure { room.close(); onEnd(null, true) }
    }

    fun stop() { recording?.stop() }
    fun torch(on: Boolean) { camera?.takeIf { it.cameraInfo.hasFlashUnit() }?.cameraControl?.enableTorch(on) }
    fun zoom(to: Float) { camera?.cameraControl?.setZoomRatio(to) }
    fun focus(at: Offset) { camera?.cameraControl?.startFocusAndMetering(FocusMeteringAction.Builder(view.meteringPointFactory.createPoint(at.x, at.y)).build()) }
}

/**
 * Full-screen camera: tap for a photo, hold for a video, or take one from the gallery; then decorate and send.
 * Nothing is ever written to the gallery. `onClip` gets the recording and closes it. `once`: offer to have it looked at only once or twice.
 */
@Composable
fun CameraDialog(onDismiss: () -> Unit, onSend: (PickedFile, Int) -> Unit, once: Boolean = true, onClip: (ParcelFileDescriptor, Int) -> Unit) =
    Dialog(onDismiss, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val ctx = LocalContext.current
        var granted by remember { mutableStateOf(ContextCompat.checkSelfPermission(ctx, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) }
        val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted = it }
        var shot by remember { mutableStateOf<Bitmap?>(null) }
        var clip by remember { mutableStateOf<ParcelFileDescriptor?>(null) }
        var error by remember { mutableStateOf<String?>(null) }
        val scope = rememberCoroutineScope()
        val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
            if (uri == null) return@rememberLauncherForActivityResult
            val film = ctx.contentResolver.getType(uri)?.startsWith("video/") == true
            scope.launch {
                if (film) bg { ctx.contentResolver.openFileDescriptor(uri, "r")!! }.onSuccess { clip = it }.onFailure { error = tr("Couldn't read the file") }
                else bg { uprightPhoto(readPicked(ctx, uri).bytes)!! }.onSuccess { shot = it }.onFailure { error = tr("Couldn't read the file") }
            }
        }
        val gallery = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }
        LaunchedEffect(Unit) { if (!granted) permission.launch(Manifest.permission.CAMERA) }
        LaunchedEffect(error) { if (error != null) { delay(3000); error = null } }
        DisposableEffect(Unit) { onDispose { clip?.close() } }

        Box(Modifier.fillMaxSize().background(Color.Black)) {
            AnimatedContent(
                shot ?: clip, contentAlignment = Alignment.Center, label = "camera",
                transitionSpec = {
                    if (targetState != null) fadeIn(tween(220)) + scaleIn(tween(320, easing = FastOutSlowInEasing), 0.92f) togetherWith fadeOut(tween(160))
                    else fadeIn(tween(220)) togetherWith fadeOut(tween(200)) + scaleOut(tween(260), 0.92f)
                },
            ) { got ->
                when (got) {
                    is Bitmap -> PhotoEditor(got, { shot = null }, onSend, once)
                    is ParcelFileDescriptor -> ClipReview(got, { clip = null; got.close() }, once) { looks -> clip = null; onClip(got, looks) }
                    else -> if (granted) Finder(gallery, onDismiss, { shot = it }, { clip = it }) { error = it }
                    else Column(Modifier.fillMaxSize().padding(32.dp), Arrangement.spacedBy(16.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
                        Text(tr("Camera access is needed to take photos. Photos are never saved to the gallery."), color = Color.White, textAlign = TextAlign.Center)
                        Button({ permission.launch(Manifest.permission.CAMERA) }) { Text(tr("Allow camera")) }
                        Button(gallery, colors = glass()) { Text(tr("From gallery")) }
                    }
                }
            }
            if (!granted && shot == null && clip == null) GlassButton(Icons.Filled.Close, tr("Close"), Modifier.statusBarsPadding().padding(12.dp), onClick = onDismiss)
            AnimatedVisibility(error != null, Modifier.align(Alignment.Center), fadeIn(), fadeOut()) {
                var last by remember { mutableStateOf("") }
                error?.let { last = it }
                Text(last, Modifier.background(Color.Black.copy(alpha = 0.7f), CircleShape).padding(20.dp, 12.dp), color = Color.White)
            }
        }
    }

@Composable
fun glass() = ButtonDefaults.buttonColors(containerColor = Color.White.copy(alpha = 0.16f), contentColor = Color.White)

/** A round button over a picture. */
@Composable
fun GlassButton(icon: ImageVector, label: String, modifier: Modifier = Modifier, on: Boolean = false, turn: Float = 0f, enabled: Boolean = true, onClick: () -> Unit) {
    val back by animateColorAsState(if (on) Color.White else Color.Black.copy(alpha = 0.42f), label = "glass")
    val ink by animateColorAsState(if (on) Color.Black else Color.White, label = "ink")
    Box(modifier.size(46.dp).clip(CircleShape).background(back).clickable(enabled, label, Role.Button, onClick = onClick), Alignment.Center) {
        AnimatedContent(icon, transitionSpec = { fadeIn() + scaleIn(initialScale = 0.5f) togetherWith fadeOut() + scaleOut(targetScale = 0.5f) }, label = "icon") {
            Icon(it, label, Modifier.graphicsLayer { rotationZ = turn; alpha = if (enabled) 1f else 0.4f }, tint = ink)
        }
    }
}

/** The live picture and everything around it. */
@Composable
private fun Finder(onGallery: () -> Unit, onClose: () -> Unit, onPhoto: (Bitmap) -> Unit, onClip: (ParcelFileDescriptor) -> Unit, onError: (String) -> Unit) {
    val ctx = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val cam = remember { Shooter(ctx) }
    var front by remember { mutableStateOf(false) }
    var flash by remember { mutableIntStateOf(0) }
    var night by remember { mutableStateOf(false) }
    var plain by remember { mutableStateOf(false) }
    var filming by remember { mutableStateOf(false) }
    var holding by remember { mutableStateOf(false) }
    var running by remember { mutableStateOf(false) }
    var millis by remember { mutableStateOf(0L) }
    var busy by remember { mutableStateOf(false) }
    var slow by remember { mutableStateOf(false) }
    var gone by remember { mutableStateOf(false) }
    var streaming by remember { mutableStateOf(false) }
    var frozen by remember { mutableStateOf<Bitmap?>(null) }
    var ratio by remember { mutableFloatStateOf(1f) }
    var least by remember { mutableFloatStateOf(1f) }
    var most by remember { mutableFloatStateOf(1f) }
    /** To zoom to after the camera was connected anew. */
    var later by remember { mutableStateOf<Float?>(null) }
    /** Where the zoom strip is being dragged to. */
    var aim by remember { mutableStateOf<Float?>(null) }
    var askedMic by remember { mutableStateOf(false) }
    fun hears() = ContextCompat.checkSelfPermission(ctx, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
    val mic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { onError(tr("Hold again to record")) }
    val blink = remember { Animatable(0f) }
    val flip = remember { Animatable(0f) }
    val intro = remember { Animatable(0f) }
    LaunchedEffect(Unit) { intro.animateTo(1f, spring(0.75f, Spring.StiffnessMediumLow)) }

    val window = (LocalView.current.parent as? DialogWindowProvider)?.window
    DisposableEffect(Unit) {
        cam.view.setScreenFlashWindow(window)
        val turned = object : OrientationEventListener(ctx) {
            override fun onOrientationChanged(degrees: Int) {
                if (degrees == ORIENTATION_UNKNOWN) return
                cam.rotation = when (degrees) { in 45..134 -> Surface.ROTATION_270; in 135..224 -> Surface.ROTATION_180; in 225..314 -> Surface.ROTATION_90; else -> Surface.ROTATION_0 }
            }
        }
        turned.enable()
        val seen = Observer<PreviewView.StreamState> { streaming = it == PreviewView.StreamState.STREAMING }
        cam.view.previewStreamState.observe(owner, seen)
        onDispose {
            gone = true
            turned.disable()
            cam.view.previewStreamState.removeObserver(seen)
            cam.release()
        }
    }
    DisposableEffect(cam.camera) {
        val state = cam.camera?.cameraInfo?.zoomState
        val seen = Observer<ZoomState> { ratio = it.zoomRatio; least = it.minZoomRatio; most = it.maxZoomRatio }
        state?.observe(owner, seen)
        onDispose { state?.removeObserver(seen) }
    }
    LaunchedEffect(front, filming, night, plain) {
        try {
            // The last picture stays while the camera is connected anew.
            if (cam.camera != null) frozen = cam.view.bitmap
            val same = ratio.takeIf { filming }
            cam.bind(owner, front, filming, night, plain)
            (later ?: same)?.let(cam::zoom) // it may have been dragged on meanwhile
            later = null
            if (filming) {
                if (!holding) { filming = false; onError(tr("Hold longer for a video")); return@LaunchedEffect }
                if (flash == 2 || flash == 1 && night) cam.torch(true)
                millis = 0
                running = true
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                cam.film(hears(), { millis = it }) { fd, failed ->
                    running = false
                    if (gone) fd?.close()
                    else if (fd != null) onClip(fd)
                    else { filming = false; onError(tr(if (failed) "Couldn't record the video" else "Hold longer for a video")) }
                }
            }
            delay(150) // the old picture still counts as streaming for a moment
            withTimeoutOrNull(3000) { snapshotFlow { streaming }.first { it } }
            frozen = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            frozen = null
            onError(tr("Couldn't open the camera"))
        }
    }
    var zooming by remember { mutableStateOf<Job?>(null) }
    fun zoomTo(z: Float) {
        zooming?.cancel()
        if (z < least - 0.01f) { later = z; plain = true; return }
        if (plain && z >= 1f) { later = z; plain = false; return }
        zooming = scope.launch { animate(ratio, z.coerceIn(least, most), animationSpec = tween(280, easing = FastOutSlowInEasing)) { v, _ -> cam.zoom(v) } }
    }
    fun slide(by: Float) {
        zooming?.cancel()
        val z = ((aim ?: ratio) * by).coerceIn(minOf(least, cam.widest), most)
        aim = z
        if (later != null) later = z
        else if (z < least - 0.01f) { later = z; plain = true }
        else cam.zoom(z)
    }
    fun pinch(by: Float) { zooming?.cancel(); cam.zoom((ratio * by).coerceIn(least, most)) }
    fun shoot() {
        if (busy || filming || cam.camera == null) return
        busy = true
        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        val waiting = scope.launch { delay(900); slow = true }
        val mirror = front
        cam.shoot(flash, { scope.launch { blink.snapTo(1f); blink.animateTo(0f, tween(260)) } }) { bytes, degrees ->
            scope.launch {
                val photo = bytes?.let { bg { cameraPhoto(it, degrees, mirror) }.getOrNull() }
                waiting.cancel()
                slow = false
                busy = false
                if (photo != null) onPhoto(photo) else onError(tr("Couldn't take the photo"))
            }
        }
    }
    fun hold() {
        if (busy || filming) return
        if (!hears() && !askedMic) { askedMic = true; mic.launch(Manifest.permission.RECORD_AUDIO); return }
        holding = true
        filming = true
    }
    fun letGo() { holding = false; if (running) cam.stop() }

    var focus by remember { mutableStateOf<Offset?>(null) }
    var focusAt by remember { mutableIntStateOf(0) }
    val shape by animateFloatAsState(if (filming) 9f / 16f else 3f / 4f, tween(320, easing = FastOutSlowInEasing), label = "shape")
    Box(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Box(Modifier.fillMaxWidth().align(Alignment.TopCenter).padding(top = 64.dp * (1 - ((3f / 4f - shape) / (3f / 4f - 9f / 16f)))), Alignment.TopCenter) {
            Box(
                Modifier.aspectRatio(shape, matchHeightConstraintsFirst = LocalContext.current.resources.configuration.run { screenWidthDp > screenHeightDp })
                    .graphicsLayer {
                        val v = flip.value
                        rotationY = if (v < 90f) v else v - 180f
                        cameraDistance = 14f * density
                        scaleX = 1f - 0.08f * (1f - abs(v - 90f) / 90f)
                        scaleY = scaleX
                    }
                    .clip(RoundedCornerShape(26.dp)),
            ) {
                AndroidView({ cam.view }, Modifier.fillMaxSize())
                AnimatedVisibility(frozen != null, Modifier.matchParentSize(), EnterTransition.None, fadeOut(tween(260))) {
                    var last by remember { mutableStateOf<Bitmap?>(null) }
                    frozen?.let { last = it }
                    last?.let { Image(it.asImageBitmap(), null, Modifier.fillMaxSize().then(if (filming) Modifier else Modifier.blur(18.dp)), contentScale = ContentScale.Crop) }
                }
                Box(
                    Modifier.matchParentSize()
                        .pointerInput(Unit) { detectTapGestures(onDoubleTap = { if (!filming && !busy) { front = !front; night = false; plain = false; scope.launch { flip.snapTo(0f); flip.animateTo(180f, tween(460, easing = FastOutSlowInEasing)); flip.snapTo(0f) } } }) { focus = it; focusAt++; cam.focus(it) } }
                        .pointerInput(Unit) { detectTransformGestures { _, _, by, _ -> if (by != 1f) pinch(by) } },
                )
                focus?.let { FocusRing(it, focusAt) { focus = null } }
                Box(Modifier.matchParentSize().graphicsLayer { alpha = blink.value }.background(Color.Black))
                Column(Modifier.align(Alignment.BottomCenter).padding(bottom = 14.dp), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
                    AnimatedVisibility(slow, enter = fadeIn(), exit = fadeOut()) { Text(tr("Hold still…"), Modifier.background(Color.Black.copy(alpha = 0.5f), CircleShape).padding(16.dp, 8.dp), color = Color.White) }
                    AnimatedVisibility(!filming && (cam.camera != null || aim != null), enter = fadeIn(), exit = fadeOut()) {
                        Zooms(aim ?: ratio, minOf(least, cam.widest), most, ::zoomTo, ::slide) {
                            // Back to the phone maker's processing where it reaches.
                            if (plain && later == null && (aim ?: 0f) >= 1f) { later = aim; plain = false }
                            aim = null
                        }
                    }
                }
            }
        }
        // Above the picture
        Row(Modifier.fillMaxWidth().padding(12.dp).graphicsLayer { translationY = (intro.value - 1f) * 80.dp.toPx(); alpha = intro.value.coerceIn(0f, 1f) }, Arrangement.SpaceBetween, Alignment.CenterVertically) {
            AnimatedVisibility(!filming, enter = fadeIn(), exit = fadeOut()) { GlassButton(Icons.Filled.Close, tr("Close"), onClick = onClose) }
            AnimatedVisibility(running, enter = fadeIn() + scaleIn(), exit = fadeOut()) { Clock(millis) }
            AnimatedVisibility(!filming, enter = fadeIn(), exit = fadeOut()) {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (cam.hasNight) GlassButton(if (night) Icons.Filled.Bedtime else Icons.Outlined.Bedtime, tr("Night"), on = night) { night = !night; plain = false }
                    GlassButton(
                        listOf(Icons.Filled.FlashOff, Icons.Filled.FlashAuto, Icons.Filled.FlashOn)[flash],
                        tr("Flash") + ": " + tr(listOf("Off", "Automatic", "On")[flash]), on = flash == 2,
                    ) { flash = (flash + 1) % 3 }
                }
            }
        }
        Column(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(bottom = 26.dp).graphicsLayer { translationY = (1f - intro.value) * 160.dp.toPx() },
            Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally,
        ) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly, Alignment.CenterVertically) {
                val side by animateFloatAsState(if (filming) 0f else 1f, label = "side")
                GlassButton(Icons.Filled.PhotoLibrary, tr("From gallery"), Modifier.graphicsLayer { scaleX = side; scaleY = side }.size(54.dp).background(Color.White.copy(alpha = 0.12f), CircleShape), enabled = !filming && !busy, onClick = onGallery)
                Shutter(running, filming, busy, millis / MAX_CLIP_MILLIS.toFloat(), ::shoot, ::hold, { pinch(it) }, ::letGo)
                val turn by animateFloatAsState(if (front) 180f else 0f, spring(0.6f, Spring.StiffnessLow), label = "turn")
                GlassButton(Icons.Filled.Cameraswitch, tr("Switch camera"), Modifier.graphicsLayer { scaleX = side; scaleY = side }.size(54.dp).background(Color.White.copy(alpha = 0.12f), CircleShape), turn = turn, enabled = !filming && !busy) {
                    front = !front; night = false; plain = false
                    scope.launch { flip.snapTo(0f); flip.animateTo(180f, tween(460, easing = FastOutSlowInEasing)); flip.snapTo(0f) }
                }
            }
            val hint by animateFloatAsState(if (filming) 0f else 0.7f, label = "hint")
            Text(tr("Take a photo, hold for a video"), Modifier.graphicsLayer { alpha = hint }, color = Color.White, style = MaterialTheme.typography.labelMedium)
        }
    }
}

/** Where it focuses: a ring that settles and fades. */
@Composable
private fun FocusRing(at: Offset, key: Int, onGone: () -> Unit) {
    val k = remember { Animatable(0f) }
    LaunchedEffect(key) { k.snapTo(0f); k.animateTo(1f, spring(0.55f, Spring.StiffnessMediumLow)); delay(700); k.animateTo(2f, tween(200)); onGone() }
    Box(
        Modifier.offset { IntOffset((at.x - 36.dp.toPx()).roundToInt(), (at.y - 36.dp.toPx()).roundToInt()) }.size(72.dp)
            .graphicsLayer { val v = k.value.coerceAtMost(1.2f); scaleX = 1.5f - 0.5f * v; scaleY = scaleX; alpha = (2f - k.value).coerceIn(0f, 1f) }
            .border(2.dp, Color(0xFFFFD54A), CircleShape),
    )
}

/** Steps to jump to; the nearest one shows the exact zoom. Hold it or drag along it for anything between. */
@Composable
private fun Zooms(now: Float, least: Float, most: Float, onPick: (Float) -> Unit, onSlide: (Float) -> Unit, onEnd: () -> Unit) {
    val steps = listOf(least, 1f, 2f, 5f).filter { it in least..most }.distinct()
    if (steps.size < 2) return
    val current = steps.lastOrNull { it <= now + 0.05f } ?: steps.first()
    fun label(z: Float) = String.format(Locale.ROOT, if (abs(z - z.roundToInt()) < 0.05f) "%.0f" else "%.1f", z)
    val haptic = LocalHapticFeedback.current
    var held by remember { mutableStateOf(false) }
    val slide by rememberUpdatedState(onSlide)
    val end by rememberUpdatedState(onEnd)
    val reach by rememberUpdatedState(ln(most / least))
    LaunchedEffect(current) { if (held) haptic.performHapticFeedback(HapticFeedbackType.SegmentTick) }
    Box(
        // As wide as the scale from the start: a box that grows would move under the finger.
        Modifier.size(280.dp, 58.dp).pointerInput(Unit) {
            awaitEachGesture {
                // Before the steps get it: a tap is still theirs, a hold or a drag is not.
                val first = awaitFirstDown(false, PointerEventPass.Initial)
                var x = first.position.x
                var ended = false
                withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
                    while (true) {
                        val c = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == first.id }
                        if (c == null || !c.pressed) { ended = true; break }
                        if (abs(c.position.x - first.position.x) > viewConfiguration.touchSlop) { x = c.position.x; c.consume(); break }
                    }
                }
                if (ended) return@awaitEachGesture
                held = true
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                try {
                    do {
                        val c = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == first.id } ?: break
                        if (c.pressed && c.position.x != x) slide(exp((c.position.x - x) / (size.width - 2 * RULER.toPx()) * reach))
                        x = c.position.x
                        c.consume()
                    } while (c.pressed)
                } finally {
                    held = false
                    end()
                }
            }
        },
        Alignment.Center,
    ) {
        AnimatedContent(held, transitionSpec = { fadeIn(tween(140)) + scaleIn(tween(200), 0.8f) togetherWith fadeOut(tween(120)) }, contentAlignment = Alignment.Center, label = "zooms") { wide ->
            if (wide) Ruler(now, least, most, steps, label(now) + "×", ::label)
            else Row(Modifier.background(Color.Black.copy(alpha = 0.35f), CircleShape).padding(4.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                steps.forEach { z ->
                    val on = z == current
                    val size by animateFloatAsState(if (on) 42f else 34f, spring(0.6f, Spring.StiffnessMedium), label = "zoom")
                    val back by animateColorAsState(if (on) Color.Black.copy(alpha = 0.6f) else Color.Transparent, label = "zoom")
                    Box(Modifier.size(size.dp).clip(CircleShape).background(back).clickable(onClickLabel = label(z) + "×") { onPick(z) }, Alignment.Center) {
                        Text(if (on) label(now) + "×" else label(z), color = if (on) Color(0xFFFFD54A) else Color.White, fontSize = 13.sp, lineHeight = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                    }
                }
            }
        }
    }
}

/** Left free at both ends of the scale. */
private val RULER = 24.dp

/** The whole reach as a scale, twice as close always being the same way along it. */
@Composable
private fun Ruler(now: Float, least: Float, most: Float, steps: List<Float>, exact: String, label: (Float) -> String) {
    val words = rememberTextMeasurer()
    val style = TextStyle(Color.White, 12.sp, FontWeight.SemiBold)
    Canvas(Modifier.size(280.dp, 58.dp).background(Color.Black.copy(alpha = 0.45f), RoundedCornerShape(29.dp))) {
        val from = RULER.toPx()
        val way = size.width - 2 * from
        fun x(z: Float) = from + way * ln(z / least) / ln(most / least)
        val base = size.height - 13.dp.toPx()
        for (i in 0..40) {
            val at = from + way * i / 40
            drawLine(Color.White.copy(alpha = 0.4f), Offset(at, base - 5.dp.toPx()), Offset(at, base), 1.dp.toPx())
        }
        val here = x(now.coerceIn(least, most))
        steps.forEach {
            drawLine(Color.White, Offset(x(it), base - 9.dp.toPx()), Offset(x(it), base), 1.5.dp.toPx())
            val t = words.measure(label(it), style)
            val alpha = ((abs(x(it) - here) - 14.dp.toPx()) / 10.dp.toPx()).coerceIn(0f, 1f) // makes room for the exact one
            drawText(t, topLeft = Offset(x(it) - t.size.width / 2, 12.dp.toPx()), alpha = alpha)
        }
        drawLine(Color(0xFFFFD54A), Offset(here, base - 14.dp.toPx()), Offset(here, base + 3.dp.toPx()), 3.dp.toPx(), StrokeCap.Round)
        val t = words.measure(exact, style.copy(color = Color(0xFFFFD54A), fontSize = 15.sp, fontWeight = FontWeight.Bold))
        drawText(t, topLeft = Offset((here - t.size.width / 2).coerceIn(10.dp.toPx(), size.width - t.size.width - 10.dp.toPx()), 8.dp.toPx()))
    }
}

/** How long it has been recording. */
@Composable
private fun Clock(millis: Long) = Row(
    Modifier.height(46.dp).background(Color(0xFFE5484D), CircleShape).padding(horizontal = 18.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
) {
    val beat by rememberInfiniteTransition(label = "rec").animateFloat(1f, 0.2f, infiniteRepeatable(tween(600), RepeatMode.Reverse), label = "beat")
    Box(Modifier.size(9.dp).graphicsLayer { alpha = beat }.background(Color.White, CircleShape))
    Text(playTime(millis.toInt()), Modifier.widthIn(min = 36.dp), color = Color.White, fontWeight = FontWeight.SemiBold)
}

/** Tap: a photo. Hold: a video until it is let go, sliding up zooms in. */
@Composable
private fun Shutter(running: Boolean, filming: Boolean, busy: Boolean, part: Float, onTap: () -> Unit, onHold: () -> Unit, onZoom: (Float) -> Unit, onRelease: () -> Unit) {
    val tap by rememberUpdatedState(onTap)
    val hold by rememberUpdatedState(onHold)
    val zoom by rememberUpdatedState(onZoom)
    val release by rememberUpdatedState(onRelease)
    var down by remember { mutableStateOf(false) }
    val springy = spring<Float>(0.55f, Spring.StiffnessMedium)
    val outer by animateFloatAsState(if (filming) 1.22f else if (down) 1.06f else 1f, springy, label = "outer")
    val inner by animateFloatAsState(if (filming) 0.42f else if (busy) 0.6f else if (down) 0.68f else 0.8f, springy, label = "inner")
    val round by animateFloatAsState(if (filming) 0.3f else 1f, tween(240), label = "round")
    val ink by animateColorAsState(if (filming) Color(0xFFE5484D) else Color.White, tween(200), label = "ink")
    val spin by rememberInfiniteTransition(label = "busy").animateFloat(0f, 360f, infiniteRepeatable(tween(900)), label = "spin")
    Canvas(
        Modifier.size(86.dp).graphicsLayer { scaleX = outer; scaleY = outer }
            .semantics {
                role = Role.Button
                contentDescription = tr("Take photo")
                onClick { tap(); true }
                onLongClick(tr("Record a video")) { if (filming) release() else hold(); true }
            }
            .pointerInput(Unit) {
                awaitEachGesture {
                    val first = awaitFirstDown()
                    down = true
                    var ended = false
                    val up = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) { waitForUpOrCancellation().also { ended = true } }
                    if (ended) {
                        down = false
                        if (up != null) tap()
                        return@awaitEachGesture
                    }
                    hold()
                    var y = first.position.y
                    do {
                        val c = awaitPointerEvent().changes.firstOrNull { it.id == first.id } ?: break
                        // Twice as close for every 90 dp upwards.
                        if (c.pressed && c.position.y != y) zoom(Math.pow(2.0, ((y - c.position.y) / 90.dp.toPx()).toDouble()).toFloat())
                        y = c.position.y
                        c.consume()
                    } while (c.pressed)
                    down = false
                    release()
                }
            },
    ) {
        val line = 4.dp.toPx()
        val ring = Size(size.width - line, size.height - line)
        val at = Offset(line / 2, line / 2)
        drawArc(Color.White.copy(alpha = if (running || busy) 0.35f else 1f), 0f, 360f, false, at, ring, style = Stroke(line))
        if (running) drawArc(Color(0xFFE5484D), -90f, 360f * part.coerceIn(0f, 1f), false, at, ring, style = Stroke(line, cap = StrokeCap.Round))
        else if (busy) drawArc(Color.White, spin, 90f, false, at, ring, style = Stroke(line, cap = StrokeCap.Round))
        val d = size.width * inner
        drawRoundRect(ink, Offset((size.width - d) / 2, (size.height - d) / 2), Size(d, d), CornerRadius(d / 2 * round))
    }
}

/** Reads a recording for the player without touching the place where it will be read for sending. */
private class ClipSource(private val fd: ParcelFileDescriptor) : MediaDataSource() {
    override fun getSize() = fd.statSize
    override fun readAt(position: Long, buffer: ByteArray, offset: Int, size: Int): Int {
        if (size == 0) return 0
        return try { Os.pread(fd.fileDescriptor, buffer, offset, size, position).takeIf { it > 0 } ?: -1 } catch (e: Exception) { throw java.io.IOException(e) }
    }
    override fun close() {} // whoever recorded it closes it
}

/** The recording, over and over, before it is sent. */
@Composable
private fun ClipReview(fd: ParcelFileDescriptor, onBack: () -> Unit, once: Boolean, onSend: (Int) -> Unit) {
    var looks by remember { mutableIntStateOf(0) }
    BackHandler(onBack = onBack)
    val player = remember { MediaPlayer() }
    var shape by remember { mutableFloatStateOf(9f / 16f) }
    var total by remember { mutableIntStateOf(0) }
    DisposableEffect(Unit) {
        player.isLooping = true
        player.setOnErrorListener { _, _, _ -> true }
        player.setOnVideoSizeChangedListener { _, w, h -> if (w > 0 && h > 0) shape = w.toFloat() / h }
        player.setOnPreparedListener { total = it.duration.coerceAtLeast(0); it.start() }
        runCatching { player.setDataSource(ClipSource(fd)); player.prepareAsync() }
        onDispose { player.release() }
    }
    Box(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding(), Alignment.Center) {
        AndroidView(
            { ctx ->
                TextureView(ctx).apply {
                    surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                        override fun onSurfaceTextureAvailable(t: SurfaceTexture, w: Int, h: Int) { runCatching { player.setSurface(Surface(t)) } }
                        override fun onSurfaceTextureSizeChanged(t: SurfaceTexture, w: Int, h: Int) {}
                        override fun onSurfaceTextureDestroyed(t: SurfaceTexture): Boolean { runCatching { player.setSurface(null) }; return true }
                        override fun onSurfaceTextureUpdated(t: SurfaceTexture) {}
                    }
                }
            },
            Modifier.aspectRatio(shape).clip(RoundedCornerShape(26.dp)),
        )
        GlassButton(Icons.Filled.Close, tr("Retake"), Modifier.align(Alignment.TopStart).padding(12.dp), onClick = onBack)
        Text("${playTime(total)} · ${sizeLabel(fd.statSize.toULong())}", Modifier.align(Alignment.TopCenter).padding(top = 14.dp).background(Color.Black.copy(alpha = 0.45f), CircleShape).padding(16.dp, 10.dp), color = Color.White)
        Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(20.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            if (once) LooksButton(looks) { looks = it } else Spacer(Modifier)
            SendButton(false) { onSend(looks) }
        }
    }
}

@Composable
fun SendButton(busy: Boolean, onClick: () -> Unit) {
    val k by animateFloatAsState(if (busy) 0.85f else 1f, spring(0.5f, Spring.StiffnessMedium), label = "send")
    Button(onClick, Modifier.height(52.dp).graphicsLayer { scaleX = k; scaleY = k }, enabled = !busy, colors = ButtonDefaults.buttonColors(containerColor = strongColor, contentColor = onStrong)) {
        Text(tr("Send") + "  ")
        Icon(Icons.AutoMirrored.Filled.Send, null)
    }
}
