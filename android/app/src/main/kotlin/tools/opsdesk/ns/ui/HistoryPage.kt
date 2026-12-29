package tools.opsdesk.ns.ui

import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonElement
import tools.opsdesk.ns.AppModel
import tools.opsdesk.ns.CoreException
import tools.opsdesk.ns.ErrorLog
import tools.opsdesk.ns.R
import tools.opsdesk.ns.Zone
import tools.opsdesk.ns.at
import tools.opsdesk.ns.bool
import tools.opsdesk.ns.items
import tools.opsdesk.ns.list
import tools.opsdesk.ns.number
import tools.opsdesk.ns.text
import tools.opsdesk.ns.words

/** Every change made with this app on this device, with Undo where that is possible. */
class HistoryPage(private val app: AppModel) : Page() {
    private val session = app.session!!
    private val zones = session.zones.associateBy { it.id }
    private var entries by mutableStateOf<List<JsonElement>?>(null)

    private suspend fun load() {
        try {
            entries = session.ask("history").items().filter { it.text("zone_id").let { id -> id.isNullOrEmpty() || id in zones } }.take(SHOWN)
        } catch (e: Exception) {
            notice = Notice("Couldn't open the history. ${e.words()}", Severity.ERROR)
        }
    }

    private fun undo(entry: JsonElement, zone: Zone) {
        app.scope.launch {
            if (entry.text("action") == "dnssec" && !app.dialogs.confirm(
                    session.account, "Undo the DNSSEC change for ${zone.name}?",
                    "If you added or removed the DS record where you bought the domain, put that back the way it was first. Otherwise your website and email may stop working.", "Undo",
                )
            ) return@launch
            notice = try {
                session.ask("undo", "history_id" to entry.text("id"))
                Notice("Undone.")
            } catch (e: Exception) {
                if (e !is CoreException) ErrorLog.write("undo", e)
                Notice(e.words(), Severity.ERROR)
            }
            session.load(zone)
            load()
        }
    }

    private fun tell(title: String, text: String) {
        app.scope.launch { app.dialogs.tell(session.account, title, text) }
    }

    @Composable
    override fun Show() {
        OnOpen { load() }
        val entries = entries
        Scrolling(gap = 8) {
            item { PageTitle("History and undo", summary = "Every change made with this app on this device. Record, setting and DNSSEC changes can be undone.") }
            if (entries == null) item { ProgressRing() }
            else if (entries.isEmpty()) item { Quiet("No changes yet.") }
            else items(entries, { it.text("id")!! }) { EntryView(it) }
        }
    }

    @Composable
    private fun EntryView(entry: JsonElement) {
        val zone = zones[entry.text("zone_id")]
        val before = entry.at("before")
        val action = entry.text("action")
        val time = shortTime(entry.number("time"))
        val label = "${historyTitle(entry)}, $time"
        val state = entry.text("state") ?: "unknown"
        val undone = entry.bool("undone") == true
        val undo: (@Composable () -> Unit)? = zone?.takeIf { it.canEdit && !undone && state != "failed" }?.let { { Button("Undo", about = label) { undo(entry, it) } } }

        if (zone == null || action == "request") {
            // A change made from the "All features" page.
            val previous = before.at("previous")
            val outcome = if (state != "done") "Didn't finish: ${entry.text("error").orEmpty()}"
            else "Done. This kind of change can't be undone automatically." + if (previous == null) " Earlier values weren't kept, because they could include secrets." else ""
            Card(R.drawable.ic_fluent_apps_list_24_regular, historyTitle(entry), "$time\n$outcome", actions = previous?.let { { Button("Earlier values", about = label) { tell("Before this change", pretty(it)) } } })
            return
        }
        val details = @Composable { title: String -> Button("Details", about = label) { tell(title, diffLines(before, zone, "Added", "Changed", "Deleted").joinToString("\n")) } }
        when (action) {
            "batch", "restore" -> {
                val outcome = if (undone) "Undone" else if (state == "failed") "Didn't work, and nothing was changed: ${entry.text("error").orEmpty()}" else "${count(before.number("count")?.toInt() ?: 0, "record")} changed together"
                Card(R.drawable.ic_fluent_arrow_sync_24_regular, before.text("title")?.let { "$it on ${zone.name}" } ?: "Restored ${zone.name}", "$time\n$outcome") {
                    if (before.at("add") != null) details(historyTitle(entry))
                    if (action == "batch") undo?.invoke()
                }
            }
            "outside" -> Card(R.drawable.ic_fluent_warning_24_regular, historyTitle(entry), "Between ${shortTime(before.number("since"))} and $time") { details("Changed outside this app: ${zone.name}") }
            "dnssec", "setting" -> {
                val field = if (action == "setting") "value" else "status"
                val outcome = if (undone) "Undone" else if (state == "done") "${describe(before.at(field))}  →  ${describe(entry.at("after").at(field))}" else "Didn't finish: ${entry.text("error").orEmpty()}"
                Card(if (action == "setting") R.drawable.ic_fluent_settings_24_regular else R.drawable.ic_fluent_lock_closed_24_regular, plainTitle(entry), "$time\n$outcome", actions = undo.takeIf { state == "done" })
            }
            else -> {
                val record = if (action == "create") entry.at("after") ?: entry.at("intended") else before
                val now = if (action == "update") changeLines(entry.list("changes")) else record?.let { Row(it, zone).value }.orEmpty()
                val outcome = when {
                    state == "failed" -> "Didn't work: ${entry.text("error").orEmpty()}"
                    undone -> "Undone"
                    state == "done" -> now
                    else -> "$now\nCloudflare didn't reply, so this may or may not have worked. Undo checks first."
                }
                val icon = when (action) { "create" -> R.drawable.ic_fluent_add_24_regular; "delete" -> R.drawable.ic_fluent_delete_24_regular; else -> R.drawable.ic_fluent_edit_24_regular }
                Card(icon, plainTitle(entry), "$time\n$outcome", actions = undo)
            }
        }
    }

    private companion object {
        const val SHOWN = 200
    }
}

/** One line that says what happened. */
private fun plainTitle(entry: JsonElement): String {
    val zone = entry.text("zone")
    val before = entry.at("before")
    val record = if (entry.text("action") == "create") entry.at("after") ?: entry.at("intended") else before
    val what = "${record.text("type").orEmpty()} ${record.text("name").orEmpty()}"
    return when (entry.text("action")) {
        "create" -> "Added $what"
        "delete" -> "Deleted $what"
        "update" -> "Changed $what"
        "batch" -> "${before.text("title")} on $zone"
        "restore" -> "Restored $zone"
        "dnssec" -> "Changed DNSSEC for $zone"
        "setting" -> "Changed setting ${before.text("id")?.replace('_', ' ')} for $zone"
        "outside" -> "${before.text("count")} changed outside this app on $zone"
        else -> before.text("title").orEmpty() + if (zone.isNullOrEmpty()) "" else " for $zone"
    }
}

/** The same with how it went, for lists. */
fun historyTitle(entry: JsonElement) = plainTitle(entry) + if (entry.text("state") == "failed") " (didn't work)" else if (entry.bool("undone") == true) " (undone)" else ""
