package tools.opsdesk.ns.ui

import android.content.ContentResolver
import android.net.Uri
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import tools.opsdesk.ns.AppModel
import tools.opsdesk.ns.CoreException
import tools.opsdesk.ns.ErrorLog
import tools.opsdesk.ns.Session
import tools.opsdesk.ns.Zone
import tools.opsdesk.ns.at
import tools.opsdesk.ns.items
import tools.opsdesk.ns.json
import tools.opsdesk.ns.list
import tools.opsdesk.ns.number
import tools.opsdesk.ns.text
import tools.opsdesk.ns.words
import java.io.IOException
import java.time.LocalDate

/** One domain: what is shown, and everything that can be done with it. ZoneView.kt draws it. */
class ZonePage(val app: AppModel, val zone: Zone, filter: String = "") : Page() {
    val session: Session = app.session!!
    var tab by mutableIntStateOf(RECORDS)
        private set
    val filter = TextFieldState(filter)
    var type by mutableStateOf<String?>(null)
    var busy by mutableIntStateOf(0)
        private set
    var selecting by mutableStateOf(false)
        private set
    val selected = mutableStateSetOf<String>()
    var features by mutableStateOf<List<JsonElement>?>(null)
        private set
    var copies by mutableStateOf<List<JsonElement>?>(null)
        private set
    private var export = ""

    /** The records that match the filter. */
    fun rows(): List<Row> = zone.records.map { Row(it, zone) }.filter { row ->
        (type == null || row.type == type) && listOf(row.fullName, row.value, row.note).any { it.contains(filter.text.trim(), ignoreCase = true) }
    }

    fun find(text: String) {
        filter.setTextAndPlaceCursorAtEnd(text)
        type = null
        tab = RECORDS
    }

    @Composable
    override fun Show() = ZoneView(this)

    override fun back(): Boolean {
        if (!selecting) return false
        stopSelecting()
        return true
    }

    // ---- Loading -----------------------------------------------------------------------

    /** Runs work with a spinner and shows any problem. Returns whether it worked. */
    private suspend fun attempt(work: suspend () -> Unit): Boolean {
        busy++
        try {
            work()
            return true
        } catch (e: Exception) {
            val message = e.words()
            if (e !is CoreException) ErrorLog.write("domain page", e)
            notice = Notice(message, Severity.ERROR)
            return false
        } finally {
            busy--
        }
    }

    private fun start(work: suspend () -> Unit) {
        app.scope.launch { attempt(work) }
    }

    fun show(tab: Int) {
        this.tab = tab
        if (tab == FEATURES && features == null) loadFeatures()
        if (tab == RESTORE) loadCopies()
    }

    fun refresh() = start {
        session.load(zone)
        features = null
        if (tab == FEATURES) loadFeatures()
        if (tab == RESTORE) loadCopies()
    }

    private fun loadFeatures() = start { features = session.ask("features", "zone_id" to zone.id).items() }
    private fun loadCopies() = start { copies = session.ask("snapshots", "zone_id" to zone.id).items() }

    /** Asks only while this domain is still on screen, so the question is never about another one. */
    private suspend fun ask(title: String, message: String, yes: String) = app.page === this && app.dialogs.confirm(session.account, title, message, yes)

    // ---- One record ----------------------------------------------------------------------

    /** @param template Filled in for a new record. */
    fun edit(row: Row? = null, template: JsonElement? = null) {
        if (!zone.canEdit || !zone.loaded) return
        app.scope.launch {
            val id = app.dialogs.show<String> { answer -> RecordDialog(app, session, zone, row?.json ?: template, isNew = row == null, answer) } ?: return@launch
            notice = Notice(if (row == null) "Record added." else "Record saved.", undo = undo(id))
            attempt { session.load(zone) }
        }
    }

    fun delete(row: Row) {
        app.scope.launch {
            if (!ask("Delete this record?", "${row.type}  ${row.fullName}\n${row.value}\n\nAnything using it will stop working. You can undo this from History.", "Delete")) return@launch
            attempt {
                val reply = session.ask("delete_record", "zone_id" to zone.id, "record_id" to row.id, "seen" to row.json.text("modified_on"))
                notice = Notice("Deleted ${row.type} ${row.fullName}.", undo = undo(reply.text("history_id")))
                session.load(zone)
            }
        }
    }

