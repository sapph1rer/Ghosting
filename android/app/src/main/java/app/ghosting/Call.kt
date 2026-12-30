package app.ghosting

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Person
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.content.res.Configuration
import android.graphics.SurfaceTexture
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.Ringtone
import android.media.RingtoneManager
import android.media.ToneGenerator
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.Vibrator
import android.util.Log
import android.view.TextureView
import android.view.ViewGroup
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateOffsetAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.CallEnd
import androidx.compose.material.icons.filled.Cameraswitch
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.MicOff
import androidx.compose.material.icons.filled.OpenInFull
import androidx.compose.material.icons.filled.Videocam
import androidx.compose.material.icons.filled.VideocamOff
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import java.util.UUID
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sqrt
import kotlinx.coroutines.delay
import org.webrtc.AudioSource
import org.webrtc.AudioTrack
import org.webrtc.Camera2Enumerator
import org.webrtc.CameraVideoCapturer
import org.webrtc.DataChannel
import org.webrtc.DefaultVideoDecoderFactory
import org.webrtc.DefaultVideoEncoderFactory
import org.webrtc.EglBase
import org.webrtc.EglRenderer
import org.webrtc.FrameCryptor
import org.webrtc.FrameCryptorAlgorithm
import org.webrtc.FrameCryptorFactory
import org.webrtc.FrameCryptorKeyDerivationAlgorithm
import org.webrtc.GlRectDrawer
import org.webrtc.IceCandidate
import org.webrtc.MediaConstraints
import org.webrtc.MediaStream
import org.webrtc.PeerConnection
import org.webrtc.PeerConnectionFactory
import org.webrtc.RendererCommon
import org.webrtc.RtpReceiver
import org.webrtc.RtpTransceiver
import org.webrtc.SdpObserver
import org.webrtc.SessionDescription
import org.webrtc.SurfaceTextureHelper
import org.webrtc.SurfaceViewRenderer
import org.webrtc.VideoSink
import org.webrtc.VideoTrack
import org.webrtc.audio.JavaAudioDeviceModule
import uniffi.ghosting_ffi.CallSetupView
import uniffi.ghosting_ffi.CallStep
import uniffi.ghosting_ffi.CallView
import uniffi.ghosting_ffi.ChatView
import uniffi.ghosting_ffi.Ghost
import uniffi.ghosting_ffi.RoomPerson
import uniffi.ghosting_ffi.RoomView

private const val TAG = "Call"
private const val ALONE = 1_500_000
private val RED = Color(0xFFE5484D)
private val GREEN = Color(0xFF2FA85C)
private val NIGHT = Color(0xFF17191C)

private fun has(ctx: Context, permission: String) = ContextCompat.checkSelfPermission(ctx, permission) == PackageManager.PERMISSION_GRANTED

/** Sound packets of one size say nothing about what is being said. */
private fun even(sdp: String): String {
    val opus = Regex("a=rtpmap:(\\d+) opus/").find(sdp)?.let { "a=fmtp:${it.groupValues[1]} " } ?: return sdp
    return sdp.lines().joinToString("\r\n") { if (it.startsWith(opus) && "cbr=1" !in it) "$it;cbr=1" else it }
}

/** The microphone, the camera and the speaker, for every connection of a call; see desktop/src/rtc.rs. */
class Studio(private val ctx: Context, private val group: Boolean) {
    private val main = Handler(Looper.getMainLooper())
    val egl: EglBase = EglBase.create()
    private val adm = JavaAudioDeviceModule.builder(ctx).createAudioDeviceModule()
    val factory: PeerConnectionFactory
    private val audio: AudioSource
    val mic: AudioTrack
    private val source: org.webrtc.VideoSource
    val mine: VideoTrack
    private val texture = SurfaceTextureHelper.create("camera", egl.eglBaseContext)
    private var camera: CameraVideoCapturer? = null
    var front by mutableStateOf(true)
        private set
    private var closed = false

    init {
        PeerConnectionFactory.initialize(PeerConnectionFactory.InitializationOptions.builder(ctx).createInitializationOptions())
        factory = PeerConnectionFactory.builder().setAudioDeviceModule(adm)
            .setVideoEncoderFactory(DefaultVideoEncoderFactory(egl.eglBaseContext, true, false))
            .setVideoDecoderFactory(DefaultVideoDecoderFactory(egl.eglBaseContext)).createPeerConnectionFactory()
        audio = factory.createAudioSource(MediaConstraints())
        mic = factory.createAudioTrack("mic", audio)
        source = factory.createVideoSource(false)
        mine = factory.createVideoTrack("camera", source)
    }

    fun mute(on: Boolean) { mic.setEnabled(!on) }

    fun film(on: Boolean): Boolean {
        if (on == (camera != null)) return true
        if (!on) {
            runCatching { camera?.stopCapture() }
            camera?.dispose()
            camera = null
            return true
        }
        val all = Camera2Enumerator(ctx)
        val name = all.deviceNames.firstOrNull { all.isFrontFacing(it) } ?: all.deviceNames.firstOrNull() ?: return false
        front = all.isFrontFacing(name)
        camera = all.createCapturer(name, null)?.also {
            it.initialize(texture, ctx, source.capturerObserver)
            if (group) it.startCapture(640, 480, 24) else it.startCapture(1280, 720, 30)
        }
        return camera != null
    }

    /** The more people it goes to, the smaller. */
    fun fit(side: Int, rate: Int) = source.adaptOutputFormat(side, side * 3 / 4, rate)

    fun turnCamera() = camera?.switchCamera(object : CameraVideoCapturer.CameraSwitchHandler {
        override fun onCameraSwitchDone(isFront: Boolean) { main.post { front = isFront } }
        override fun onCameraSwitchError(e: String?) {}
    })

    fun close() {
        if (closed) return
        film(false)
        closed = true
        // The renderers let go of their tracks first.
        main.post {
            mic.dispose(); mine.dispose(); audio.dispose(); source.dispose()
            texture.dispose()
            factory.dispose()
            adm.release()
            egl.release()
        }
    }
}

/**
 * The sound and picture between two people, the same way as desktop/src/rtc.rs: everything goes through our TURN server, so
 * the other side never learns this phone's address, and every frame is encrypted once more with a key from the chat.
 */
class Rtc(studio: Studio, s: CallSetupView, private var most: Int, private val onSdp: (String) -> Unit, private val onUp: () -> Unit, private val onDown: () -> Unit = {}, private val onFail: () -> Unit) {
    private val main = Handler(Looper.getMainLooper())
    private val factory = studio.factory
    private val pc: PeerConnection
    private val cryptors = mutableListOf<FrameCryptor>()
    var theirs by mutableStateOf<VideoTrack?>(null)
        private set
    private var sent = false
    private var closed = false
    private var down = 0L

