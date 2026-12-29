package tools.opsdesk.ns.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import tools.opsdesk.ns.Account
import tools.opsdesk.ns.AppModel
import tools.opsdesk.ns.CoreException
import tools.opsdesk.ns.ErrorLog
import tools.opsdesk.ns.Session
import tools.opsdesk.ns.Zone
import tools.opsdesk.ns.items
import tools.opsdesk.ns.number
import tools.opsdesk.ns.words
import java.text.DateFormat
import java.util.Date

/** Every account at a glance: what needs attention, and what changed recently. */
class OverviewPage(private val app: AppModel) : Page() {
    /** @property session What is known about the account, live or from the copy on this device. Null until it was checked once. */
    private class View(val account: Account?, val session: Session?, val state: String)

    private val session = app.session!!
    private var views by mutableStateOf(emptyList<View>())
    private var recent by mutableStateOf<List<String>?>(null)
    private var problem by mutableStateOf<String?>(null)
    private var busy by mutableStateOf(false)
    private var job: Job? = null

    private fun load(live: Boolean) {
        val before = job
        job = app.scope.launch {
            before?.cancel()
            before?.join()
            busy = true
            problem = null
            try {
                look(live)
            } catch (e: Exception) {
                problem = "Couldn't load everything. ${e.words()}"
                if (e !is CoreException) ErrorLog.write("overview", e)
            } finally {
                busy = false
            }
        }
    }

    private suspend fun look(live: Boolean) {
        closeOthers()
        val others = if (session.isSample) emptyList() else app.vault.accounts.filter { it.id != session.account?.id }
        views = listOf(View(session.account, session, if (session.isOffline) "Copy on this device" else "Open now")) + others.map { View(it, null, if (live) "Checking..." else "Not checked yet") }
        if (live && !session.isOffline) session.checkAll()
        for ((at, account) in others.withIndex()) {
            val folder = app.folder(account)
            if (!live && !Session.hasOfflineCopy(folder)) continue
            val view = try {
                val peek = if (live) Session.live(account, folder) else Session.offline(account, folder)
                put(at + 1, View(account, peek, "Loading domains..."))
                peek.loadAll()
                View(account, peek, if (live) "Checked ${DateFormat.getTimeInstance(DateFormat.SHORT).format(Date())}" else "From the last copy on this device")
            } catch (e: Exception) {
                View(account, null, e.words())
            }
            put(at + 1, view)
        }
        val entries = views.filter { it.session != null }.flatMap { view ->
            view.session!!.ask("history").items().take(RECENT).map { (it.number("time") ?: 0) to "${shortTime(it.number("time"))}  ${if (views.size > 1) "${view.account?.label}  " else ""}${historyTitle(it)}" }
        }
        recent = entries.sortedByDescending { it.first }.take(RECENT).map { it.second }
    }

    private fun put(at: Int, view: View) {
        views = views.toMutableList().also { it[at] = view }
    }

    private suspend fun closeOthers() = views.mapNotNull { it.session }.filter { it !== session }.forEach { it.close() }

    private fun leave() {
        val work = job
        job = null
        app.scope.launch {
            work?.cancel()
            work?.join()
            withContext(NonCancellable) { closeOthers() }
            views = emptyList()
        }
    }

    private fun needs(zone: Zone) = zone.error != null || zone.attention > 0

    @Composable
    override fun Show() {
        DisposableEffect(this) {
            load(live = false)
            onDispose { leave() }
        }
        val zones = views.mapNotNull { it.session }.flatMap { it.zones }
        val attention = zones.count(::needs)
        val summary = "${count(zones.size, "domain")} in ${count(views.size, "account")}, ${if (attention == 0) "nothing needs attention" else "$attention to look at"}"
        Scrolling {
            item {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    PageTitle("Overview", Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite }, if (views.isEmpty()) "" else summary)
                    if (busy) ProgressRing()
                }
            }
            item { Button("Check all accounts now", enabled = !busy) { load(live = true) } }
            problem?.let { item { InfoBar(Severity.ERROR, it) } }
            items(views) { AccountView(it) }
            item { Heading("Recent changes", Modifier.padding(top = 8.dp)) }
            recent?.let { lines ->
                if (lines.isEmpty()) item { Quiet("No changes yet.") }
                items(lines) { Quiet(it) }
            }
        }
    }

    @Composable
    private fun AccountView(view: View) = CardSurface {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                view.account?.let { Dot(colourOf(it)) }
                Column(Modifier.weight(1f)) {
                    Heading(view.account?.label ?: "Sample data")
                    Quiet(view.state)
                }
                if (view.session !== session) Button("Switch to", about = view.account?.label) { app.showStart(view.account) }
            }
            val zones = view.session?.zones ?: return@Column
            val attention = zones.filter(::needs)
            if (zones.any { !it.loaded && it.error == null }) Quiet("Loading domains...")
            else if (attention.isEmpty()) Quiet(if (zones.isEmpty()) "No domains." else "All ${count(zones.size, "domain")} look good.")
            for (zone in attention) {
                val reasons = listOfNotNull(
                    zone.error, zone.outsideCount.takeIf { it > 0 }?.let { "$it changed outside this app" }, zone.warnings.takeIf { it > 0 }?.let { count(it, "health warning") },
                )
                Button("${zone.name}: ${reasons.joinToString(", ")}", Modifier.fillMaxWidth(), alignLeft = true) { if (view.session === session) app.open(zone) else app.showStart(view.account, zoneName = zone.name) }
            }
        }
    }

    private companion object {
        const val RECENT = 12
    }
}
