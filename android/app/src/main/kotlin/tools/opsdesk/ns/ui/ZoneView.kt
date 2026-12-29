package tools.opsdesk.ns.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import tools.opsdesk.ns.R
import tools.opsdesk.ns.at
import tools.opsdesk.ns.bool
import tools.opsdesk.ns.json
import tools.opsdesk.ns.list
import tools.opsdesk.ns.number
import tools.opsdesk.ns.text

@Composable
fun ZoneView(page: ZonePage) {
    val zone = page.zone
    val files = LocalContext.current.contentResolver
    val web = links()
    val wide = LocalWide.current
    val saveAs = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/plain")) { place -> place?.let { page.saveExport(files, it) } }
    val rows = remember(zone.records, page.filter.text.toString(), page.type) { page.rows() }
    val problem = zone.error

    page.Scrolling(gap = 8) {
        item("title") {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                val status = if (zone.info.text("status") == "active") "Active" else "Not active yet"
                PageTitle(zone.name, Modifier.weight(1f), if (zone.loaded) "$status, ${count(zone.records.size, "record")}${if (zone.canEdit) "" else ", view only"}" else if (problem == null) "Loading..." else "")
                if (page.busy > 0 || (!zone.loaded && problem == null)) ProgressRing()
                IconButton(R.drawable.ic_fluent_arrow_clockwise_24_regular, "Refresh", filled = true) { page.refresh() }
                IconButton(R.drawable.ic_fluent_save_24_regular, "Export records", filled = true, enabled = zone.loaded) { page.export(saveAs::launch) }
                val canAdd = zone.loaded && zone.canEdit
                if (wide) Button("Add record", accent = true, enabled = canAdd) { page.edit() }
                else IconButton(R.drawable.ic_fluent_add_24_regular, "Add record", accent = true, enabled = canAdd) { page.edit() }
            }
        }
        if (problem != null) item("problem") { InfoBar(Severity.ERROR, problem) }
        else if (!zone.hasLocalCopy) item("copy") { InfoBar(Severity.WARNING, "Couldn't save a copy of this domain on this device, so Restore won't include how it is now. Check your free space.") }
        if (zone.outsideCount > 0) item("outside") {
            val since = shortTime(zone.outside.mapNotNull { it.at("before").number("since") }.minOrNull())
            InfoBar(Severity.WARNING, "${count(zone.outsideCount, "record")} changed outside this app since $since. If that wasn't you or your team, check them now.") { Button("See changes") { page.showOutside() } }
        }
        item("tabs") { SelectorBar(listOf("Records", if (zone.warnings > 0) "Health (${zone.warnings})" else "Health", "Features", "Restore"), page.tab, page::show) }
        when (page.tab) {
            ZonePage.RECORDS -> records(page, rows, wide)
            ZonePage.HEALTH -> health(page)
            ZonePage.FEATURES -> features(page) { web(KEYS) }
            ZonePage.RESTORE -> copies(page)
        }
    }
}

// ---- Records --------------------------------------------------------------------------------

private fun LazyListScope.records(page: ZonePage, rows: List<Row>, wide: Boolean) {
    val zone = page.zone
    item("filter") {
        val types = remember(zone.records) { zone.records.mapNotNull { it.text("type") }.distinct().sorted() }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextBox(page.filter, if (wide) Modifier.width(260.dp) else Modifier.weight(1f), name = "Filter records", example = if (wide) "Filter by name, value or note" else "Filter records")
            ComboBox(listOf("All types") + types, types.indexOf(page.type) + 1, { page.type = types.getOrNull(it - 1) }, Modifier.width(if (wide) 130.dp else 124.dp), name = "Record type")
            if (wide) Tools(page)
        }
    }
    if (!wide) item("tools") { Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { Tools(page) } }
    if (page.selecting) item("selection") { SelectionBar(page) }
    if (wide) item("header") {
        Row(Modifier.padding(start = if (page.selecting) 48.dp else 16.dp, end = 16.dp, top = 4.dp), Arrangement.spacedBy(12.dp)) {
            val head = @Composable { text: String, modifier: Modifier -> Quiet(text, modifier, Type.caption) }
            head("Type", Modifier.width(column(64.dp)))
            head("Name", Modifier.weight(2f))
            head("Value", Modifier.weight(3f))
            head("Proxy", Modifier.width(column(80.dp)))
            head("TTL", Modifier.width(column(64.dp)))
            Spacer(Modifier.width(84.dp))
        }
    }
    items(rows, { it.id }) { row -> RecordView(page, row, wide) }
    if (zone.loaded && rows.isEmpty()) item("none") {
        Words(if (zone.records.isEmpty()) "No records yet. Choose Add record to create the first one." else "Nothing matches your filter.", Modifier.fillMaxWidth().padding(vertical = 48.dp), colour = colours.secondary, align = TextAlign.Center)
    }
}