    init {
        val keys = FrameCryptorFactory.createFrameCryptorKeyProvider(true, "ghosting call".toByteArray(), 0, ByteArray(0), -1, 16, true, FrameCryptorKeyDerivationAlgorithm.PBKDF2)
        keys.setSharedKey(0, s.key)
        val server = PeerConnection.IceServer.builder(s.urls).setUsername(s.user).setPassword(s.pass).createIceServer()
        val config = PeerConnection.RTCConfiguration(listOf(server)).apply {
            iceTransportsType = PeerConnection.IceTransportsType.RELAY
            // Once would be too soon: right after the app starts, WebRTC doesn't know the phone's networks yet.
            continualGatheringPolicy = PeerConnection.ContinualGatheringPolicy.GATHER_CONTINUALLY
            sdpSemantics = PeerConnection.SdpSemantics.UNIFIED_PLAN
        }
        pc = factory.createPeerConnection(config, object : PeerConnection.Observer {
            override fun onConnectionChange(state: PeerConnection.PeerConnectionState) = later {
                if (state == PeerConnection.PeerConnectionState.CONNECTED) onUp()
                if (state == PeerConnection.PeerConnectionState.FAILED) onFail()
                // It may come back by itself, but after so long a new connection is as fast.
                if (state == PeerConnection.PeerConnectionState.DISCONNECTED) {
                    val since = SystemClock.elapsedRealtime()
                    down = since
                    main.postDelayed({ if (!closed && down == since) onDown() }, 5000)
                } else down = 0
            }
            override fun onIceGatheringChange(state: PeerConnection.IceGatheringState) {}
            override fun onTrack(t: RtpTransceiver) {
                FrameCryptorFactory.createFrameCryptorForRtpReceiver(factory, t.receiver, "call", FrameCryptorAlgorithm.AES_GCM, keys).also { it.isEnabled = true; synchronized(cryptors) { cryptors += it } }
                (t.receiver.track() as? VideoTrack)?.let { later { theirs = it } }
            }
            override fun onSignalingChange(s: PeerConnection.SignalingState) {}
            override fun onIceConnectionChange(s: PeerConnection.IceConnectionState) {}
            override fun onIceConnectionReceivingChange(b: Boolean) {}
            // A network without a way out takes long to say so; one address is enough, a moment later there may be two.
            override fun onIceCandidate(c: IceCandidate) { main.postDelayed({ ready() }, 700) }
            override fun onIceCandidatesRemoved(c: Array<out IceCandidate>) {}
            override fun onAddStream(s: MediaStream) {}
            override fun onRemoveStream(s: MediaStream) {}
            override fun onDataChannel(c: DataChannel) {}
            override fun onRenegotiationNeeded() {}
            override fun onAddTrack(r: RtpReceiver, s: Array<out MediaStream>) {}
        }) ?: error("no connection")
        pc.setBitrate(null, null, most)

        // Both are always agreed on, so the camera can go on and off without agreeing anew.
        fun add() = listOf(studio.mic, studio.mine).forEach { t ->
            val sender = pc.addTrack(t, listOf("call"))
            FrameCryptorFactory.createFrameCryptorForRtpSender(factory, sender, "call", FrameCryptorAlgorithm.AES_GCM, keys).also { it.isEnabled = true; synchronized(cryptors) { cryptors += it } }
        }
        fun begin(sdp: SessionDescription) = pc.setLocalDescription(done { main.postDelayed({ ready() }, 6000) }, sdp)
        val offer = s.offer
        if (offer == null) {
            add()
            pc.createOffer(made(::begin), MediaConstraints())
        } else pc.setRemoteDescription(done { later { add(); pc.createAnswer(made(::begin), MediaConstraints()) } }, SessionDescription(SessionDescription.Type.OFFER, offer))
    }

    private fun later(f: () -> Unit) { main.post { if (!closed) f() } }

    /** My half with the addresses in it, once; what is found after six seconds comes too late. */
    private fun ready() {
        if (sent || closed) return
        sent = true
        val sdp = pc.localDescription?.description ?: ""
        if (" typ relay" in sdp) onSdp(even(sdp)) else onFail()
    }

    private open inner class Observer : SdpObserver {
        override fun onCreateSuccess(d: SessionDescription) {}
        override fun onSetSuccess() {}
        override fun onCreateFailure(e: String?) = fail(e)
        override fun onSetFailure(e: String?) = fail(e)
        private fun fail(e: String?) { Log.w(TAG, "sdp: $e"); later(onFail) }
    }
    private fun made(f: (SessionDescription) -> Unit) = object : Observer() { override fun onCreateSuccess(d: SessionDescription) = f(d) }
    private fun done(f: () -> Unit) = object : Observer() { override fun onSetSuccess() = f() }

    /** How loud the other side is right now, from 0 to 1. */
    fun level(got: (Float) -> Unit) {
        if (closed) return
        pc.getStats { all ->
            val sound = all.statsMap.values.firstOrNull { it.type == "inbound-rtp" && it.members["kind"] == "audio" }
            val loud = (sound?.members?.get("audioLevel") as? Double ?: 0.0).toFloat()
            later { got(loud) }
        }
    }

    fun allow(bits: Int) {
        if (closed || bits == most) return
        most = bits
        pc.setBitrate(null, null, bits)
    }

    fun answered(sdp: String) = pc.setRemoteDescription(done {}, SessionDescription(SessionDescription.Type.ANSWER, sdp))

    fun close() {
        if (closed) return
        closed = true
        theirs = null
        // The renderers let go of their tracks first.
        main.post {
            synchronized(cryptors) { cryptors.forEach { it.dispose() } }
            pc.dispose()
        }
    }
}

/** What goes on around a call: ringing, the loudspeaker, the notification, the service that lets it go on in the background. */
class Calls(private val s: AppState, private val app: Context) {
    var now by mutableStateOf<CallView?>(null)
        private set
    var rtc by mutableStateOf<Rtc?>(null)
        private set
    /** The same for a call in a group: a connection for each of the others. */
    var room by mutableStateOf<RoomView?>(null)
        private set
    val links = mutableStateMapOf<String, Rtc>()
    var studio by mutableStateOf<Studio?>(null)
        private set
    /** There is a call, or it rings. */
    val on get() = now != null || room != null
    var muted by mutableStateOf(false)
        private set
    var speaker by mutableStateOf(false)
        private set
    var camera by mutableStateOf(false)
        private set
    /** In a small window, while the chats are used. */
    var small by mutableStateOf(false)
    /** That window: at the right side, how far down (0 to 1), and all but a tab of it behind the edge. */
    var right by mutableStateOf(true)
    var down by mutableFloatStateOf(0.04f)
    var tucked by mutableStateOf(false)
    /** The app would have locked itself, but for the call. */
    var owed = false
    private val audio = app.getSystemService(AudioManager::class.java)
    private var ring: Ringtone? = null
    private var tone: ToneGenerator? = null
    private var near: PowerManager.WakeLock? = null
    private var shown: CallStep? = null

    fun start(id: String, video: Boolean) {
        s.sound.stop()
        s.act { it.startCall(id, video) }
    }

    fun startRoom(id: String, video: Boolean) {
        s.sound.stop()
        s.act { it.startRoom(id, video) }
    }

    fun take(video: Boolean) {
        if (room?.ringing == true) return s.act { it.takeRoom(video) }
        if (now?.step != CallStep.RINGING) return
        if (video) camera(true)
        s.act { it.takeCall() }
    }

    /** Not on a locked phone: the chats are behind it. */
    fun shrink() {
        s.lookAtLock()
        if (s.phoneLocked) return
        tucked = false
        small = true
    }

    fun end() = s.act { if (room != null) it.endRoom() else it.endCall() }

    fun mute(on: Boolean) { muted = on; studio?.mute(on) }

