package app.ghosting

import androidx.compose.material.icons.outlined.BookmarkBorder
import uniffi.ghosting_ffi.inviteName
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.TextButton
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AccountCircle
import androidx.compose.material.icons.filled.Forum
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Verified
import androidx.compose.material.icons.outlined.AccountCircle
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.Forum
import androidx.compose.material.icons.outlined.GroupAdd
import androidx.compose.material.icons.outlined.PersonAdd
import androidx.compose.material.icons.outlined.QrCode2
import androidx.compose.material.icons.outlined.QrCodeScanner
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import uniffi.ghosting_ffi.qr
import uniffi.ghosting_ffi.shortId

/** What the floating bar covers at the bottom of a tab. */
val TAB_SPACE = 92.dp

/** Space at the end of a tab's page: the floating bar and what the phone itself puts there. */
@Composable
fun tabSpace() = TAB_SPACE + WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()

/** The four tabs; the pages run on behind the floating bar. */
@Composable
fun HomeScreen(s: AppState, tab: Screen) = Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
    val saved = rememberSaveableStateHolder()
    AnimatedContent(
        tab, Modifier.fillMaxSize(),
        transitionSpec = { fadeIn(tween(200)) + scaleIn(tween(240), 0.97f) togetherWith fadeOut(tween(100)) }, label = "tab",
    ) { t ->
        saved.SaveableStateProvider(t.toString()) {
            when (t) {
                Screen.Contacts -> ContactsScreen(s)
                Screen.Settings -> SettingsScreen(s)
                Screen.Profile -> ProfileScreen(s)
                else -> ChatListScreen(s)
            }
        }
    }
    val tabs = listOf(Screen.Chats, Screen.Contacts, Screen.Settings, Screen.Profile)
    Floating(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(horizontal = 20.dp, vertical = 10.dp).widthIn(max = 400.dp).fillMaxWidth()) {
        Segments(tabs.size, tabs.indexOf(tab), Modifier.padding(5.dp).height(56.dp)) {
            val unread = s.chats.count { !it.muted && it.unread > 0u }
            TabItem(s, Screen.Chats, tr("Chats"), tab, unread) { on, tint -> Icon(if (on) Icons.Filled.Forum else Icons.Outlined.Forum, null, tint = tint) }
            TabItem(s, Screen.Contacts, tr("Contacts"), tab) { on, tint -> Icon(if (on) Icons.Filled.AccountCircle else Icons.Outlined.AccountCircle, null, tint = tint) }
            TabItem(s, Screen.Settings, tr("Settings"), tab) { on, tint -> Icon(if (on) Icons.Filled.Settings else Icons.Outlined.Settings, null, tint = tint) }
            TabItem(s, Screen.Profile, tr("Profile"), tab) { _, _ -> MyAvatar(s, 25.dp) }
        }
    }
}

/** My own picture, or the first letter of my name. */
@Composable
fun MyAvatar(s: AppState, size: Dp) {
    val me = s.me ?: return
    val name = remember(s.tick) { s.ghost?.profileName() ?: "" }
    val tag = remember(s.tick) { s.ghost?.person(me)?.photo }
    Avatar(name.ifBlank { me }, size, photo = s.photo(me, tag))
}

