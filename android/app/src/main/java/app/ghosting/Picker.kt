package app.ghosting

import android.content.res.Configuration
import android.view.ContextThemeWrapper
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.emoji2.emojipicker.EmojiPickerView
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import uniffi.ghosting_ffi.FileView
import uniffi.ghosting_ffi.MsgKind

/** The panel under the message box: emoji (into the text), stickers and GIFs (sent right away). */
@Composable
fun EmojiPanel(s: AppState, onEmoji: (String) -> Unit, onSend: (PickedFile) -> Unit) {
    var tab by remember { mutableIntStateOf(0) }
    Column(Modifier.fillMaxWidth().height(320.dp)) {
        PrimaryTabRow(tab) {
            listOf(tr("Emoji"), tr("Stickers"), "GIF").forEachIndexed { i, label ->
                Tab(tab == i, { tab = i }, text = { Text(label) })
            }
        }
        when (tab) {
            0 -> Emojis(onEmoji)
            1 -> Stickers(onSend)
            else -> Gifs(s, onSend)
        }
    }
}

@Composable
fun Emojis(onEmoji: (String) -> Unit) {
    val base = LocalContext.current
    val dark = LocalDark.current
    AndroidView(
        {
            // The picker is a classic View: give it colours that match the app theme, not only the phone's.
            val config = Configuration(base.resources.configuration).apply {
                val night = if (dark) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
                uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or night
            }
            val themed = ContextThemeWrapper(
                base.createConfigurationContext(config),
                if (dark) android.R.style.Theme_DeviceDefault else android.R.style.Theme_DeviceDefault_Light,
            )
            EmojiPickerView(themed).apply { setOnEmojiPickedListener { onEmoji(it.emoji) } }
        },
        Modifier.fillMaxSize(),
    )
}

@Composable
private fun Stickers(onSend: (PickedFile) -> Unit) {
    val scope = rememberCoroutineScope()
    val previews = remember { STICKERS.associateWith { stickerBitmap(it, 192).asImageBitmap() } }
    LazyVerticalGrid(GridCells.Fixed(3), Modifier.fillMaxSize().padding(8.dp)) {
        items(STICKERS) { mood ->
            Image(
                previews.getValue(mood), mood,
                Modifier.aspectRatio(1f).padding(8.dp).clickable {
                    scope.launch { bg { PickedFile("sticker_$mood.png", stickerBitmap(mood).encode(png = true)) }.onSuccess(onSend) }
                },
            )
        }
    }
}

/** GIFs already in the chats (read from the encrypted store), plus one from the phone. */
@Composable
private fun Gifs(s: AppState, onSend: (PickedFile) -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) scope.launch {
            bg { cleanImage(readPicked(ctx, uri)) }
                .onSuccess { if (isGif(it.name)) onSend(it) }
                .onFailure { s.toast = errorText(it) }
        }
    }
    val found by produceState(emptyList<ByteArray>()) {
        val list = mutableListOf<ByteArray>()
        for (chat in s.chats) {
            val ghost = s.ghost ?: break
            val gifs = bg { ghost.messages(chat.id).filter { it.kind == MsgKind.FILE && it.fileState == FileView.READY && isGif(it.text) }.takeLast(12) }.getOrDefault(emptyList())
            for (m in gifs) {
                ensureActive()
                val bytes = bg { ghost.fileData(chat.id, m.id) }.getOrNull() ?: continue
                if (list.none { it.contentEquals(bytes) }) list.add(bytes)
                if (list.size >= 30) break
            }
            value = list.toList()
            if (list.size >= 30) break
        }
    }
    Column(Modifier.fillMaxSize().padding(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Button({ pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.SingleMimeType("image/gif"))) }) {
            Text(tr("Add a GIF"))
        }
        if (found.isEmpty()) Text(
            tr("GIFs from your chats appear here"),
            Modifier.padding(24.dp), textAlign = TextAlign.Center, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        LazyVerticalGrid(
            GridCells.Fixed(3), Modifier.fillMaxSize().padding(top = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            items(found) { bytes ->
                Box(Modifier.aspectRatio(1f).clip(RoundedCornerShape(12.dp))) {
                    GifImage(bytes, Modifier.fillMaxSize())
                    // Above the ImageView, so the tap reaches Compose.
                    Surface(Modifier.fillMaxSize().clickable { onSend(PickedFile(photoName("gif"), bytes)) }, color = androidx.compose.ui.graphics.Color.Transparent) {}
                }
            }
        }
    }
}
