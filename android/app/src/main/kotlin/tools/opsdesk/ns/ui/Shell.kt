package tools.opsdesk.ns.ui

import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import tools.opsdesk.ns.AppModel
import tools.opsdesk.ns.BuildConfig
import tools.opsdesk.ns.R
import tools.opsdesk.ns.Session
import tools.opsdesk.ns.Zone

/** A message at the bottom of a page, with an optional Undo. */
class Notice(val message: String, val severity: Severity = Severity.SUCCESS, val undo: (() -> Unit)? = null)

/** One page of the app. It keeps its state while the person can still go back to it. */
abstract class Page {
    val list = LazyListState()
    var notice by mutableStateOf<Notice?>(null)

    @Composable
    abstract fun Show()

    /** Whether going back first does something inside the page. */
    open val canGoBack get() = false
    open fun back() = Unit
}

@Composable
fun App(app: AppModel) = FluentTheme {
    Box(Modifier.fillMaxSize().background(mica())) {
        // Read together, as foldable phones change both while the app is open.
        val width = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
        val docked = width >= 840.dp // Windows keeps the menu open when there is room for it
        CompositionLocalProvider(LocalWide provides (width - (if (docked) MENU else 0.dp) >= 640.dp)) {
            val session = app.session
            val start = app.start
            if (start != null || session == null) start?.Show()
            else Shell(app, session, docked)
            app.dialogs.shown?.invoke()
        }
    }
}

private val MENU = 300.dp

@Composable
private fun Shell(app: AppModel, session: Session, docked: Boolean) {
    val inside = app.page?.takeIf { it.canGoBack }
    BackHandler(app.menuOpen || inside != null || app.pages.size > 1) {
        if (app.menuOpen) app.menuOpen = false else if (inside != null) inside.back() else app.back()
    }
    Column(Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))) {
        TitleBar(session.label, if (docked) null else ({ app.menuOpen = true }))
        Row(Modifier.weight(1f)) {
            if (docked) Menu(app, session, Modifier.width(MENU))
            Column(Modifier.weight(1f).fillMaxHeight().clip(RoundedCornerShape(topStart = if (docked) 8.dp else 0.dp)).background(colours.layer)) {
                session.account?.let { Box(Modifier.fillMaxWidth().height(4.dp).background(colourOf(it))) }
                app.page?.Show()
            }
        }
    }
    if (!docked) {
        AnimatedVisibility(app.menuOpen, enter = fadeIn(), exit = fadeOut()) {
            Box(Modifier.fillMaxSize().background(colours.smoke).clickable(null, null, onClickLabel = "Close menu") { app.menuOpen = false })
        }
        AnimatedVisibility(app.menuOpen, enter = slideInHorizontally { -it }, exit = slideOutHorizontally { -it }) {
            Column(
                Modifier.fillMaxHeight().widthIn(max = 320.dp).fillMaxWidth(0.85f).clip(RoundedCornerShape(topEnd = 8.dp, bottomEnd = 8.dp)).background(colours.flyout)
                    .border(1.dp, colours.flyoutStroke, RoundedCornerShape(topEnd = 8.dp, bottomEnd = 8.dp)).clickable(null, null) { }.semantics { paneTitle = "Menu" }
                    .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Start)),
            ) {
                IconButton(R.drawable.ic_fluent_navigation_24_regular, "Close menu", Modifier.padding(4.dp)) { app.menuOpen = false }
                Menu(app, session, Modifier.fillMaxWidth())
            }
        }
    }
}

