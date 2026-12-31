package app.ghosting

import android.content.Intent
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Cyclone
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.PhonelinkSetup
import androidx.compose.material.icons.filled.Save
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.Fingerprint
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import kotlinx.coroutines.launch
import uniffi.ghosting_ffi.Ghost
import uniffi.ghosting_ffi.newPhrase
import uniffi.ghosting_ffi.profileHasRecovery

private enum class Step { WELCOME, SIGN_IN, CREATE, LINK }

/** Welcome / create / sign in / unlock: everything before the keys are in memory. */
@Composable
fun StartScreen(s: AppState, activity: FragmentActivity) {
    var step by remember { mutableStateOf(Step.WELCOME) }
    var pass by remember { mutableStateOf("") }
    var confirm by remember { mutableStateOf("") }
    var proxy by remember { mutableStateOf("") }
    var tor by remember { mutableStateOf(false) }
    var network by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf(s.startMessage) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    fun go() {
        if (busy) return
        if (!s.exists && pass != confirm) {
            error = "Passwords don't match"
            return
        }
        busy = true
        error = null
        val link = step == Step.LINK
        scope.launch {
            val p = pass
            val r = bg {
                if (s.exists) Ghost.unlock(s.path, p, s.listener)
                else Ghost.create(s.path, p, SERVER, if (tor) TOR else proxy.trim().ifEmpty { null }, "Android · ${Build.MODEL}", link, s.listener)
            }
            busy = false
            pass = ""
            confirm = ""
            r.onSuccess {
                if (s.exists) return@onSuccess s.opened(it)
                s.openedNew(it)
                if (!link) s.newWords = newPhrase()
            }.onFailure { error = it.message }
        }
    }

    BackHandler(!s.exists && step != Step.WELCOME && !busy) { step = if (step == Step.LINK) Step.SIGN_IN else Step.WELCOME; error = null }
    val quick = s.exists && BiometricKey.isEnabled(activity)
    fun quickUnlock() {
        val reset = "Quick unlock was reset (screen lock or biometrics changed). Use your password."
        val cipher = BiometricKey.decryptCipher(activity) ?: run { error = reset; return }
        BiometricKey.prompt(activity, tr("Unlock Ghosting"), cipher, onSuccess = { c ->
            val key = runCatching { BiometricKey.load(activity, c) }.getOrElse { error = BiometricKey.failed(activity, it); return@prompt }
            busy = true
            scope.launch {
                val r = bg { Ghost.unlockWithKey(s.path, key, s.listener) }
                key.fill(0)
                busy = false
                r.onSuccess { s.opened(it) }.onFailure { error = it.message }
            }
        }, onError = { error = it })
    }
    LaunchedEffect(Unit) { s.openWithoutAsking() }
    LaunchedEffect(s.startMessage) { s.startMessage?.let { error = it } }
    // Ask once, and only when the app is in front (an auto-lock can happen in the background).
    var asked by remember { mutableStateOf(false) }
    LaunchedEffect(s.inactive) {
        if (quick && !s.lockOff && !asked && !s.inactive) {
            asked = true
            quickUnlock()
        }
    }

    var recovering by remember { mutableStateOf(false) }
    val canRecover = remember(s.exists) { s.exists && profileHasRecovery(s.path) }
    if (recovering) RecoverDialog(s, activity) { recovering = false }
    var signingIn by remember { mutableStateOf(false) }
    if (signingIn) RecoverDialog(s, activity, signIn = true) { signingIn = false }
    var backup by remember { mutableStateOf<ByteArray?>(null) }
    backup?.let { RecoverDialog(s, activity, it) { backup = null } }
    val pickBackup = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) scope.launch { bg { readPicked(activity, uri).bytes }.onSuccess { backup = it }.onFailure { error = it.message } }
    }

    Column(
        Modifier.fillMaxSize().safeDrawingPadding().imePadding().verticalScroll(rememberScrollState()).padding(28.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(14.dp, Alignment.CenterVertically),
    ) {
        Spacer(Modifier.height(24.dp))
        Image(painterResource(R.drawable.logo), null, Modifier.size(if (step == Step.WELCOME) 136.dp else 96.dp).floating())
        Text("Ghosting", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.Bold)
        if (s.exists && s.lockOff) {
            CircularProgressIndicator()
            return@Column
        }
        if (!s.exists && step == Step.WELCOME) {
            Text(
                tr("End-to-end encrypted chat\nNo phone number, no email"),
                textAlign = TextAlign.Center, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            error?.let { Text(rustText(it), color = MaterialTheme.colorScheme.error, textAlign = TextAlign.Center) }
            Spacer(Modifier.height(24.dp))
            BigButton(tr("Create new account")) { step = Step.CREATE }
            FilledTonalButton({ step = Step.SIGN_IN; error = null }, Modifier.fillMaxWidth().height(52.dp), shape = RoundedCornerShape(16.dp)) { Text(tr("I have an account"), style = MaterialTheme.typography.titleMedium) }
            return@Column
        }
        if (!s.exists && step == Step.SIGN_IN) {
            Text(tr("How do you want to sign in?"), textAlign = TextAlign.Center, color = MaterialTheme.colorScheme.onSurfaceVariant)
            error?.let { Text(rustText(it), color = MaterialTheme.colorScheme.error, textAlign = TextAlign.Center) }
            Section {
                SettingRow(Icons.Filled.PhonelinkSetup, tr("With my other device"), sub = tr("It scans a code. Your chats come along.")) { step = Step.LINK }
                SettingRow(Icons.Filled.Key, tr("With my 12 words"), sub = tr("If the other device is gone")) { signingIn = true }
                SettingRow(Icons.Filled.Save, tr("From a backup file"), sub = tr("Also needs the 12 words")) { pickBackup.launch("*/*") }
            }
            TextButton({ step = Step.WELCOME; error = null }) { Text(tr("Back")) }
            return@Column
        }
        if (!s.exists) Text(
            tr("Choose a password. The app opens without it until you turn on the app lock in Settings."),
            textAlign = TextAlign.Center, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        OutlinedTextField(
            pass, { pass = it }, Modifier.fillMaxWidth(), label = { Text(tr("Password")) }, singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = if (s.exists) ImeAction.Done else ImeAction.Next),
            keyboardActions = KeyboardActions(onDone = { go() }),
            shape = RoundedCornerShape(14.dp),
        )
        if (!s.exists) {
            OutlinedTextField(
                confirm, { confirm = it }, Modifier.fillMaxWidth(), label = { Text(tr("Confirm password")) }, singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { go() }),
                shape = RoundedCornerShape(14.dp),
            )
            if (network) SwitchRow(Icons.Filled.Cyclone, tr("Use Tor"), tor) { tor = it }
            if (network && !tor) {
                Field(proxy, tr("SOCKS5 proxy"), hint = "127.0.0.1:1080") { proxy = it }
            }
        }
        error?.let { Text(rustText(it), color = MaterialTheme.colorScheme.error, textAlign = TextAlign.Center) }
        BigButton(tr(if (s.exists) "Unlock" else if (step == Step.LINK) "Next" else "Create account"), pass.isNotEmpty(), busy = busy) { go() }
        if (quick) FilledTonalButton(::quickUnlock, Modifier.fillMaxWidth().height(52.dp), enabled = !busy, shape = RoundedCornerShape(16.dp)) {
            Icon(Icons.Outlined.Fingerprint, null)
            Spacer(Modifier.size(8.dp))
            Text(tr("Quick unlock"))
        }
        if (canRecover) TextButton({ recovering = true }) { Text(tr("Forgot password? Use recovery phrase")) }
        if (!s.exists) {
            if (!network) TextButton({ network = true }) { Text(tr("Tor or proxy")) }
            TextButton({ step = if (step == Step.LINK) Step.SIGN_IN else Step.WELCOME; error = null }) { Text(tr("Back")) }
        }
        if (!canRecover) Text(
            tr("A forgotten password can't be recovered."),
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center,
        )
    }
}

/** A new device shows this QR; the primary device scans it (Settings → Linked devices). */
@Composable
fun LinkWaitScreen(s: AppState) {
    val ctx = LocalContext.current
    val code = remember(s.ghost) { s.ghost?.linkCode() ?: "" }
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(28.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
    ) {
        Text(tr("Link this phone to your account"), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
        Text(
            tr("On your main device: Settings → Linked devices → Link a new device") + "\n\n" + tr("To move here for good: Settings → Backup and recovery → Move to a new device"),
            textAlign = TextAlign.Center, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        QrImage(code, 240.dp)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            OutlinedButton({ s.copy(code); s.toast = tr("Code copied") }) {
                Icon(Icons.Outlined.ContentCopy, null)
                Text("  " + tr("Copy"))
            }
            OutlinedButton({
                ctx.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, code), null))
            }) {
                Icon(Icons.Outlined.Share, null)
                Text("  " + tr("Share"))
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
            Text(tr(if (s.online) "Waiting for the main device…" else "Connecting to the server…"), color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (!s.lockOff) TextButton({ s.lock() }) { Text(tr("Lock")) }
    }
    Toast(s)
}