    fun camera(on: Boolean) {
        camera = on
        if (on && !speaker) loud(true)
        studio?.let { if (!it.film(on)) { camera = false; s.toast = tr("Couldn't open the camera") } }
        s.act { if (room != null) it.roomCamera(camera) else it.callCamera(camera) }
        near()
    }

    fun loud(on: Boolean) {
        speaker = on
        route()
        near()
    }

    /** Part of every refresh. */
    fun tend(g: Ghost) {
        val r = g.room()
        if (r != null || room != null) return tendRoom(g, r)
        val c = g.call()
        val was = now
        if (was != null && c?.id != was.id) over()
        if (c == null) {
            now = null
            return
        }
        if (c.id != was?.id) {
            muted = false
            small = false
            camera = c.out && c.video
            speaker = c.video
        }
        // It broke: the next connection takes the place of this one. The microphone and the camera stay.
        else if (c.round != was.round) letGo()
        now = c
        g.callSetup()?.let { setup ->
            audio.mode = AudioManager.MODE_IN_COMMUNICATION
            route()
            letGo()
            rtc = runCatching {
                Rtc(
                    studio ?: Studio(app, false).also { studio = it }, setup, ALONE, { sdp -> s.act { it.callSdp(sdp) } }, { s.act { it.callLive() } },
                    onDown = { s.act { if (it.callLost()) letGo() } }, onFail = { letGo(); s.act { it.callFailed() } },
                )
            }
                .onFailure { Log.w(TAG, "start", it); main.post { s.act { it.callFailed() } } }.getOrNull()
            studio?.mute(muted)
            if (camera) studio?.film(true)
        }
        if (c.out) g.callAnswer()?.let { rtc?.answered(it) }
        if (c.step != shown) {
            shown = c.step
            ringing(c.step == CallStep.RINGING)
            beeping(c.step == CallStep.THERE)
            notice(c.step == CallStep.RINGING, c.video, c.peer, c.name)
            near()
        }
    }

    private fun tendRoom(g: Ghost, r: RoomView?) {
        val was = room
        if (was != null && r?.chat != was.chat) over()
        room = r
        if (r == null) return
        if (r.chat != was?.chat) {
            muted = false
            small = false
            camera = false
        }
        if (r.ringing) return step(r, CallStep.RINGING)
        if (studio == null) {
            // The microphone is on from here on.
            audio.mode = AudioManager.MODE_IN_COMMUNICATION
            camera = r.video
            speaker = r.video
            route()
            studio = runCatching { Studio(app, true) }.onFailure { Log.w(TAG, "start", it); s.toast = tr("No access to the microphone"); main.post { s.act { it.endRoom() } } }.getOrNull()
            studio?.mute(muted)
            if (camera && studio?.film(true) == false) camera(false)
        }
        val keep = r.people.map { it.link }.toSet()
        links.keys.filter { it !in keep }.forEach { links.remove(it)?.close() }
        val studio = studio ?: return
        val bits = r.bits.toInt()
        if (was?.side != r.side || links.isEmpty()) studio.fit(r.side.toInt(), r.rate.toInt())
        links.values.forEach { it.allow(bits) }
        while (true) {
            val (link, setup) = g.roomSetup() ?: break
            runCatching { Rtc(studio, setup, bits, { sdp -> s.act { it.roomSdp(link, sdp) } }, { s.act { it.roomLive(link) } }, onFail = { s.act { it.roomFailed(link) } }) }
                .onSuccess { links[link] = it }.onFailure { Log.w(TAG, "link", it); main.post { s.act { it.roomFailed(link) } } }
        }
        g.roomAnswers().forEach { links[it.link]?.answered(it.sdp) }
        // It rings here; nobody has come yet; or it goes on.
        val step = if (r.since == null && r.people.isEmpty()) CallStep.THERE else CallStep.LIVE
        step(r, step)
    }

    private fun step(r: RoomView, step: CallStep) {
        if (step == shown) return
        shown = step
        ringing(step == CallStep.RINGING)
        beeping(step == CallStep.THERE)
        notice(step == CallStep.RINGING, r.video, r.chat, r.name)
        near()
    }

    private val main = Handler(Looper.getMainLooper())

    private fun letGo() { rtc?.close(); rtc = null }

    private fun over() {
        letGo()
        links.values.forEach { it.close() }
        links.clear()
        studio?.close()
        studio = null
        shown = null
        ringing(false)
        beeping(false)
        near?.takeIf { it.isHeld }?.release()
        near = null
        if (Build.VERSION.SDK_INT >= 31) audio.clearCommunicationDevice()
        else @Suppress("DEPRECATION") { audio.isSpeakerphoneOn = false }
        audio.mode = AudioManager.MODE_NORMAL
        manager().cancel(ID)
        app.stopService(Intent(app, CallService::class.java))
        main.post { if (!on && !s.visible) s.look(false) }
        if (owed) main.post { if (!on && owed) { owed = false; if (!s.visible) s.autoLock() } }
    }

    fun close() { over(); now = null; room = null }

    private fun route() {
        if (Build.VERSION.SDK_INT >= 31) {
            val all = audio.availableCommunicationDevices
            fun find(vararg t: Int) = all.firstOrNull { it.type in t }
            val device = if (speaker) find(AudioDeviceInfo.TYPE_BUILTIN_SPEAKER)
            else find(AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET) ?: find(AudioDeviceInfo.TYPE_BUILTIN_EARPIECE)
            if (device != null) audio.setCommunicationDevice(device)
        } else @Suppress("DEPRECATION") { audio.isSpeakerphoneOn = speaker }
    }