@Composable
private fun Tools(page: ZonePage) {
    val canEdit = page.zone.loaded && page.zone.canEdit
    Button(if (page.selecting) "Done" else "Select", enabled = canEdit) { page.toggleSelecting() }
    Button("Set up email", enabled = canEdit) { page.setUpEmail() }
}

@Composable
private fun SelectionBar(page: ZonePage) {
    val chosen = page.chosen()
    val any = chosen.isNotEmpty()
    val canProxy = any && chosen.all { it.canProxy }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        // Stays in view while the buttons scroll.
        Words("${chosen.size} selected", Modifier.defaultMinSize(minWidth = 76.dp).semantics { liveRegion = LiveRegionMode.Polite }, Type.strong)
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            Button("Select all") { page.selectAll() }
            Button("Delete", enabled = any, about = "selected records") { page.deleteSelected() }
            Button("Proxy on", enabled = canProxy) { page.changeSelected("Turn the proxy on", json("proxied" to true)) }
            Button("Proxy off", enabled = canProxy) { page.changeSelected("Turn the proxy off", json("proxied" to false)) }
            MenuButton("TTL", listOf("Automatic", "5 minutes", "1 hour", "1 day"), any, page::setTtl)
            Button("Copy to...", enabled = any) { page.copySelected() }
        }
    }
}

/** A column that grows with the text size chosen in Android. */
@Composable
private fun column(width: Dp) = width * (1 + (LocalDensity.current.fontScale - 1).coerceAtLeast(0f) / 2)

@Composable
private fun RecordView(page: ZonePage, row: Row, wide: Boolean) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val ticked = row.id in page.selected
    val act = if (page.selecting) Modifier.toggleable(ticked, source, null, role = Role.Checkbox) { if (it) page.selected += row.id else page.selected -= row.id }
    else if (row.zone.canEdit) Modifier.combinedClickable(source, null, onClickLabel = "Edit", role = Role.Button, onLongClickLabel = "Select several", onLongClick = { page.toggleSelecting(); page.selected += row.id }) { page.edit(row) }
    else Modifier
    Row(
        Modifier.fillMaxWidth().clip(ControlShape).background(if (pressed || ticked) colours.subtle else Color.Transparent).focusOutline(source).then(act)
            .defaultMinSize(minHeight = 48.dp).padding(start = if (wide) 16.dp else 8.dp, top = 8.dp, bottom = 8.dp, end = if (wide) 16.dp else 0.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        if (page.selecting) CheckMark(ticked)
        Words(row.type, Modifier.width(column(if (wide) 64.dp else 56.dp)), Type.strong, maxLines = 1)
        if (wide) {
            Words(row.name, Modifier.weight(2f), maxLines = 1)
            Words(row.value, Modifier.weight(3f), maxLines = 1)
            Quiet(row.proxy, Modifier.width(column(80.dp)), maxLines = 1)
            Quiet(row.ttl, Modifier.width(column(64.dp)), maxLines = 1)
        } else Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Words(row.name, maxLines = 1)
            Words(row.value, maxLines = 2)
            Quiet("${row.proxy}, ${if (row.json.number("ttl") == 1L) "auto TTL" else "TTL ${row.ttl}"}", style = Type.caption)
        }
        if (row.zone.canEdit && !page.selecting) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            IconButton(R.drawable.ic_fluent_edit_24_regular, "Edit ${row.type} ${row.fullName}") { page.edit(row) }
            IconButton(R.drawable.ic_fluent_delete_24_regular, "Delete ${row.type} ${row.fullName}") { page.delete(row) }
        }
    }
}

// ---- Health -----------------------------------------------------------------------------------