    /** @param target The domain that changed, as records may have been copied to another one. */
    private fun undo(id: String?, target: Zone = zone): (() -> Unit)? = id?.let {
        {
            notice = null
            start {
                session.ask("undo", "history_id" to id)
                notice = Notice("Undone.")
                session.load(target)
            }
        }
    }

    // ---- Several records --------------------------------------------------------------------

    /** Shows exactly what will change, makes the changes together, and offers to undo them together. */
    private suspend fun review(target: Zone, title: String, request: JsonElement, notes: List<JsonElement> = emptyList()) {
        var diff: JsonElement? = null
        if (!attempt { diff = session.ask("preview_batch", "zone_id" to target.id, "request" to request) }) return
        val lines = diffLines(diff, target, "Add", "Change", "Delete")
        val skipped = diff.list("skipped").joinToString("\n") { "${Row(it.at("record")!!, target).line}\n    ${it.text("reason")}" }
        if (lines.isEmpty()) {
            notice = Notice(if (skipped.isEmpty()) "Everything is already set up that way." else "There's nothing to change. Left out:\n$skipped", Severity.INFO)
            return
        }
        val text = notes.map { "Note: ${(it as JsonPrimitive).content}" } + lines + listOfNotNull("Left out:\n$skipped".takeIf { skipped.isNotEmpty() })
        if (!ask("$title on ${target.name}?", text.joinToString("\n\n"), "Make ${count(lines.size, "change")}")) return
        var id: String? = null
        if (!attempt { id = session.ask("apply_batch", "zone_id" to target.id, "title" to title, "request" to request, "fingerprint" to diff.text("fingerprint")).text("history_id") }) return
        stopSelecting()
        attempt { session.load(target) }
        notice = Notice("${count(lines.size, "change")} made on ${target.name}.", undo = undo(id, target))
    }

    fun toggleSelecting() = if (selecting) stopSelecting() else selecting = true

    private fun stopSelecting() {
        selecting = false
        selected.clear()
    }

    fun selectAll() {
        selected += rows().map { it.id }
    }

    /** What is ticked and still there. */
    fun chosen() = zone.records.map { Row(it, zone) }.filter { it.id in selected }

    fun deleteSelected() {
        val ids = chosen().map { it.id }
        app.scope.launch { review(zone, "Delete ${count(ids.size, "record")}", json("delete" to ids)) }
    }

    fun changeSelected(title: String, changes: JsonElement) {
        val list = chosen().map { json("id" to it.id, "changes" to changes) }
        app.scope.launch { review(zone, title, json("change" to list)) }
    }

    fun setTtl(at: Int) = changeSelected("Set TTL to ${ttlText(BULK_TTLS[at])}", json("ttl" to BULK_TTLS[at]))

    fun copySelected() {
        val ids = chosen().map { it.id }
        val targets = session.zones.filter { it !== zone && it.canEdit }
        if (targets.isEmpty()) {
            notice = Notice("There's no other domain in this account that you can edit.", Severity.INFO)
            return
        }
        app.scope.launch {
            val (at, rewrite) = app.dialogs.show<Pair<Int, Boolean>> { answer -> CopyDialog(session.account, count(ids.size, "record"), zone.name, targets.map { it.name }, answer) } ?: return@launch
            var request: JsonElement? = null
            if (attempt { request = session.ask("copy_records", "zone_id" to zone.id, "ids" to ids, "target_id" to targets[at].id, "rewrite" to rewrite) })
                review(targets[at], "Copy ${count(ids.size, "record")} from ${zone.name}", request!!)
        }
    }

    fun setUpEmail() {
        app.scope.launch {
            val setup = app.dialogs.show<JsonElement> { answer -> EmailDialog(app, session, zone, answer) } ?: return@launch
            review(zone, setup.text("title")!!, setup.at("request")!!, setup.list("notes"))
        }
    }

    // ---- Changes made outside the app ----------------------------------------------------------