    /** Held to the ear the screen goes dark. */
    private fun near() {
        val want = on && now?.step != CallStep.RINGING && room?.ringing != true && !speaker && !camera
        val lock = near ?: app.getSystemService(PowerManager::class.java).takeIf { it.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK) }
            ?.newWakeLock(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK, "ghosting:call")?.also { near = it } ?: return
        if (want && !lock.isHeld) lock.acquire(4 * 3600_000L) else if (!want && lock.isHeld) lock.release()
    }

    private fun ringing(on: Boolean) {
        val shake = app.getSystemService(Vibrator::class.java)
        ring?.stop()
        ring = null
        shake.cancel()
        if (!on || (!s.visible && !s.notifications)) return
        val how = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build()
        if (audio.ringerMode == AudioManager.RINGER_MODE_NORMAL) {
            ring = RingtoneManager.getRingtone(app, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE))?.apply {
                audioAttributes = how
                if (Build.VERSION.SDK_INT >= 28) isLooping = true
                play()
            }
        }
        if (audio.ringerMode != AudioManager.RINGER_MODE_SILENT) @Suppress("DEPRECATION") shake.vibrate(VibrationEffect.createWaveform(longArrayOf(0, 700, 1300), 0), how)
    }

    /** That it rings there. */
    private fun beeping(on: Boolean) {
        tone?.release()
        tone = null
        if (on) tone = runCatching { ToneGenerator(AudioManager.STREAM_VOICE_CALL, 60).apply { startTone(ToneGenerator.TONE_SUP_RINGTONE) } }.getOrNull()
    }

    private fun manager() = app.getSystemService(NotificationManager::class.java)

    /** `who`: the person or the group, whose name it is. */
    private fun notice(incoming: Boolean, video: Boolean, who: String, name: String) {
        if (!incoming) {
            // Lets the microphone go on when the app is left. Only needed, and only allowed, while it is on the screen.
            note = build(false, video, who, name)
            runCatching { app.startForegroundService(Intent(app, CallService::class.java).putExtra("camera", has(app, Manifest.permission.CAMERA))) }.onFailure { Log.w(TAG, "service", it) }
        } else if (!s.visible && s.notifications && Notes.allowed(app)) manager().notify(ID, build(true, video, who, name))
    }

    private fun build(incoming: Boolean, video: Boolean, id: String, title: String): Notification {
        // It makes its own sound, so it stops when the call is taken.
        manager().createNotificationChannel(NotificationChannel(if (incoming) "calls" else "call", tr(if (incoming) "Incoming calls" else "Call in progress"), if (incoming) NotificationManager.IMPORTANCE_HIGH else NotificationManager.IMPORTANCE_LOW).apply { setSound(null, null) })
        val hidden = s.reveal == Reveal.NOTHING
        val name = if (hidden) "Ghosting" else title
        val face = Icon.createWithBitmap(avatarBitmap(name, if (hidden) null else s.ghost?.photo(id)?.let { decodeImage(it, 320) }))
        fun open(code: Int, answer: Boolean) = PendingIntent.getActivity(
            app, code, Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_NEW_TASK).setAction(if (answer) ANSWER else Intent.ACTION_VIEW).putExtra(ANSWER, if (answer) secret else null),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val stop = PendingIntent.getBroadcast(app, 12, Intent(app, HangUp::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(app, if (incoming) "calls" else "call").setSmallIcon(R.drawable.ic_ghost).setColor(0xFF5E646D.toInt())
            .setContentTitle(name).setContentText(tr(if (incoming && video) "Incoming video call" else if (incoming) "Incoming call" else "Call in progress"))
            .setContentIntent(open(10, false)).setOngoing(true).setCategory(Notification.CATEGORY_CALL)
            .setVisibility(if (s.hideOnLockScreen) Notification.VISIBILITY_PRIVATE else Notification.VISIBILITY_PUBLIC).apply {
                if (incoming) setFullScreenIntent(open(10, false), true)
                if (Build.VERSION.SDK_INT >= 31) {
                    val who = Person.Builder().setName(name.ifBlank { "?" }).setIcon(face).setImportant(true).build()
                    style = if (incoming) Notification.CallStyle.forIncomingCall(who, stop, open(11, true)) else Notification.CallStyle.forOngoingCall(who, stop)
                } else {
                    setLargeIcon(face)
                    addAction(Notification.Action.Builder(null, tr(if (incoming) "Decline" else "Hang up"), stop).build())
                    if (incoming) addAction(Notification.Action.Builder(null, tr("Answer"), open(11, true)).build())
                }
            }.build()
    }

    companion object {
        private const val ANSWER = "app.ghosting.ANSWER"

        /** Any app can start our activity, so only a button that we made may take a call and open the microphone. */
        private val secret = UUID.randomUUID().toString()
        fun wantsAnswer(i: Intent) = i.action == ANSWER && i.getStringExtra(ANSWER) == secret
        const val ID = 4
        var note: Notification? = null
    }
}

/** From the notification: no, or enough. */
class HangUp : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) { AppState.live?.calls?.end() }
}

class CallService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val note = Calls.note
        val ok = note != null && runCatching {
            if (Build.VERSION.SDK_INT >= 30) {
                val film = if (intent?.getBooleanExtra("camera", false) == true) ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA else 0
                startForeground(Calls.ID, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE or film)
            } else startForeground(Calls.ID, note)
        }.onFailure { Log.w(TAG, "foreground", it) }.isSuccess
        if (!ok || AppState.live?.calls?.on != true) stopSelf()
        return START_NOT_STICKY
    }
}

/** Asks for what a call needs, then `go`. */
@Composable
fun callPermission(s: AppState, go: (Boolean) -> Unit): (Boolean) -> Unit {
    val ctx = LocalContext.current
    var video by remember { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        if (!has(ctx, Manifest.permission.RECORD_AUDIO)) s.toast = tr("No access to the microphone")
        else go(video && has(ctx, Manifest.permission.CAMERA))
    }
    return { v ->
        video = v
        val need = listOfNotNull(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA.takeIf { v }).filter { !has(ctx, it) }
        if (need.isEmpty()) go(v) else ask.launch(need.toTypedArray())
    }
}

@Composable
private fun stateText(c: CallView, tick: Int): String = remember(c, tick) {
    if (c.lost) tr("Reconnecting…") else when (c.step) {
        CallStep.RINGING -> tr(if (c.video) "Incoming video call" else "Incoming call")
        CallStep.CALLING -> tr("Calling…")
        CallStep.THERE -> tr("Ringing…")
        CallStep.CONNECTING -> tr("Connecting…")
        CallStep.LIVE -> playTime(((nowSecs() - minOf(c.since, nowSecs())) * 1000u).toInt())
    }
}

@Composable
private fun stateText(r: RoomView, tick: Int): String = remember(r, tick) {
    when {
        r.since != null -> playTime(((nowSecs() - minOf(r.since!!, nowSecs())) * 1000u).toInt())
        r.people.isEmpty() -> tr("Calling…")
        else -> tr("Connecting…")
    }
}

