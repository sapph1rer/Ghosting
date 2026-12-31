package app.ghosting

import android.os.Build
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.filled.Cyclone
import androidx.compose.material.icons.outlined.Key
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.fragment.app.FragmentActivity
import kotlinx.coroutines.launch
import uniffi.ghosting_ffi.Ghost

/*
 * The 12 words, from GhostAuth: they reset a forgotten password and bring the account to a new device.
 * Dialog windows inherit FLAG_SECURE, so the words can't be screenshotted while that is on.
 */

private val fullScreen = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)

@Composable
fun PasswordField(value: String, label: String, onChange: (String) -> Unit) = OutlinedTextField(
    value, onChange, Modifier.fillMaxWidth(), label = { Text(label) }, singleLine = true,
    visualTransformation = PasswordVisualTransformation(),
    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
    shape = RoundedCornerShape(14.dp),
)

/** Settings: asks for the password, then shows the new words once. */
@Composable
fun MakeRecoveryDialog(s: AppState, made: Boolean, onClose: () -> Unit, onChanged: (Boolean) -> Unit) {
    var pass by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var phrase by remember { mutableStateOf<String?>(null) }
    var more by remember { mutableStateOf(false) }
    var extra by remember { mutableStateOf("") }
    var again by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()

    phrase?.let {
        RecoveryPhraseDialog(it, s.primary, onDone = onClose)
        return
    }
    AlertDialog(
        onDismissRequest = { if (!busy) onClose() },
        title = { Text(tr("Recovery phrase")) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
                Text(tr("Enter your password. A new phrase replaces the old one."))
                PasswordField(pass, tr("Password")) { pass = it }
                if (more) {
                    PasswordField(extra, tr("Extra password")) { extra = it }
                    PasswordField(again, tr("Confirm password")) { again = it }
                    Text(tr("Signing in on a new device then needs the 12 words and this password. Forget it, and the words alone don't bring the account back."), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                } else if (s.primary) TextButton({ more = true }, enabled = !busy) { Text(tr("Add an extra password")) }
                error?.let { Text(rustText(it), color = MaterialTheme.colorScheme.error) }
                if (made) TextButton({
                    runCatching { s.ghost?.removeRecovery() }
                        .onSuccess { onChanged(false); onClose() }.onFailure { error = it.message }
                }, enabled = !busy) { Text(tr("Turn off"), color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            TextButton({
                val g = s.ghost ?: return@TextButton
                val p = pass
                val x = extra
                if (x != again) {
                    error = "Passwords don't match"
                    return@TextButton
                }
                busy = true
                error = null
                scope.launch {
                    bg { g.createRecovery(p, x) }
                        .onSuccess { pass = ""; phrase = it; onChanged(true) }
                        .onFailure { error = it.message }
                    busy = false
                }
            }, enabled = !busy && pass.isNotEmpty()) {
                if (busy) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Text(tr("Create"))
            }
        },
        dismissButton = { TextButton(onClose, enabled = !busy) { Text(tr("Cancel")) } },
    )
}

/** The new phrase, full screen. Only the button closes it, so a stray tap can't lose it. */
@Composable
fun RecoveryPhraseDialog(phrase: String, main: Boolean = true, onSkip: (() -> Unit)? = null, onDone: () -> Unit) = Dialog(
    {}, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false, dismissOnBackPress = false),
) {
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(Modifier.safeDrawingPadding().padding(horizontal = 24.dp, vertical = 16.dp)) {
            Column(
                Modifier.weight(1f).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp), horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Spacer(Modifier.height(12.dp))
                Icon(Icons.Outlined.Key, null, Modifier.size(48.dp), tint = MaterialTheme.colorScheme.primary)
                Text(tr("Your recovery phrase"), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
                Text(tr(if (main) "They are your way in: with them you sign in on a new device. Write them down in order, they are shown only once." else "Write the words down in order. They are shown only once."), color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
                Spacer(Modifier.height(8.dp))
                // Two columns, read top to bottom like a paper list.
                val words = phrase.split(' ')
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    listOf(0 until 6, 6 until 12).forEach { range ->
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            range.forEach { i ->
                                Surface(Modifier.fillMaxWidth(), shape = RoundedCornerShape(14.dp), color = MaterialTheme.colorScheme.surfaceContainerHigh) {
                                    Row(Modifier.padding(horizontal = 14.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                                        Text("${i + 1}", Modifier.width(26.dp), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)
                                        Text(words[i], style = MaterialTheme.typography.titleMedium)
                                    }
                                }
                            }
                        }
                    }
                }
                Text(
                    tr("Keep them on paper, and never share them: whoever has them can take your account."),
                    style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center,
                )
            }
            Button(onDone, Modifier.fillMaxWidth().height(52.dp)) { Text(tr("I wrote it down")) }
            onSkip?.let { TextButton(it, Modifier.fillMaxWidth()) { Text(tr("Later")) } }
        }
    }
}

/**
 * Forgot the password: one numbered box per word, as on the paper. A space jumps to the next box;
 * pasting the whole phrase fills them all. With a `backup` file, or to `signIn`, the account comes to this new device.
 */
@Composable
fun RecoverDialog(s: AppState, activity: FragmentActivity, backup: ByteArray? = null, signIn: Boolean = false, onDismiss: () -> Unit) {
    val words = remember { mutableStateListOf(*Array(12) { "" }) }
    val focus = remember { List(12) { FocusRequester() } }
    var pass by remember { mutableStateOf("") }
    var confirm by remember { mutableStateOf("") }
    var more by remember { mutableStateOf(false) }
    var extra by remember { mutableStateOf("") }
    var network by remember { mutableStateOf(false) }
    var tor by remember { mutableStateOf(false) }
    var proxy by remember { mutableStateOf("") }
    val fresh = backup != null || signIn
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    fun type(i: Int, text: String) {
        if (text.none { it.isWhitespace() || it == '-' }) {
            words[i] = text.lowercase()
            return
        }
        val parts = text.lowercase().split(Regex("[\\s-]+")).filter { it.isNotEmpty() }
        if (parts.isEmpty()) return
        val start = if (parts.size >= 12) 0 else i
        parts.take(12 - start).forEachIndexed { k, w -> words[start + k] = w }
        focus[minOf(start + parts.size, 11)].requestFocus()
    }

    fun reset() {
        if (pass != confirm) {
            error = "Passwords don't match"
            return
        }
        val phrase = words.joinToString(" ")
        val p = pass
        val x = extra
        busy = true
        error = null
        scope.launch {
            val r = bg {
                if (backup != null) Ghost.restore(s.path, backup, phrase, x, p, "Android · ${Build.MODEL}", s.listener)
                else if (signIn) Ghost.signIn(s.path, SERVER, if (tor) TOR else proxy.trim().ifEmpty { null }, phrase, x, p, "Android · ${Build.MODEL}", s.listener)
                else Ghost.recover(s.path, phrase, p, s.listener)
            }
            busy = false
            r.onSuccess {
                if (fresh) return@onSuccess s.openedNew(it)
                s.forgetKeys() // the storage key changed
                s.opened(it)
            }.onFailure { error = it.message }
        }
    }

    Dialog({ if (!busy) onDismiss() }, fullScreen) {
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            Column(
                Modifier.safeDrawingPadding().imePadding().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                IconButton(onDismiss, enabled = !busy) { Icon(Icons.AutoMirrored.Outlined.ArrowBack, tr("Back")) }
                Text(tr(if (backup != null) "Restore from a backup" else if (signIn) "Sign in" else "Recovery phrase"), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.SemiBold)
                Text(
                    tr(
                        if (backup != null) "Type the 12 words that belong to the backup. Your old main device is locked out."
                        else if (signIn) "Type your 12 words and choose a password for this device. It becomes your main device."
                        else "Type the 12 words in order, then choose a new password.",
                    ),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    listOf(0 until 6, 6 until 12).forEach { range ->
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            range.forEach { i ->
                                OutlinedTextField(
                                    words[i], { type(i, it) }, Modifier.fillMaxWidth().focusRequester(focus[i]), singleLine = true,
                                    shape = RoundedCornerShape(14.dp),
                                    prefix = { Text("${i + 1}", Modifier.width(26.dp), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge) },
                                    // Password type: the keyboard neither suggests nor learns the words.
                                    keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password, imeAction = ImeAction.Next),
                                )
                            }
                        }
                    }
                }
                if (fresh) {
                    if (more) PasswordField(extra, tr("Extra password")) { extra = it }
                    else TextButton({ more = true }) { Text(tr("I set an extra password")) }
                }
                PasswordField(pass, tr("New password (8+ characters)")) { pass = it }
                PasswordField(confirm, tr("Confirm password")) { confirm = it }
                if (signIn) {
                    if (!network) TextButton({ network = true }) { Text(tr("Tor or proxy")) }
                    else SwitchRow(Icons.Filled.Cyclone, tr("Use Tor"), tor) { tor = it }
                    if (network && !tor) Field(proxy, tr("SOCKS5 proxy"), hint = "127.0.0.1:1080") { proxy = it }
                }
                error?.let { Text(rustText(it), color = MaterialTheme.colorScheme.error) }
                Button(::reset, Modifier.fillMaxWidth().height(52.dp), enabled = !busy && pass.isNotEmpty() && words.all { it.isNotEmpty() }) {
                    if (busy) CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp) else Text(tr(if (backup != null) "Restore" else if (signIn) "Sign in" else "Reset password"))
                }
                Spacer(Modifier.height(16.dp))
            }
        }
    }
}