private fun LazyListScope.health(page: ZonePage) {
    val zone = page.zone
    if (!zone.loaded) return
    if (zone.issues.isEmpty()) item { Card(R.drawable.ic_fluent_checkmark_24_regular, "Everything looks good", "No problems found with this domain.") }
    items(zone.issues) { issue ->
        val title = issue.text("title").orEmpty()
        val fix = issue.at("fix")?.takeIf { zone.canEdit }
        Card(if (issue.text("level") == "warning") R.drawable.ic_fluent_warning_24_regular else R.drawable.ic_fluent_info_24_regular, title, issue.text("detail").orEmpty(), actions = fix?.let { { Button("Review fix", accent = true, about = title) { page.edit(template = fix) } } })
    }
    zone.dnssec?.let { dnssec ->
        item {
            val on = dnssec.text("status") in setOf("active", "pending")
            val detail = if (on) "On. Add this DS record where you bought the domain, if you haven't yet:\n${dnssec.text("ds").orEmpty()}" else "Off. Turning it on stops attackers from forging DNS answers for this domain."
            Card(R.drawable.ic_fluent_lock_closed_24_regular, "DNSSEC", detail, actions = if (!zone.canEdit) null else ({ Button(if (on) "Turn off" else "Turn on", about = "DNSSEC") { page.setDnssec(!on) } }))
        }
    }
    item { Card(R.drawable.ic_fluent_server_24_regular, "Nameservers", zone.info.list("name_servers").joinToString(", ") { (it as JsonPrimitive).content }) }
}

// ---- Features ----------------------------------------------------------------------------------

private fun LazyListScope.features(page: ZonePage, editKey: () -> Unit) {
    val features = page.features ?: return
    val of = { state: String -> features.filter { it.text("state") == state } }
    item { Heading("Ready to use", Modifier.padding(top = 8.dp)) }
    item { Card(R.drawable.ic_fluent_document_24_regular, "DNS records", if (page.zone.canEdit) "View and edit" else "View only") }
    items(of("available"), { it.text("id")!! }) { feature ->
        Expander(feature.text("title")!!) {
            if (feature.text("id") == "settings") Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Button("Clear cache") { page.clearCache() }
                for (setting in feature.list("data")) SettingView(page, setting)
            } else Quiet(describe(feature.at("data")))
        }
    }
    items(of("error")) { Card(R.drawable.ic_fluent_error_circle_24_regular, it.text("title")!!, it.text("data").orEmpty()) }
    val locked = of("locked")
    if (locked.isEmpty()) return
    item {
        Column(Modifier.padding(top = 8.dp)) {
            Heading("Locked")
            Quiet("Your key doesn't include these. To unlock one, edit your key on Cloudflare and add the permission shown, then refresh.")
            Hyperlink("Edit my key on Cloudflare", onClick = editKey)
        }
    }
    items(locked, { it.text("id")!! }) { Card(R.drawable.ic_fluent_lock_closed_24_regular, it.text("title")!!, "Needs the \"${it.text("permission")}\" permission") }
}

@Composable
private fun SettingView(page: ZonePage, setting: JsonElement) {
    val id = setting.text("id")!!
    val value = (setting.at("value") as? JsonPrimitive)?.takeIf { it.isString }?.content
    if (value !in setOf("on", "off") || setting.bool("editable") == false) {
        Quiet("${words(id)}: ${describe(setting.at("value"))}")
        return
    }
    var on by remember(setting) { mutableStateOf(value == "on") }
    var saving by remember { mutableStateOf(false) }
    ToggleSwitch(words(id), on, { wanted ->
        on = wanted
        saving = true
        page.setSetting(id, wanted) { saved ->
            if (!saved) on = !wanted
            saving = false
        }
    }, enabled = !saving)
}

// ---- Restore --------------------------------------------------------------------------------------

private fun LazyListScope.copies(page: ZonePage) {
    item { Quiet("This device keeps a copy of your records each time the app sees a change, including changes made elsewhere. Pick one to see what's different before going back.", Modifier.padding(vertical = 8.dp)) }
    itemsIndexed(page.copies.orEmpty()) { at, copy ->
        val time = longTime(copy.number("time"))
        Card(R.drawable.ic_fluent_history_24_regular, time, "${count(copy.number("count")?.toInt() ?: 0, "record")}${if (at == 0) ", latest" else ""}", actions = if (at > 0 && page.zone.canEdit) ({ Button("Compare", about = time) { page.restore(copy) } }) else null)
    }
}