/** On top of everything while there is a call. */
@Composable
fun CallLayer(s: AppState, activity: MainActivity) {
    val calls = s.calls
    if (!calls.on) return
    val take = callPermission(s) { calls.take(it) }
    var answered by remember { mutableLongStateOf(0L) }
    // "Answer" on the notification.
    LaunchedEffect(activity.answer) {
        if (activity.answer == answered) return@LaunchedEffect
        answered = activity.answer
        if (calls.now?.step == CallStep.RINGING || calls.room?.ringing == true) take(calls.now?.video ?: calls.room?.video ?: false)
    }
    val focus = LocalFocusManager.current
    DisposableEffect(calls.small) {
        activity.overLock(true, calls.small)
        // The keyboard would cover the buttons of the call.
        if (!calls.small) focus.clearFocus()
        onDispose { activity.overLock(false) }
    }
    val locked = s.phoneLocked
    calls.room?.let { return RoomScreen(s, it, locked, take) }
    val c = calls.now ?: return
    val state = stateText(c, s.tick)
    if (calls.small && c.step != CallStep.RINGING && !locked) return Mini(calls, c.name, state, s.photo(c.peer, c.photo), false, c.step == CallStep.LIVE && !c.lost, calls.rtc?.theirs?.takeIf { c.theirCamera && c.step == CallStep.LIVE })
    BackHandler { if (c.step != CallStep.RINGING) calls.shrink() }
    val (rtc, studio) = calls.rtc to calls.studio
    val film = rtc?.theirs?.takeIf { c.theirCamera && c.step == CallStep.LIVE }
    val ringing = c.step == CallStep.RINGING
    val photo = s.photo(c.peer, c.photo)
    // Over a picture the buttons go away by themselves; a tap brings them back.
    var bare by remember { mutableStateOf(false) }
    var touched by remember { mutableIntStateOf(0) }
    LaunchedEffect(film != null, bare, touched) {
        if (film == null) bare = false else if (!bare) { delay(5000); bare = true }
    }
    // Swallows the touches meant for what is below.
    Box(Modifier.fillMaxSize().background(NIGHT).clickable(remember { MutableInteractionSource() }, null) { if (film != null) bare = !bare }) {
        if (film != null && studio != null && c.theirScreen) Screen(film, studio.egl, Modifier.fillMaxSize()) { bare = !bare }
        else if (film != null && studio != null) Picture(film, studio.egl, s.blockScreenshots, Modifier.align(Alignment.Center))
        else if (photo != null && Build.VERSION.SDK_INT >= 31) {
            Image(photo, null, Modifier.fillMaxSize().blur(60.dp), contentScale = ContentScale.Crop)
            Box(Modifier.fillMaxSize().background(NIGHT.copy(alpha = 0.72f)))
        }
        if (film == null) Column(Modifier.align(BiasAlignment(0f, -0.38f)).padding(horizontal = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Rings(c.step != CallStep.LIVE || c.lost) { Avatar(c.name, 136.dp, photo = photo) }
            Text(c.name, color = Color.White, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(state, Modifier.padding(top = 6.dp), color = Color.White.copy(alpha = 0.7f), style = MaterialTheme.typography.titleMedium)
        }
        if (calls.camera && studio != null) Small(studio, bare)
        AnimatedVisibility(!bare, Modifier.fillMaxSize(), enter = fadeIn(), exit = fadeOut()) {
            Box(Modifier.fillMaxSize().systemBarsPadding().padding(16.dp)) {
                Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                    if (!ringing && !locked) Knob(Icons.Filled.KeyboardArrowDown, tr("Minimize"), GLASS, Color.White, 44.dp) { calls.shrink() } else Spacer(Modifier.size(44.dp))
                    Row(Modifier.weight(1f, false).padding(horizontal = 10.dp).height(40.dp).background(GLASS, CircleShape).padding(horizontal = 16.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                        Icon(Icons.Filled.Lock, tr("End-to-end encrypted"), Modifier.size(14.dp), tint = Color.White.copy(alpha = 0.7f))
                        if (film == null) Text(tr("End-to-end encrypted"), color = Color.White.copy(alpha = 0.8f), style = MaterialTheme.typography.labelMedium, maxLines = 1)
                        else {
                            Text(c.name, Modifier.weight(1f, false), color = Color.White, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(state, color = Color.White.copy(alpha = 0.75f), style = MaterialTheme.typography.bodyMedium, maxLines = 1)
                        }
                    }
                    if (calls.camera && studio != null) Knob(Icons.Filled.Cameraswitch, tr("Switch camera"), GLASS, Color.White, 44.dp) { touched++; studio.turnCamera() } else Spacer(Modifier.size(44.dp))
                }
                if (ringing) AnswerButtons(Modifier.align(Alignment.BottomCenter), c.video, { calls.end() }, take)
                else Dock(s, Modifier.align(Alignment.BottomCenter)) { touched++ }
            }
        }
    }
}

/** The call made small: a window over the chats that goes where it is dragged, or behind the edge. A tap opens the call. */
@Composable
private fun Mini(calls: Calls, name: String, state: String, photo: ImageBitmap?, group: Boolean, live: Boolean, film: VideoTrack?) = BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding().padding(MINI_GAP, MINI_TOP, MINI_GAP, MINI_LOW)) {
    val density = LocalDensity.current
    var size by remember { mutableStateOf(IntSize.Zero) }
    var drag by remember { mutableStateOf<Offset?>(null) }
    val gap = with(density) { MINI_GAP.toPx() }
    val far = Offset((constraints.maxWidth - size.width).toFloat(), (constraints.maxHeight - size.height).coerceAtLeast(0).toFloat())
    val over = if (calls.tucked) gap else 0f
    val home = Offset(if (calls.right) far.x + over else -over, far.y * calls.down)
    val at by animateOffsetAsState(drag ?: home, if (drag != null) snap() else spring(dampingRatio = 0.78f, stiffness = 380f), label = "mini")
    val move by rememberUpdatedState { by: Offset ->
        drag = drag?.let { Offset((it.x + by.x).coerceIn(-size.width * 0.6f, far.x + size.width * 0.6f), (it.y + by.y).coerceIn(0f, far.y)) }
    }
    val drop by rememberUpdatedState { speed: Velocity ->
        drag?.let {
            // Where it would roll to.
            val to = it + Offset(speed.x, speed.y) * 0.12f
            calls.tucked = if (calls.tucked) abs(it.x - home.x) < size.width / 2
                else (it.x < 0f && to.x < -size.width * 0.35f) || (it.x > far.x && to.x > far.x + size.width * 0.35f)
            calls.right = to.x > far.x / 2
            calls.down = if (far.y > 0f) (to.y / far.y).coerceIn(0f, 1f) else 0f
        }
        drag = null
    }
    val begin by rememberUpdatedState { drag = at }
    var there by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { there = true }
    val come by animateFloatAsState(if (there) 1f else 0f, spring(dampingRatio = 0.7f, stiffness = 420f), label = "come")
    val lift by animateFloatAsState(if (drag != null) 1.05f else 1f, label = "lift")
    val shape = if (!calls.tucked) RoundedCornerShape(26.dp) else if (calls.right) RoundedCornerShape(topStart = 22.dp, bottomStart = 22.dp) else RoundedCornerShape(topEnd = 22.dp, bottomEnd = 22.dp)
    Surface(
        { if (calls.tucked) calls.tucked = false else calls.small = false },
        Modifier.offset { IntOffset(at.x.roundToInt(), at.y.roundToInt()) }.onSizeChanged { size = it }
            .graphicsLayer { val z = (0.7f + 0.3f * come) * lift; scaleX = z; scaleY = z; alpha = come.coerceIn(0f, 1f) }
            .pointerInput(Unit) {
                val speed = VelocityTracker()
                var finger = Offset.Zero // the window may be held back at a side
                detectDragGestures(
                    onDragStart = { speed.resetTracking(); begin() },
                    onDragEnd = { drop(speed.calculateVelocity()) },
                    onDragCancel = { drag = null },
                ) { change, by ->
                    change.consume()
                    move(by)
                    finger += by
                    speed.addPosition(change.uptimeMillis, finger)
                }
            }
            .semantics { onClick(tr("Open"), null) },
        shape = shape, color = DOCK, contentColor = Color.White, shadowElevation = 12.dp, border = BorderStroke(1.dp, Color.White.copy(alpha = 0.12f)),
    ) {
        if (calls.tucked) Column(Modifier.padding(horizontal = 9.dp, vertical = 10.dp), Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally) {
            Avatar(name, 34.dp, group, photo)
            Text(state.takeIf { live } ?: "…", color = SOFT_GREEN, style = MaterialTheme.typography.labelSmall, maxLines = 1)
        } else if (film != null && calls.studio != null) MiniFilm(calls, film, calls.studio!!, state)
        else Column(Modifier.width(144.dp).padding(start = 10.dp, end = 10.dp, bottom = 10.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Box(Modifier.fillMaxWidth().height(92.dp), Alignment.Center) {
                Voice(calls, live) { Avatar(name, 54.dp, group, photo) }
                Icon(Icons.Filled.OpenInFull, null, Modifier.align(Alignment.TopEnd).padding(top = 12.dp, end = 2.dp).size(13.dp), tint = Color.White.copy(alpha = 0.45f))
            }
            Text(name, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(state, color = if (live) SOFT_GREEN else Color.White.copy(alpha = 0.65f), style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(6.dp))
            MiniKnobs(calls)
        }
    }
}

private val MINI_GAP = 10.dp
/** Clear of the name above, and of the writing line or the tabs below. */
private val MINI_TOP = 66.dp
private val MINI_LOW = 82.dp
private val SOFT_GREEN = Color(0xFF7FD6A0)

@Composable
private fun MiniKnobs(calls: Calls) = Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
    val (fill, ink) = if (calls.muted) Color.White to NIGHT else Color(0xFF383D43) to Color.White
    Knob(if (calls.muted) Icons.Filled.MicOff else Icons.Filled.Mic, tr(if (calls.muted) "Mic on" else "Mic off"), fill, ink, 40.dp, 54.dp) { calls.mute(!calls.muted) }
    Knob(Icons.Filled.CallEnd, tr("Hang up"), RED, Color.White, 40.dp, 54.dp) { calls.end() }
}

/** Their picture, small. */
@Composable
private fun MiniFilm(calls: Calls, film: VideoTrack, studio: Studio, state: String) = Box(Modifier.size(144.dp, 212.dp)) {
    key(film, studio) { AndroidView({ SmallFilm(it, studio.egl, film) }, Modifier.fillMaxSize(), onRelease = { it.release() }) }
    Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(84.dp).background(Brush.verticalGradient(listOf(Color.Transparent, NIGHT.copy(alpha = 0.75f)))))
    Text(state, Modifier.padding(10.dp).background(NIGHT.copy(alpha = 0.6f), CircleShape).padding(horizontal = 9.dp, vertical = 3.dp), style = MaterialTheme.typography.labelSmall, maxLines = 1)
    Box(Modifier.align(Alignment.BottomCenter).padding(bottom = 8.dp)) { MiniKnobs(calls) }
}

/** Rings around the face that grow with the voice; they breathe until someone is there. */
@Composable
private fun Voice(calls: Calls, live: Boolean, face: @Composable () -> Unit) {
    var loud by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(live) {
        while (live) {
            withFrameNanos {} // not while nobody looks
            loud *= 0.6f
            (listOfNotNull(calls.rtc) + calls.links.values).forEach { it.level { v -> loud = maxOf(loud, v) } }
            delay(120)
        }
    }
    val size = if (live) animateFloatAsState(sqrt(loud * 2f).coerceAtMost(1f), spring(stiffness = 300f), label = "loud")
        else rememberInfiniteTransition(label = "wait").animateFloat(0.1f, 0.7f, infiniteRepeatable(tween(1100), RepeatMode.Reverse), "wait")
    Box(Modifier.drawBehind {
        val r = this.size.minDimension / 2
        drawCircle(SOFT_GREEN.copy(alpha = 0.10f), r + 6.dp.toPx() + 12.dp.toPx() * size.value)
        drawCircle(SOFT_GREEN.copy(alpha = 0.22f), r + 3.dp.toPx() + 6.dp.toPx() * size.value)
    }) { face() }
}

@Composable
private fun AnswerButtons(modifier: Modifier, video: Boolean, end: () -> Unit, take: (Boolean) -> Unit) {
    Column(modifier.fillMaxWidth().padding(bottom = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        if (video) Surface({ take(false) }, Modifier.padding(bottom = 34.dp).height(48.dp), shape = CircleShape, color = GLASS, contentColor = Color.White) {
            Row(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Icon(Icons.Filled.VideocamOff, null, Modifier.size(20.dp))
                Text(tr("Answer without camera"), style = MaterialTheme.typography.labelLarge)
            }
        }
        Row(Modifier.fillMaxWidth().widthIn(max = 420.dp).padding(horizontal = 28.dp), Arrangement.SpaceBetween) {
            Named(tr("Decline")) { Knob(Icons.Filled.CallEnd, tr("Decline"), RED, Color.White, 76.dp) { end() } }
            Named(tr("Answer")) {
                val wave by rememberInfiniteTransition(label = "answer").animateFloat(0f, 1f, infiniteRepeatable(tween(1300)), "wave")
                Box(Modifier.drawBehind { drawCircle(GREEN.copy(alpha = 0.45f * (1 - wave)), size.minDimension / 2 * (1 + 0.55f * wave)) }) {
                    Knob(if (video) Icons.Filled.Videocam else Icons.Filled.Call, tr("Answer"), GREEN, Color.White, 76.dp) { take(video) }
                }
            }
        }
    }
}

@Composable
private fun Dock(s: AppState, modifier: Modifier, touched: () -> Unit) {
    val calls = s.calls
    Surface(modifier.padding(bottom = 12.dp), shape = RoundedCornerShape(38.dp), color = DOCK, shadowElevation = 10.dp) {
        val film2 = callPermission(s) { calls.camera(true) }
        Row(Modifier.padding(10.dp), Arrangement.spacedBy(8.dp)) {
            @Composable
            fun toggle(icon: ImageVector, label: String, on: Boolean, f: () -> Unit) {
                val fill by animateColorAsState(if (on) Color.White else Color(0xFF34383E), label = "fill")
                val ink by animateColorAsState(if (on) NIGHT else Color.White, label = "ink")
                Knob(icon, label, fill, ink, 56.dp) { touched(); f() }
            }
            toggle(Icons.AutoMirrored.Filled.VolumeUp, tr("Speaker"), calls.speaker) { calls.loud(!calls.speaker) }
            toggle(if (calls.camera) Icons.Filled.Videocam else Icons.Filled.VideocamOff, tr("Camera"), calls.camera) { if (calls.camera) calls.camera(false) else film2(true) }
            toggle(if (calls.muted) Icons.Filled.MicOff else Icons.Filled.Mic, tr(if (calls.muted) "Mic on" else "Mic off"), calls.muted) { calls.mute(!calls.muted) }
            Knob(Icons.Filled.CallEnd, tr("Hang up"), RED, Color.White, 56.dp, 86.dp) { calls.end() }
        }
    }
}

private val DOCK = Color(0xFF1E2125)
private val GLASS = Color(0xD91E2125)

@Composable
private fun Named(label: String, button: @Composable () -> Unit) = Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
    button()
    Text(label, Modifier.clearAndSetSemantics {}, color = Color.White.copy(alpha = 0.85f), style = MaterialTheme.typography.labelLarge)
}

@Composable
private fun Knob(icon: ImageVector, label: String, fill: Color, ink: Color, high: Dp, wide: Dp = high, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Surface(onClick, Modifier.press(source).size(wide, high), shape = CircleShape, color = fill, contentColor = ink, interactionSource = source) {
        Box(contentAlignment = Alignment.Center) { Icon(icon, label, Modifier.size(high * 0.46f)) }
    }
}

/** Around the face; they breathe while it rings. */
@Composable
private fun Rings(wait: Boolean, face: @Composable () -> Unit) {
    val time = if (wait) rememberInfiniteTransition(label = "rings").animateFloat(0f, 6.2832f, infiniteRepeatable(tween(2800, easing = LinearEasing)), "time").value else null
    Box(Modifier.drawBehind {
        repeat(3) { i ->
            val breath = if (time == null) 0f else kotlin.math.sin(time - i * 0.7f) / 2 + 0.5f
            drawCircle(Color.White.copy(alpha = 0.03f + 0.025f * breath), size.minDimension / 2 - 88.dp.toPx() + 28.dp.toPx() * (i + 1) + 7.dp.toPx() * breath)
        }
    }.padding(88.dp)) { face() }
}

/** My own picture, in whichever corner it is dragged to. */
@Composable
private fun Small(studio: Studio, bare: Boolean) = BoxWithConstraints(Modifier.fillMaxSize().systemBarsPadding().padding(16.dp)) {
    val density = LocalDensity.current
    val (w, h) = 112.dp to 158.dp
    val (right, bottom) = with(density) { (maxWidth - w).toPx() to (maxHeight - h).toPx() }
    // Out of the way of the bars above and below while they are there.
    val (over, under) = with(density) { if (bare) 0f to 0f else 60.dp.toPx() to 104.dp.toPx() }
    var corner by remember { mutableStateOf(true to false) }
    var drag by remember { mutableStateOf<Offset?>(null) }
    val home = Offset(if (corner.first) right else 0f, if (corner.second) bottom - under else over)
    val at by animateOffsetAsState(drag ?: home, if (drag != null) snap() else spring(dampingRatio = 0.8f, stiffness = 400f), label = "corner")
    key(studio) {
        AndroidView(
            { SmallFilm(it, studio.egl, studio.mine) },
            Modifier.offset { IntOffset(at.x.roundToInt(), at.y.roundToInt()) }.size(w, h).clip(RoundedCornerShape(22.dp)).border(1.5.dp, Color.White.copy(alpha = 0.25f), RoundedCornerShape(22.dp))
                .pointerInput(right, bottom) {
                    detectDragGestures(
                        onDragStart = { drag = at },
                        onDragEnd = { drag?.let { corner = (it.x > right / 2) to (it.y > bottom / 2) }; drag = null },
                        onDragCancel = { drag = null },
                    ) { change, by -> change.consume(); drag = drag?.let { Offset((it.x + by.x).coerceIn(0f, right), (it.y + by.y).coerceIn(0f, bottom)) } }
                },
            onRelease = { it.release() },
        ) { it.mirror(studio.front) }
    }
}

/** WebRTC's own view is a window of its own, which can't have round corners. `sharp`: every dot of it, for looking closer. */
private class SmallFilm(ctx: Context, egl: EglBase, private val track: VideoTrack, private val sharp: Boolean = false) : TextureView(ctx), TextureView.SurfaceTextureListener {
    private val drawer = EglRenderer("small").apply { init(egl.eglBaseContext, EglBase.CONFIG_PLAIN, GlRectDrawer()) }

    init {
        surfaceTextureListener = this
        track.addSink(drawer)
    }

    fun mirror(on: Boolean) = drawer.setMirror(on)

    fun release() {
        runCatching { track.removeSink(drawer) }
        drawer.release()
    }

    override fun onSurfaceTextureAvailable(t: SurfaceTexture, w: Int, h: Int) {
        fit(t, w, h)
        drawer.createEglSurface(t)
    }
    override fun onSurfaceTextureSizeChanged(t: SurfaceTexture, w: Int, h: Int) = fit(t, w, h)
    private fun fit(t: SurfaceTexture, w: Int, h: Int) {
        drawer.setLayoutAspectRatio(w.toFloat() / h)
        // 1920 is the most that a computer sends.
        if (sharp) (1920f / maxOf(w, h)).let { t.setDefaultBufferSize((w * it).roundToInt().coerceAtLeast(1), (h * it).roundToInt().coerceAtLeast(1)) }
    }
    override fun onSurfaceTextureDestroyed(t: SurfaceTexture): Boolean {
        val gone = CountDownLatch(1)
        drawer.releaseEglSurface { gone.countDown() }
        gone.await(1, TimeUnit.SECONDS)
        return true
    }
    override fun onSurfaceTextureUpdated(t: SurfaceTexture) {}
}

/** Somebody's screen: all of it, and closer with two fingers or two taps. */
@Composable
private fun Screen(track: VideoTrack, egl: EglBase, modifier: Modifier, tap: () -> Unit = {}) = BoxWithConstraints(modifier.clipToBounds(), Alignment.Center) {
    var shape by remember(track) { mutableFloatStateOf(16f / 9) }
    DisposableEffect(track) {
        val main = Handler(Looper.getMainLooper())
        var last = 0f
        val sink = VideoSink { f ->
            val now = f.rotatedWidth.toFloat() / f.rotatedHeight.coerceAtLeast(1)
            if (now != last) { last = now; main.post { shape = now } }
        }
        track.addSink(sink)
        // The connection may have let go of it already.
        onDispose { runCatching { track.removeSink(sink) } }
    }
    var zoom by remember(track) { mutableFloatStateOf(1f) }
    var off by remember(track) { mutableStateOf(Offset.Zero) }
    val (w, h) = constraints.maxWidth.toFloat() to constraints.maxHeight.toFloat()
    val tapped by rememberUpdatedState(tap)
    fun go(z: Float, to: Offset) {
        zoom = z.coerceIn(1f, 6f)
        // As it lies in the middle: how much sticks out on each side.
        val (pw, ph) = minOf(w, h * shape) to minOf(h, w / shape)
        val (x, y) = ((pw * zoom - w) / 2).coerceAtLeast(0f) to ((ph * zoom - h) / 2).coerceAtLeast(0f)
        off = Offset(to.x.coerceIn(-x, x), to.y.coerceIn(-y, y))
    }
    val move by rememberUpdatedState { at: Offset, by: Offset, z: Float ->
        val now = (zoom * z).coerceIn(1f, 6f) / zoom
        val mid = at - Offset(w, h) / 2f
        go(zoom * now, mid - (mid - off) * now + by)
    }
    Box(
        Modifier.fillMaxSize()
            .pointerInput(track) { detectTransformGestures { at, by, z, _ -> move(at, by, z) } }
            .pointerInput(track) { detectTapGestures(onDoubleTap = { if (zoom > 1f) go(1f, Offset.Zero) else move(it, Offset.Zero, 2.5f) }) { tapped() } },
        Alignment.Center,
    ) {
        key(track, egl) {
            AndroidView(
                { SmallFilm(it, egl, track, sharp = true) },
                Modifier.aspectRatio(shape, matchHeightConstraintsFirst = w / h > shape).graphicsLayer { scaleX = zoom; scaleY = zoom; translationX = off.x; translationY = off.y },
                onRelease = { it.release() },
            )
        }
    }
}

/** Their picture: the whole screen when it has the screen's shape, otherwise as much of it as looks good. */
@Composable
private fun Picture(track: VideoTrack, egl: EglBase, secret: Boolean, modifier: Modifier) = key(track, egl) {
    AndroidView(
        { ctx ->
            SurfaceViewRenderer(ctx).apply {
                layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT)
                init(egl.eglBaseContext, null)
                setScalingType(RendererCommon.ScalingType.SCALE_ASPECT_FILL, RendererCommon.ScalingType.SCALE_ASPECT_BALANCED)
                setSecure(secret)
                isClickable = false
                track.addSink(this)
            }
        },
        modifier,
        onRelease = { runCatching { track.removeSink(it) }; it.release() },
    )
}

/** A call in a group: everyone side by side, me too. */
@Composable
private fun RoomScreen(s: AppState, r: RoomView, locked: Boolean, take: (Boolean) -> Unit) {
    val calls = s.calls
    val state = stateText(r, s.tick)
    val photo = s.photo(r.chat, r.photo)
    if (calls.small && !r.ringing && !locked) return Mini(calls, r.name, state, photo, true, r.people.any { it.live }, r.people.sortedBy { !it.screen }.firstNotNullOfOrNull { p -> calls.links[p.link]?.theirs?.takeIf { p.camera && p.live } })
    BackHandler { if (!r.ringing) calls.shrink() }
    val studio = calls.studio
    val shown = r.people.firstOrNull { it.screen && it.live }
    // Nothing but the screen that is shown: after a tap, and at once on a phone turned on its side.
    val side = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
    var alone by remember(shown?.id, side) { mutableStateOf(side) }
    val bare = alone && shown != null
    Box(Modifier.fillMaxSize().background(NIGHT).clickable(remember { MutableInteractionSource() }, null) { alone = !alone }) {
        if (r.people.isEmpty()) {
            Column(Modifier.align(BiasAlignment(0f, -0.38f)).padding(horizontal = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Rings(true) { Avatar(r.name, 136.dp, true, photo) }
                Text(r.name, color = Color.White, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val say = if (r.ringing) tr(if (r.video) "%s started a video call" else "%s started a call", r.from) else if (r.since != null) tr("Waiting for others…") else state
                Text(say, Modifier.padding(top = 6.dp), color = Color.White.copy(alpha = 0.7f), style = MaterialTheme.typography.titleMedium)
            }
            if (calls.camera && studio != null) Small(studio, false)
        } else BoxWithConstraints(if (bare) Modifier.fillMaxSize() else Modifier.fillMaxSize().systemBarsPadding().padding(start = 10.dp, end = 10.dp, top = 68.dp, bottom = 116.dp)) {
            val all = r.people + null
            if (shown != null) return@BoxWithConstraints Stage(s, shown, if (bare) emptyList() else all - shown, side) { alone = !alone }
            // Upright: two one above the other, more in twos. A phone on its side has room for two rows at most.
            val n = all.size
            val rows = all.chunked(if (maxWidth <= maxHeight) (if (n == 2) 1 else 2) else if (n < 4 || (n == 4 && maxWidth > maxHeight * 2)) n else (n + 1) / 2)
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                rows.forEach { row ->
                    Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                        row.forEach { p -> key(p?.id) { Tile(s, p, Modifier.weight(1f).fillMaxHeight()) } }
                    }
                }
            }
        }
        if (!bare) Row(Modifier.fillMaxWidth().systemBarsPadding().padding(16.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            if (!r.ringing && !locked) Knob(Icons.Filled.KeyboardArrowDown, tr("Minimize"), GLASS, Color.White, 44.dp) { calls.shrink() } else Spacer(Modifier.size(44.dp))
            Row(Modifier.weight(1f, false).padding(horizontal = 10.dp).height(40.dp).background(GLASS, CircleShape).padding(horizontal = 16.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Icon(Icons.Filled.Lock, tr("End-to-end encrypted"), Modifier.size(14.dp), tint = Color.White.copy(alpha = 0.7f))
                if (r.people.isEmpty()) Text(tr("End-to-end encrypted"), color = Color.White.copy(alpha = 0.8f), style = MaterialTheme.typography.labelMedium, maxLines = 1)
                else {
                    Text(r.name, Modifier.weight(1f, false), color = Color.White, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(state, color = Color.White.copy(alpha = 0.75f), style = MaterialTheme.typography.bodyMedium, maxLines = 1)
                }
            }
            if (calls.camera && studio != null) Knob(Icons.Filled.Cameraswitch, tr("Switch camera"), GLASS, Color.White, 44.dp) { studio.turnCamera() } else Spacer(Modifier.size(44.dp))
        }
        if (!bare) Box(Modifier.fillMaxSize().systemBarsPadding().padding(16.dp)) {
            if (r.ringing) AnswerButtons(Modifier.align(Alignment.BottomCenter), r.video, { calls.end() }, take)
            else Dock(s, Modifier.align(Alignment.BottomCenter)) {}
        }
    }
}

/** Somebody shows a screen: that large, and everyone else beside it or below. */
@Composable
private fun Stage(s: AppState, shown: RoomPerson, others: List<RoomPerson?>, wide: Boolean, tap: () -> Unit) {
    val small: @Composable () -> Unit = { others.forEach { p -> key(p?.id) { Tile(s, p, Modifier.size(104.dp, 128.dp), 48.dp) } } }
    if (wide) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
        Tile(s, shown, Modifier.weight(1f).fillMaxHeight(), tap = tap)
        Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) { small() }
    } else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
        Tile(s, shown, Modifier.weight(1f).fillMaxWidth(), tap = tap)
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) { small() }
    }
}