    fun showOutside() {
        app.scope.launch {
            val lines = zone.outside.flatMap { diffLines(it.at("before"), zone, "Added", "Changed", "Deleted") }
            when (app.dialogs.show<Boolean> { answer -> OutsideDialog(session.account, zone.name, lines.joinToString("\n\n"), answer) }) {
                true -> attempt {
                    session.ask("mark_seen", "zone_id" to zone.id)
                    session.load(zone)
                }
                false -> show(RESTORE)
                null -> Unit
            }
        }
    }

    // ---- Restoring --------------------------------------------------------------------------

    fun restore(copy: JsonElement) {
        val id = copy.text("id")!!
        val time = copy.number("time")
        app.scope.launch {
            var diff: JsonElement? = null
            if (!attempt { diff = session.ask("compare", "zone_id" to zone.id, "snapshot_id" to id) }) return@launch
            val lines = diffLines(diff, zone, "Add back", "Change", "Delete")
            val skipped = diff.list("skipped").map { "  " + Row(it, zone).line }
            if (lines.isEmpty()) {
                notice = Notice(if (skipped.isEmpty()) "Your records already match that copy." else "The only differences are in records Cloudflare manages, which this app can't restore.", Severity.INFO)
                return@launch
            }
            val text = lines + if (skipped.isEmpty()) emptyList() else listOf("Different, but managed by Cloudflare, so this app can't restore them:\n" + skipped.joinToString("\n"))
            if (!ask("Go back to how ${zone.name} was on ${shortTime(time)}?", text.joinToString("\n\n"), "Make ${count(lines.size, "change")}")) return@launch
            attempt {
                val reply = session.ask("restore", "zone_id" to zone.id, "snapshot_id" to id, "fingerprint" to diff.text("fingerprint"))
                notice = Notice("Restored to ${shortTime(time)}.", undo = undo(reply.text("history_id")))
            }
            attempt { session.load(zone) }
            loadCopies()
        }
    }

    // ---- Settings -----------------------------------------------------------------------------

    fun setDnssec(on: Boolean) {
        app.scope.launch {
            val message = if (on) "Cloudflare will create a DS record. DNSSEC starts protecting the domain once you add that record where you bought the domain."
            else "First remove the DS record where you bought the domain, and wait a day. If you turn DNSSEC off while that record still exists, your website and email will stop working for many people."
            if (!ask("Turn ${if (on) "on" else "off"} DNSSEC for ${zone.name}?", message, if (on) "Turn on" else "I removed it, turn off")) return@launch
            attempt {
                session.ask("set_dnssec", "zone_id" to zone.id, "on" to on)
                session.load(zone)
                notice = Notice("DNSSEC is ${if (on) "on" else "off"}.")
            }
        }
    }

    /** @param done Told whether it worked, so the switch can go back. */
    fun setSetting(id: String, on: Boolean, done: (Boolean) -> Unit) {
        app.scope.launch {
            done(attempt {
                session.ask("set_setting", "zone_id" to zone.id, "name" to id, "value" to if (on) "on" else "off")
                notice = Notice("${words(id)} is ${if (on) "on" else "off"}. You can undo this from History.")
            })
        }
    }

    fun clearCache() {
        app.scope.launch {
            if (!ask("Clear the cache for ${zone.name}?", "Cloudflare will fetch fresh copies of everything from your server, so your site may be slower for a few minutes.", "Clear cache")) return@launch
            attempt {
                session.ask("purge_cache", "zone_id" to zone.id)
                notice = Notice("Cache cleared.")
            }
        }
    }

    // ---- Exporting ----------------------------------------------------------------------------

    /** @param choose Asks where to save, given a name for the file. */
    fun export(choose: (String) -> Unit) = start {
        export = (session.ask("export", "zone_id" to zone.id) as JsonPrimitive).content
        choose("${zone.name} ${LocalDate.now()}.txt")
    }

    fun saveExport(files: ContentResolver, to: Uri) = start {
        withContext(Dispatchers.IO) { files.openOutputStream(to, "wt")?.use { it.write(export.encodeToByteArray()) } ?: throw IOException("The file can't be written.") }
        notice = Notice("Records saved.")
    }

    companion object {
        const val RECORDS = 0
        const val HEALTH = 1
        const val FEATURES = 2
        const val RESTORE = 3
        private val BULK_TTLS = listOf(1L, 300L, 3600L, 86400L)
    }
}