@Composable
private fun RowScope.TabItem(s: AppState, to: Screen, label: String, now: Screen, count: Int = 0, icon: @Composable (Boolean, Color) -> Unit) {
    val here = to == now
    val source = remember { MutableInteractionSource() }
    val pop by animateFloatAsState(if (here) 1.1f else 1f, spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMediumLow), label = "tab")
    val ink by animateColorAsState(if (here) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface, label = "ink")
    Column(
        Modifier.weight(1f).fillMaxHeight().clip(CircleShape).selectable(here, source, ripple(), role = Role.Tab) { s.screen = to },
        Arrangement.spacedBy(2.dp, Alignment.CenterVertically), Alignment.CenterHorizontally,
    ) {
        BadgedBox({
            androidx.compose.animation.AnimatedVisibility(count > 0, enter = scaleIn() + fadeIn(), exit = scaleOut() + fadeOut()) {
                Badge(containerColor = strongColor, contentColor = onStrong) { Text(if (count > 99) "99+" else count.toString()) }
            }
        }, Modifier.graphicsLayer { scaleX = pop; scaleY = pop }) { icon(here, ink) }
        Text(label, color = ink, style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** People I have a chat with, by name. */
@Composable
private fun contacts(s: AppState) = remember(s.chats) { s.chats.filter { !it.group && it.accepted && !it.blocked && !it.notes }.sortedBy { it.name.lowercase() } }

/** The first line of a tab: its name, and round buttons on the right. */
@Composable
fun TabTitle(title: String, actions: @Composable RowScope.() -> Unit = {}) = Row(
    Modifier.statusBarsPadding().fillMaxWidth().padding(start = 22.dp, end = 14.dp, top = 6.dp, bottom = 6.dp).height(48.dp),
    Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
) {
    Box(Modifier.weight(1f)) { BarTitle(title) }
    actions()
}

@Composable
fun ContactsScreen(s: AppState) = Column(Modifier.fillMaxSize()) {
    var qr by remember { mutableStateOf(false) }
    TabTitle(tr("Contacts")) { BarButton(Icons.Outlined.QrCode2, tr("My QR code")) { qr = true } }
    People(s, Modifier, tabSpace())
    if (qr) MyQrSheet(s) { qr = false }
}

@Composable
fun NewChatScreen(s: AppState) = Scaffold(topBar = { BackBar(tr("New chat"), { s.back() }) }) { pad ->
    People(s, Modifier.padding(top = pad.calculateTopPadding()), pad.calculateBottomPadding())
}

@Composable
private fun People(s: AppState, modifier: Modifier, bottom: Dp) {
    val people = contacts(s)
    LazyColumn(modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = bottom)) {
        item { ActionRow(Icons.Outlined.GroupAdd, tr("New group"), Tile.green) { s.openFrom(Screen.NewGroup) } }
        item { ActionRow(Icons.Outlined.PersonAdd, tr("Add contact"), Tile.blue) { s.openFrom(Screen.AddContact) } }
        item { ActionRow(Icons.Outlined.BookmarkBorder, tr("Saved messages"), Tile.violet) { s.ghost?.openNotes()?.let { s.refresh(); s.screen = Screen.Conversation(it) } } }
        if (people.isNotEmpty()) item { Label(tr("Contacts")) }
        items(people, key = { it.id }) { c ->
            PersonRow(c.name, s.photo(c.id, c.photo), Modifier.animateItem(), if (c.verified) tr("Verified") else shortId(c.id), c.dev) { s.screen = Screen.Conversation(c.id) }
        }
    }
}

@Composable
fun Label(text: String) = Text(
    text, Modifier.padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 6.dp),
    style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary,
)

@Composable
private fun ActionRow(icon: ImageVector, title: String, color: Color, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 20.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically,
) {
    Box(Modifier.size(46.dp).background(color.copy(alpha = 0.16f), CircleShape), Alignment.Center) { Icon(icon, null, tint = color) }
    Text(title, Modifier.padding(start = 16.dp), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Medium)
}

@Composable
fun PersonRow(name: String, photo: ImageBitmap?, modifier: Modifier = Modifier, sub: String? = null, dev: Boolean = false, trailing: @Composable () -> Unit = {}, lead: (@Composable () -> Unit)? = null, onClick: (() -> Unit)?) = Row(
    modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).padding(horizontal = 20.dp, vertical = 8.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    if (lead != null) lead() else Avatar(name, 46.dp, photo = photo)
    Column(Modifier.weight(1f).padding(horizontal = 16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(whoText(name), Modifier.weight(1f, fill = false), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (dev) DevTag(Modifier.padding(start = 4.dp))
        }
        sub?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1) }
    }
    trailing()
}

@Composable
fun AddContactScreen(s: AppState) {
    var id by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var scanning by remember { mutableStateOf(false) }
    var qr by remember { mutableStateOf(false) }
    var joining by remember { mutableStateOf<String?>(null) }
    fun add(code: String) {
        if (inviteName(code) != null) { joining = code; return }
        val g = s.ghost ?: return
        runCatching { g.addContact(code, name) }
            .onSuccess { s.refresh(); s.screen = Screen.Conversation(it) }
            .onFailure { error = it.message }
    }
    Page(tr("Add contact"), s) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            BigChoice(Icons.Outlined.QrCodeScanner, tr("Scan QR code"), Tile.blue, Modifier.weight(1f)) { scanning = true }
            BigChoice(Icons.Outlined.QrCode2, tr("My QR code"), Tile.violet, Modifier.weight(1f)) { qr = true }
        }
        Section(tr("Or paste an ID or an invite link")) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Field(id, tr("Friend's ID")) { id = it.trim() }
                Field(name, tr("Name")) { name = it }
                error?.let { Text(rustText(it), color = MaterialTheme.colorScheme.error) }
            }
        }
        BigButton(tr("Start chat"), id.isNotBlank()) { add(id) }
    }
    if (scanning) ScanDialog(tr("Scan a friend's QR"), { scanning = false }) { code ->
        scanning = false
        add(code)
    }
    if (qr) MyQrSheet(s) { qr = false }
    joining?.let { JoinDialog(s, it) { joining = null } }
}