/** The app's name, what is open, and the version, which leads to the newest one. */
@Composable
fun TitleBar(subtitle: String, onMenu: (() -> Unit)?) {
    val web = links()
    Row(Modifier.fillMaxWidth().height(48.dp).padding(start = if (onMenu == null) 16.dp else 4.dp, end = 12.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        onMenu?.let { IconButton(R.drawable.ic_fluent_navigation_24_regular, "Open menu", onClick = it) }
        Words("OpsDesk NS", style = Type.caption, maxLines = 1)
        Quiet(subtitle, Modifier.weight(1f), Type.caption, maxLines = 1)
        val source = remember { MutableInteractionSource() }
        Box(
            Modifier.clip(ControlShape).background(colours.control).border(1.dp, colours.controlStroke, ControlShape).focusOutline(source)
                .clickable(source, null, onClickLabel = "Look for a newer version", role = Role.Button) { web("https://github.com/mrzta/dns-management/releases/latest") }.padding(horizontal = 10.dp, vertical = 5.dp),
        ) { Words("Version ${BuildConfig.VERSION_NAME}", style = Type.caption, maxLines = 1) }
    }
}

// ---- The menu -------------------------------------------------------------------------

private class Found(val label: String, val zone: Zone, val filter: String)

private fun find(session: Session, text: String): List<Found> {
    val zones = session.zones.filter { it.name.contains(text, true) }.map { Found(it.name, it, "") }
    val records = session.zones.asSequence().flatMap { zone -> zone.records.asSequence().map { Row(it, zone) } }
        .filter { it.fullName.contains(text, true) || it.value.contains(text, true) }.map { Found("${it.type}  ${it.fullName}  →  ${it.value}", it.zone, it.fullName) }
    return (zones.asSequence() + records).take(12).toList()
}

@Composable
private fun Menu(app: AppModel, session: Session, modifier: Modifier) = Column(modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom))) {
    val search = rememberTextFieldState()
    val typed = search.text.trim().toString()
    val keyboard = LocalSoftwareKeyboardController.current
    val found = if (typed.isEmpty()) emptyList() else find(session, typed)
    val choose = { it: Found ->
        search.clearText()
        keyboard?.hide()
        app.open(it.zone, it.filter)
    }
    TextBox(search, Modifier.padding(horizontal = 16.dp, vertical = 4.dp), name = "Search all domains and records", example = "Search all domains and records", onDone = { found.firstOrNull()?.let(choose) }) {
        Icon(R.drawable.ic_fluent_search_24_regular, Modifier.padding(horizontal = 12.dp), 16.dp, colours.secondary)
    }
    session.account?.let { current ->
        val saved = app.vault.accounts.let { all -> if (all.any { it.id == current.id }) all else listOf(current) + all }
        ComboBox(
            saved.map { it.label } + "Add another account...", saved.indexOfFirst { it.id == current.id }, { at ->
                if (at == saved.size) app.showStart(adding = true) else if (saved[at].id != current.id) app.showStart(saved[at])
            },
            Modifier.padding(horizontal = 16.dp, vertical = 4.dp), name = "Account", dots = saved.map(::colourOf) + Color.Transparent,
        )
    }
    // One key can reach several Cloudflare accounts, so show which domain belongs to which.
    val groups = remember(session) { session.zones.groupBy { it.accountName }.toSortedMap(String.CASE_INSENSITIVE_ORDER) }
    LazyColumn(Modifier.weight(1f).padding(top = 4.dp)) {
        if (typed.isNotEmpty()) {
            if (found.isEmpty()) item { Quiet("Nothing found.", Modifier.padding(16.dp)) }
            items(found) { MenuItem(R.drawable.ic_fluent_globe_24_regular, it.label, false, lines = 2) { choose(it) } }
            return@LazyColumn
        }
        item { MenuItem(R.drawable.ic_fluent_home_24_regular, "Overview", app.page is OverviewPage) { app.go(app.pages.find { it is OverviewPage } ?: OverviewPage(app)) } }
        for ((name, zones) in groups) {
            item { Words(if (groups.size == 1) "Domains" else name, Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 6.dp).semantics { heading() }, Type.strong) }
            items(zones, { it.id }) { zone ->
                MenuItem(R.drawable.ic_fluent_globe_24_regular, zone.name, (app.page as? ZonePage)?.zone === zone, zone.attention) { app.open(zone) }
            }
        }
    }
    MenuItem(R.drawable.ic_fluent_apps_list_24_regular, "All features", app.page is ExplorePage) { app.go(app.pages.find { it is ExplorePage } ?: ExplorePage(app)) }
    MenuItem(R.drawable.ic_fluent_history_24_regular, "History and undo", app.page is HistoryPage) { app.go(app.pages.find { it is HistoryPage } ?: HistoryPage(app)) }
    MenuItem(R.drawable.ic_fluent_person_24_regular, "Accounts", app.page is AccountsPage) { app.go(app.pages.find { it is AccountsPage } ?: AccountsPage(app)) }
    Spacer(Modifier.height(8.dp))
}

/** @param attention How many things there are to look at. */
@Composable
private fun MenuItem(@DrawableRes icon: Int, text: String, selected: Boolean, attention: Int = 0, lines: Int = 1, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    Row(
        Modifier.padding(horizontal = 4.dp, vertical = 2.dp).fillMaxWidth().clip(ControlShape).background(if (selected || pressed) colours.subtle else Color.Transparent).focusOutline(source)
            .selectable(selected, source, null, role = Role.Tab, onClick = onClick)
            .then(if (attention == 0) Modifier else Modifier.semantics { stateDescription = "$attention to look at" })
            .defaultMinSize(minHeight = 44.dp).padding(end = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Pill(selected)
        Icon(icon, Modifier.padding(horizontal = 12.dp), 18.dp)
        Words(text, Modifier.weight(1f), maxLines = lines)
        if (attention > 0) Box(Modifier.padding(start = 8.dp).heightIn(min = 18.dp).widthIn(min = 18.dp).clip(CircleShape).background(colours.accent).padding(horizontal = 5.dp).clearAndSetSemantics { }, Alignment.Center) {
            Words("$attention", style = Type.caption.copy(fontSize = 11.sp, fontWeight = FontWeight.Medium), colour = colours.onAccent)
        }
    }
}

// ---- What every page has ------------------------------------------------------------------

/** A page that scrolls, with its message at the bottom, where Undo is easy to reach. */
@Composable
fun Page.Scrolling(gap: Int = 12, content: LazyListScope.() -> Unit) = Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom))) {
    LazyColumn(Modifier.weight(1f).fillMaxWidth(), list, androidx.compose.foundation.layout.PaddingValues(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(gap.dp), content = content)
    notice?.let { shown ->
        InfoBar(shown.severity, shown.message, Modifier.padding(12.dp), { notice = null }, shown.undo?.let { undo -> { Button("Undo", onClick = undo) } })
    }
}

/** Opens a page in the browser, if there is one. */
@Composable
fun links(): (String) -> Unit {
    val web = LocalUriHandler.current
    val context = LocalContext.current
    return { page ->
        try {
            web.openUri(page)
        } catch (_: IllegalArgumentException) {
            Toast.makeText(context, "There's no browser on this device. The address is $page", Toast.LENGTH_LONG).show()
        }
    }
}

/** Starts work when a page opens, and again when `key` changes. */
@Composable
fun Page.OnOpen(key: Any? = Unit, work: suspend () -> Unit) = LaunchedEffect(this, key) { work() }

@Composable
fun PageTitle(title: String, modifier: Modifier = Modifier, summary: String = "") = Column(modifier) {
    Heading(title, style = Type.title, maxLines = 2)
    if (summary.isNotEmpty()) Quiet(summary)
}