/** One person; `p` null: me. */
@Composable
private fun Tile(s: AppState, p: RoomPerson?, modifier: Modifier, face: Dp = 84.dp, tap: () -> Unit = {}) = Box(modifier.clip(RoundedCornerShape(22.dp)).background(DOCK), Alignment.Center) {
    val calls = s.calls
    val studio = calls.studio
    val film = if (p == null) studio?.mine?.takeIf { calls.camera } else calls.links[p.link]?.theirs?.takeIf { p.camera && p.live }
    // Under the film too, which takes a moment to arrive.
    if (p == null) MyAvatar(s, face) else Avatar(p.name, face, photo = s.photo(p.id, p.photo))
    if (film != null && studio != null && p?.screen == true) Screen(film, studio.egl, Modifier.fillMaxSize().background(DOCK), tap)
    else if (film != null && studio != null) key(film, studio) {
        AndroidView({ SmallFilm(it, studio.egl, film) }, Modifier.fillMaxSize(), onRelease = { it.release() }) { it.mirror(p == null && studio.front) }
    }
    Row(
        Modifier.align(Alignment.BottomStart).padding(8.dp).background(NIGHT.copy(alpha = 0.67f), CircleShape).padding(horizontal = 11.dp, vertical = 5.dp),
        Arrangement.spacedBy(5.dp), Alignment.CenterVertically,
    ) {
        if (p == null && calls.muted) Icon(Icons.Filled.MicOff, tr("Mic off"), Modifier.size(14.dp), tint = Color.White)
        val text = p?.name ?: tr("You")
        Text(if (p?.live == false) "$text · ${tr("Connecting…")}" else text, color = Color.White, style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Above the messages of a group whose call I'm not in. */
@Composable
fun RoomBar(chat: ChatView, modifier: Modifier, join: () -> Unit) = Surface(modifier.fillMaxWidth(), CircleShape, MaterialTheme.colorScheme.surfaceContainerHigh, shadowElevation = 3.dp) {
    Row(Modifier.padding(start = 16.dp, end = 6.dp, top = 5.dp, bottom = 5.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Icon(if (chat.videoCall) Icons.Filled.Videocam else Icons.Filled.Call, null, Modifier.size(20.dp), tint = GREEN)
        Column(Modifier.weight(1f)) {
            Text(tr("Call"), style = MaterialTheme.typography.labelLarge)
            Text(chat.inCall.joinToString(transform = ::whoText), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        val full = chat.callFull
        Button(join, enabled = !full, colors = ButtonDefaults.buttonColors(GREEN, Color.White)) { Text(tr(if (full) "Full" else "Join")) }
    }
}