/** Asks before knocking on a group's door: its admin sees my ID. */
@Composable
fun JoinDialog(s: AppState, code: String, onClose: () -> Unit) {
    val name = remember(code) { inviteName(code) } ?: return onClose()
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(tr("Join %s?", name)) },
        text = { Text(tr("Everyone in the group will see you.")) },
        confirmButton = {
            TextButton({
                onClose()
                val had = s.chats.map { it.id }
                s.act { g ->
                    val id = g.join(code)
                    if (id in had) s.screen = Screen.Conversation(id) else s.toast = tr("Asked to join. The group appears when its admin is online.")
                }
            }) { Text(tr("Join")) }
        },
        dismissButton = { TextButton(onClose) { Text(tr("Cancel")) } },
    )
}

@Composable
private fun BigChoice(icon: ImageVector, label: String, color: Color, modifier: Modifier, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Surface(onClick, modifier.press(source), shape = RoundedCornerShape(20.dp), color = cardColor, interactionSource = source) {
        Column(Modifier.padding(18.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
            IconTile(icon, color, 52.dp)
            Text(label, style = MaterialTheme.typography.labelLarge, textAlign = TextAlign.Center)
        }
    }
}

@Composable
fun NewGroupScreen(s: AppState) {
    var name by remember { mutableStateOf("") }
    var picks by remember { mutableStateOf(setOf<String>()) }
    Scaffold(topBar = { BackBar(tr("New group"), { s.back() }) }) { pad ->
        Column(Modifier.padding(pad).consumeWindowInsets(pad).imePadding()) {
            Row(Modifier.padding(horizontal = 20.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Avatar(name.ifBlank { "?" }, 56.dp, group = true)
                Field(name, tr("Group name"), Modifier.weight(1f).padding(start = 16.dp)) { name = it }
            }
            // Who is in so far; a tap takes them out again.
            LazyRow(contentPadding = PaddingValues(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(s.chats.filter { it.id in picks }, key = { it.id }) { c ->
                    Box(Modifier.animateItem().padding(vertical = 8.dp).clip(CircleShape).clickable(onClickLabel = tr("Remove")) { picks = picks - c.id }) {
                        Avatar(c.name, 48.dp, photo = s.photo(c.id, c.photo))
                    }
                }
            }
            Label(tr("Members (%d)", picks.size))
            PickPeople(s, emptyList(), picks, Modifier.weight(1f)) { picks = it }
            BigButton(tr("Create group"), name.isNotBlank() && picks.isNotEmpty(), Modifier.padding(16.dp)) {
                s.ghost?.let { g ->
                    val gid = g.createGroup(name.trim(), picks.toList())
                    s.refresh()
                    s.screen = Screen.Conversation(gid)
                }
            }
        }
    }
}

/** The people I have a chat with, except those in `without`. */
@Composable
fun PickPeople(s: AppState, without: List<String>, picks: Set<String>, modifier: Modifier, onChange: (Set<String>) -> Unit) {
    val people = contacts(s).filter { it.id !in without }
    LazyColumn(modifier) {
        if (people.isEmpty()) item { Text(tr("No contacts yet"), Modifier.padding(20.dp), color = MaterialTheme.colorScheme.onSurfaceVariant) }
        items(people, key = { it.id }) { c ->
            val on = c.id in picks
            PersonRow(c.name, s.photo(c.id, c.photo), Modifier.semantics { selected = on }, trailing = { Tick(on) }) { onChange(if (on) picks - c.id else picks + c.id) }
        }
    }
}

/** A round check mark that pops in. */
@Composable
fun Tick(on: Boolean, size: Dp = 24.dp) {
    val k by animateFloatAsState(if (on) 1f else 0f, spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMedium), label = "tick")
    Box(Modifier.size(size).border(2.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.6f), CircleShape), Alignment.Center) {
        Box(Modifier.size(size).graphicsLayer { scaleX = k; scaleY = k; alpha = k.coerceIn(0f, 1f) }.background(strongColor, CircleShape), Alignment.Center) {
            Icon(Icons.Outlined.Check, null, Modifier.size(size * 0.66f), tint = onStrong)
        }
    }
}
